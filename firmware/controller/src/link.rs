//! The Bluetooth link to the robot: the controller scans for the robot, connects, encrypts
//! the link and subscribes to the messages of the robot. `BLE::GAP`, `BLE::Client` and
//! `Com` of the C++ firmware; the order of the steps is in
//! [`butterbot_controller::link`].
//!
//! Bluedroid calls back on its own thread. What the rest of the firmware has to know goes
//! through a channel to the thread of the user interface.

use butterbot_controller::link::{
    self as rules, Action, Event, MTU, PASSKEY, SCAN_SECONDS, Status,
};
use butterbot_protocol::{COMMAND_UUID, Command, MESSAGE_UUID, Message, SERVICE_UUID};
use esp_idf_svc::bt::ble::gap::{
    AdvertisingDataType, AuthenticationRequest, BleAddrType, BleEncryption, BleGapEvent, EspBleGap,
    GapSearchEvent, GapSearchResult, IOCapabilities, KeyMask, ScanDuplicate, ScanParams,
    SecurityConfiguration,
};
use esp_idf_svc::bt::ble::gatt::client::{
    CharacteristicElement, DescriptorElement, EspGattc, GattAuthReq, GattWriteType, GattcEvent,
};
use esp_idf_svc::bt::ble::gatt::{self, GattInterface, GattStatus, Handle};
use esp_idf_svc::bt::{BdAddr, Ble, BtDriver, BtStatus, BtUuid};
use esp_idf_svc::sys::{self, EspError};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard};

/// The Bluetooth driver, shared by the two Bluedroid front ends.
type Driver = Arc<BtDriver<'static, Ble>>;

/// Application id of the client registration.
const APP_ID: u16 = 0;

/// The descriptor that switches the messages of a characteristic on.
const CLIENT_CONFIGURATION_UUID: u16 = 0x2902;

/// What the link tells the rest of the firmware.
#[derive(Debug)]
pub enum Report {
    /// What became of the link.
    Status(Status),
    /// A message of the robot.
    Message(Message),
}

/// What the link knows about the robot.
#[derive(Default)]
struct State {
    /// The order of the steps.
    rules: rules::Link,
    /// Interface of the client registration; `None` until Bluedroid confirms it.
    interface: Option<GattInterface>,
    /// The robot the scan saw, with the kind of its address.
    robot: Option<(BdAddr, BleAddrType)>,
    /// Connection id of the link; `None` until it is open.
    connection: Option<u16>,
    /// Handle range of the service of the robot, once found.
    service: Option<(Handle, Handle)>,
    /// Handle of the characteristic that takes commands, once found.
    command: Option<Handle>,
    /// Handle of the characteristic that sends messages, once found.
    message: Option<Handle>,
}

/// The link to the robot.
pub struct Link {
    /// Scanning, security and bonding.
    gap: EspBleGap<'static, Ble, Driver>,
    /// The controller as GATT client of the robot.
    client: EspGattc<'static, Ble, Driver>,
    /// What the link knows about the robot.
    state: Mutex<State>,
    /// Where reports go.
    reports: Sender<Report>,
}

impl Link {
    /// Brings up the client and the security settings and starts the event handling. The
    /// controller does not look for the robot before [`Link::connect`].
    ///
    /// # Errors
    ///
    /// Returns the error of the first Bluedroid call that fails.
    pub fn start(driver: Driver, reports: Sender<Report>) -> Result<Arc<Self>, EspError> {
        let link = Arc::new(Self {
            gap: EspBleGap::new(driver.clone())?,
            client: EspGattc::new(driver)?,
            state: Mutex::default(),
            reports,
        });

        let handler = Arc::clone(&link);
        link.gap
            .subscribe(move |event| report(handler.on_gap(&event)))?;

        let handler = Arc::clone(&link);
        link.client
            .subscribe(move |(interface, event)| report(handler.on_client(interface, &event)))?;

        gatt::set_local_mtu(MTU)?;
        link.gap.set_security_conf(&security())?;
        // SAFETY: plain call into the running Bluedroid stack. The controller shows a
        // private address, as with the C++ firmware; its bond with the robot depends on it.
        sys::esp!(unsafe { sys::esp_ble_gap_config_local_privacy(true) })?;
        link.client.register_app(APP_ID)?;

        // SAFETY: plain query of the bond storage.
        log::info!("link: {} stored bonds", unsafe {
            sys::esp_ble_get_bond_device_num()
        });

        Ok(link)
    }

    /// Looks for the robot and connects to it. The outcome comes as a [`Report`]. Does
    /// nothing while the controller is already looking or connected.
    ///
    /// # Errors
    ///
    /// Fails if the scan cannot be set up.
    pub fn connect(&self) -> Result<(), EspError> {
        self.step(Event::Connect)
    }

    /// Sends a command to the robot. Does nothing while the link is not ready, as in the
    /// C++ firmware.
    ///
    /// # Errors
    ///
    /// Fails if Bluedroid does not take the command.
    pub fn send(&self, command: &Command) -> Result<(), EspError> {
        let state = self.state();
        let (true, Some(interface), Some(connection), Some(handle)) = (
            state.rules.is_ready(),
            state.interface,
            state.connection,
            state.command,
        ) else {
            return Ok(());
        };

        drop(state);

        self.client.write_characteristic(
            interface,
            connection,
            handle,
            &command.encode(),
            GattWriteType::RequireResponse,
            GattAuthReq::None,
        )
    }

    /// The state. A panic in another handler does not stop the link.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Takes what happened and does what follows from it.
    fn step(&self, event: Event) -> Result<(), EspError> {
        let action = self.state().rules.on(event);

        log::debug!("link: {event:?}, then {action:?}");

        match action {
            Some(action) => self.act(action),
            None => Ok(()),
        }
    }

    /// Does one step on the radio.
    fn act(&self, action: Action) -> Result<(), EspError> {
        let state = self.state();
        let (interface, robot, connection) = (state.interface, state.robot, state.connection);

        drop(state);

        match (action, interface, robot, connection) {
            (Action::SetScan, ..) => self.gap.set_scan_params(&ScanParams {
                own_addr_type: BleAddrType::RpaPublic,
                scan_duplicate: ScanDuplicate::Enable,
                // 50 ms and 30 ms in steps of 0.625 ms, as in the C++ firmware.
                scan_interval: 80,
                scan_window: 48,
                ..ScanParams::default()
            }),
            (Action::StartScan, ..) => self.gap.start_scanning(SCAN_SECONDS),
            (Action::StopScan, ..) => self.gap.stop_scanning(),
            (Action::Open, Some(interface), Some((address, kind)), _) => {
                log::info!("link: robot found, connecting");
                self.client.open(interface, &address, kind, true)
            }
            (Action::Encrypt, _, Some((address, _)), _) => self
                .gap
                .set_encryption(address, BleEncryption::EncryptionMitm),
            (Action::AskMtu, Some(interface), _, Some(connection)) => {
                self.client.mtu_req(interface, connection)
            }
            (Action::Search, Some(interface), _, Some(connection)) => {
                self.client
                    .search_service(interface, connection, Some(&uuid(SERVICE_UUID)))
            }
            (Action::Register, Some(interface), Some((address, _)), Some(connection)) => {
                self.register(interface, connection, &address)
            }
            (Action::Subscribe, Some(interface), _, Some(connection)) => {
                self.subscribe(interface, connection)?;
                self.tell(Report::Status(Status::Ready));
                Ok(())
            }
            (Action::Tell(status), ..) => {
                *self.state() = State {
                    interface,
                    ..State::default()
                };
                self.tell(Report::Status(status));
                Ok(())
            }
            // A stray device is dropped where its address is known.
            (Action::Drop, ..) => Ok(()),
            (action, ..) => {
                log::warn!("link: cannot {action:?} yet");
                Ok(())
            }
        }
    }

    /// Hands a report to the rest of the firmware. Nobody listening is no error.
    fn tell(&self, report: Report) {
        let _ = self.reports.send(report);
    }

    /// Finds the two characteristics of the robot and registers for its messages. Closes
    /// the link if the robot does not have them.
    fn register(
        &self,
        interface: GattInterface,
        connection: u16,
        robot: &BdAddr,
    ) -> Result<(), EspError> {
        let Some((first, last)) = self.state().service else {
            log::error!("link: the robot does not offer the service of the controller");
            return self.gap.disconnect(*robot);
        };
        let find = |characteristic| {
            let mut found = [CharacteristicElement::new()];
            let count = self.client.get_characteristic_by_uuid(
                interface,
                connection,
                first,
                last,
                &uuid(characteristic),
                &mut found,
            );

            matches!(count, Ok(1..)).then(|| found[0].handle())
        };
        let (Some(command), Some(message)) = (find(COMMAND_UUID), find(MESSAGE_UUID)) else {
            log::error!("link: the service of the robot lacks a characteristic");
            return self.gap.disconnect(*robot);
        };

        let mut state = self.state();
        state.command = Some(command);
        state.message = Some(message);
        drop(state);

        self.client.register_for_notify(interface, robot, message)
    }

    /// Tells the robot to send its messages.
    fn subscribe(&self, interface: GattInterface, connection: u16) -> Result<(), EspError> {
        let Some(message) = self.state().message else {
            return Ok(());
        };
        let mut found = [DescriptorElement::new()];
        let count = self.client.get_descriptor_by_char_handle(
            interface,
            connection,
            message,
            &BtUuid::uuid16(CLIENT_CONFIGURATION_UUID),
            &mut found,
        );

        if !matches!(count, Ok(1..)) {
            log::error!("link: the robot has no switch for its messages: {count:?}");
            return Ok(());
        }

        self.client.write_descriptor(
            interface,
            connection,
            found[0].handle(),
            &[0x01, 0x00],
            GattWriteType::RequireResponse,
            GattAuthReq::None,
        )
    }

    /// Handles scan and security events.
    fn on_gap(&self, event: &BleGapEvent<'_>) -> Result<(), EspError> {
        match event {
            BleGapEvent::ScanParameterConfigured(BtStatus::Success) => self.step(Event::ScanReady),
            BleGapEvent::ScanResult(GapSearchEvent::InquiryResult(result)) => self.on_seen(result),
            BleGapEvent::ScanResult(GapSearchEvent::InquiryComplete(_))
            | BleGapEvent::ScanStopped(_) => self.step(Event::ScanEnded),
            BleGapEvent::SecurityRequest => self.answer_security(false),
            BleGapEvent::NumericComparisonRequest => self.answer_security(true),
            BleGapEvent::AuthenticationComplete {
                status: BtStatus::Success,
                ..
            } => {
                log::info!("link: encrypted");
                self.step(Event::Secured)
            }
            BleGapEvent::AuthenticationComplete { status, .. } => {
                log::error!("link: pairing failed: {status:?}");
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Remembers a device the scan saw if it is the robot.
    fn on_seen(&self, seen: &GapSearchResult<'_>) -> Result<(), EspError> {
        let length = usize::from(seen.adv_data_len) + usize::from(seen.scan_rsp_len);
        let name = seen
            .ble_adv
            .and_then(|data| data.get(..length))
            .and_then(|data| {
                self.gap
                    .resolve_adv_data_by_type(data, AdvertisingDataType::NameCmpl)
            });

        if !name.is_some_and(rules::is_robot) {
            return Ok(());
        }

        let mut state = self.state();

        if state.robot.is_some() {
            return Ok(());
        }

        state.robot = Some((seen.bda, seen.ble_addr_type));
        drop(state);

        self.step(Event::Found)
    }

    /// Accepts a pairing request of the robot, or the number it shows, as the C++ firmware
    /// does: the controller has no way to ask anyone.
    fn answer_security(&self, numeric_comparison: bool) -> Result<(), EspError> {
        let Some((robot, _)) = self.state().robot else {
            return Ok(());
        };
        let mut address = robot.addr();

        // SAFETY: the address is a valid six-byte buffer for the duration of the call.
        sys::esp!(unsafe {
            if numeric_comparison {
                sys::esp_ble_confirm_reply(address.as_mut_ptr(), true)
            } else {
                sys::esp_ble_gap_security_rsp(address.as_mut_ptr(), true)
            }
        })
    }

    /// Handles events of the controller as client of the robot.
    fn on_client(&self, interface: GattInterface, event: &GattcEvent<'_>) -> Result<(), EspError> {
        match event {
            GattcEvent::ClientRegistered {
                status: GattStatus::Ok,
                ..
            } => {
                self.state().interface = Some(interface);
                Ok(())
            }
            GattcEvent::Connected { addr, .. } => {
                if self.state().rules.on(Event::LinkUp) == Some(Action::Encrypt) {
                    self.act(Action::Encrypt)
                } else {
                    log::warn!("link: dropping a device nobody asked for");
                    self.gap.disconnect(*addr)
                }
            }
            GattcEvent::Open {
                status: GattStatus::Ok,
                conn_id,
                ..
            } => {
                self.state().connection = Some(*conn_id);
                self.step(Event::Opened)
            }
            GattcEvent::Open { status, .. } => {
                log::error!("link: could not connect to the robot: {status:?}");
                self.step(Event::Closed)
            }
            GattcEvent::Mtu {
                status: GattStatus::Ok,
                mtu,
                ..
            } => {
                log::info!("link: MTU {mtu}");
                self.step(Event::MtuSet)
            }
            GattcEvent::SearchResult {
                start_handle,
                end_handle,
                ..
            } => {
                self.state().service = Some((*start_handle, *end_handle));
                Ok(())
            }
            GattcEvent::SearchComplete { .. } => self.step(Event::Searched),
            GattcEvent::RegisterNotify {
                status: GattStatus::Ok,
                ..
            } => self.step(Event::Registered),
            GattcEvent::Notify { value, .. } => {
                match Message::decode(value) {
                    Some(message) => self.tell(Report::Message(message)),
                    None => log::warn!("link: {} bytes that are no message", value.len()),
                }

                Ok(())
            }
            GattcEvent::Disconnected { reason, .. } => {
                log::info!("link: gone, {reason:?}");
                self.step(Event::Closed)
            }
            GattcEvent::Close { .. } => self.step(Event::Closed),
            _ => Ok(()),
        }
    }
}

/// A UUID of the protocol crate, which keeps them least significant byte first.
fn uuid(bytes: [u8; 16]) -> BtUuid {
    BtUuid::uuid128(u128::from_le_bytes(bytes))
}

/// The security settings of the C++ firmware: secure connections with bonding and
/// protection against a man in the middle where the devices can offer it, no input or
/// output on the controller, encryption and identity keys in both directions.
fn security() -> SecurityConfiguration {
    SecurityConfiguration {
        auth_req_mode: AuthenticationRequest::SecureMitmBonding,
        io_capabilities: IOCapabilities::NoInputNoOutput,
        initiator_key: Some(KeyMask::EncryptionKey | KeyMask::IdentityResolvingKey),
        responder_key: Some(KeyMask::EncryptionKey | KeyMask::IdentityResolvingKey),
        max_key_size: Some(16),
        static_passkey: Some(PASSKEY),
        ..SecurityConfiguration::default()
    }
}

/// Logs the error of an event handler; Bluedroid callbacks cannot return one.
fn report(result: Result<(), EspError>) {
    if let Err(error) = result {
        log::error!("link: Bluetooth call failed: {error}");
    }
}
