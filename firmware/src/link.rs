//! The Bluetooth link to the controller.
//!
//! The robot is a GATT server with one service: the controller writes commands to one
//! characteristic and subscribes to notifications of the other, which carry what the robot
//! is doing. Names, UUIDs, advertising data and security settings are those of the C++
//! firmware, so a controller that is bonded with the robot connects as before.
//!
//! ```mermaid
//! sequenceDiagram
//!     participant C as Controller
//!     participant R as Robot
//!     R->>C: advertise
//!     C->>R: connect, encrypt with the stored bond
//!     C->>R: subscribe to messages
//!     Note over R: Event::Connected
//!     C->>R: write command
//!     Note over R: Event::Command
//!     R->>C: notify message
//! ```

use butterbot_protocol::{COMMAND_UUID, Command, MESSAGE_UUID, Message, SERVICE_UUID};
use esp_idf_svc::bt::ble::gap::{
    AdvConfiguration, AppearanceCategory, AuthenticationRequest, BleGapEvent, EspBleGap,
    IOCapabilities, KeyMask, SecurityConfiguration,
};
use esp_idf_svc::bt::ble::gatt::server::{ConnectionId, EspGatts, GattsEvent, TransferId};
use esp_idf_svc::bt::ble::gatt::{
    self, AutoResponse, GattCharacteristic, GattDescriptor, GattId, GattInterface, GattServiceId,
    GattStatus, Handle, Permission, Property,
};
use esp_idf_svc::bt::{BdAddr, Ble, BtDriver, BtStatus, BtUuid};
use esp_idf_svc::sys::{self, EspError};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The Bluetooth driver, shared by the Bluedroid front ends.
type Driver = Arc<BtDriver<'static, Ble>>;

/// Advertised name, as in the C++ firmware; the controller looks for it.
const DEVICE_NAME: &str = "CircuitMess Butter Bot";

/// Application id of the GATT server registration.
const APP_ID: u16 = 0;

/// Largest attribute payload the robot offers, as in the C++ firmware.
const LOCAL_MTU: u16 = 500;

/// Service the robot advertises, as in the C++ firmware: Human Interface Device, written as
/// a 128-bit UUID.
const ADVERTISED_UUID: u128 = 0x0000_1812_0000_1000_8000_0080_5f9b_34fb;

/// UUID of the descriptor through which a client switches notifications on and off.
const CLIENT_CONFIG_UUID: u16 = 0x2902;

/// Advertising flags: general discoverable, no classic Bluetooth.
const ADV_FLAGS: u8 = 0x02 | 0x04;

/// Handles the service needs: its declaration, two characteristics with a declaration and
/// a value each, and one descriptor.
const SERVICE_HANDLES: u16 = 6;

/// Attribute payload of a link whose peer did not ask for more.
const DEFAULT_MTU: u16 = 23;

/// Bytes of the attribute payload that a notification cannot use. The protocol needs
/// three; the C++ firmware leaves four, and so does this.
const NOTIFY_OVERHEAD: u16 = 4;

/// Longest command the controller sends: the one that starts remote control.
const MAX_COMMAND_LEN: usize = 36;

/// What happens on the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The controller is connected and listens for messages.
    Connected,
    /// The controller is gone.
    Disconnected,
    /// The controller sent a command.
    Command(Command),
}

/// Why a message could not be sent.
#[derive(Debug)]
pub enum SendError {
    /// No controller is connected and listening.
    NotConnected,
    /// The message is too long for the link.
    TooLong,
    /// The Bluetooth stack refused it.
    Esp(EspError),
}

impl core::fmt::Display for SendError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotConnected => f.write_str("no controller is connected"),
            Self::TooLong => f.write_str("message is too long for the controller link"),
            Self::Esp(error) => write!(f, "Bluetooth: {error}"),
        }
    }
}

impl std::error::Error for SendError {}

/// What the link knows about its GATT service and its peer.
#[derive(Default)]
struct State {
    /// Interface of the server registration; `None` until Bluedroid confirms it.
    interface: Option<GattInterface>,
    /// Handle of the service.
    service: Option<Handle>,
    /// Value handle of the characteristic that notifies messages.
    messages: Option<Handle>,
    /// Handle of the descriptor that switches the notifications.
    client_config: Option<Handle>,
    /// Value handle of the characteristic commands are written to.
    commands: Option<Handle>,
    /// The connected peer.
    peer: Option<(ConnectionId, BdAddr)>,
    /// Attribute payload agreed with the peer.
    mtu: u16,
    /// Whether the peer subscribed to messages.
    subscribed: bool,
}

/// The link to the controller.
pub struct Link {
    /// Advertising, security and bonding.
    gap: EspBleGap<'static, Ble, Driver>,
    /// The robot as GATT server.
    server: EspGatts<'static, Ble, Driver>,
    /// State of the service and the peer.
    state: Mutex<State>,
    /// Where events go.
    events: Mutex<Sender<Event>>,
}

impl Link {
    /// Brings up the GATT server and its security, and starts advertising once Bluedroid has
    /// taken the configuration. Events arrive on the returned receiver.
    ///
    /// # Errors
    ///
    /// Returns the error of the first Bluedroid call that fails.
    pub fn start(driver: Driver) -> Result<(Arc<Self>, Receiver<Event>), EspError> {
        let (events, receiver) = channel();

        let link = Arc::new(Self {
            gap: EspBleGap::new(driver.clone())?,
            server: EspGatts::new(driver)?,
            state: Mutex::default(),
            events: Mutex::new(events),
        });

        let handler = Arc::clone(&link);
        link.gap
            .subscribe(move |event| report(handler.on_gap(&event)))?;

        let handler = Arc::clone(&link);
        link.server
            .subscribe(move |(interface, event)| report(handler.on_server(interface, &event)))?;

        gatt::set_local_mtu(LOCAL_MTU)?;
        link.gap.set_security_conf(&security())?;
        link.server.register_app(APP_ID)?;

        Ok((link, receiver))
    }

    /// Sends a message to the controller. A message longer than a notification of the link
    /// goes out in pieces, as the C++ firmware sends it.
    ///
    /// # Errors
    ///
    /// See [`SendError`].
    pub fn send(&self, message: &Message) -> Result<(), SendError> {
        let bytes = message.encode().map_err(|_| SendError::TooLong)?;
        let state = self.state();

        let (Some(interface), Some(handle), Some((connection, _)), true) = (
            state.interface,
            state.messages,
            state.peer,
            state.subscribed,
        ) else {
            return Err(SendError::NotConnected);
        };

        let piece = usize::from(state.mtu.saturating_sub(NOTIFY_OVERHEAD).max(1));
        drop(state);

        bytes
            .chunks(piece)
            .try_for_each(|chunk| self.server.notify(interface, connection, handle, chunk))
            .map_err(SendError::Esp)
    }

    /// Addresses of the peers the robot is bonded with.
    #[must_use]
    pub fn bonds() -> Vec<BdAddr> {
        // SAFETY: plain query of the Bluedroid bond storage.
        let stored = unsafe { sys::esp_ble_get_bond_device_num() };

        // SAFETY: an all-zero bond entry is a valid value of this plain C struct.
        let empty: sys::esp_ble_bond_dev_t = unsafe { core::mem::zeroed() };
        let mut bonds = vec![empty; usize::try_from(stored).unwrap_or(0)];
        let mut count = stored;

        // SAFETY: the list has room for `count` entries; Bluedroid writes at most that many
        // and stores the number it wrote in `count`.
        let result = sys::esp!(unsafe {
            sys::esp_ble_get_bond_device_list(&raw mut count, bonds.as_mut_ptr())
        });

        if result.is_err() {
            return Vec::new();
        }

        bonds.truncate(usize::try_from(count).unwrap_or(0));
        bonds
            .iter()
            .map(|bond| BdAddr::from_bytes(bond.bd_addr))
            .collect()
    }

    /// The state. A panic in another handler does not stop the link.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hands an event to whoever listens. Nobody listening is fine.
    fn emit(&self, event: Event) {
        let events = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = events.send(event);
    }

    /// Handles advertising and security events.
    fn on_gap(&self, event: &BleGapEvent<'_>) -> Result<(), EspError> {
        log::debug!("gap event: {event:?}");

        match event {
            BleGapEvent::ScanResponseConfigured(BtStatus::Success) => self.gap.start_advertising(),
            BleGapEvent::AdvertisingStarted(status) => {
                log::info!("advertising as \"{DEVICE_NAME}\": {status:?}");
                Ok(())
            }
            BleGapEvent::SecurityRequest => {
                log::info!("peer asks for security");
                self.answer_security(false)
            }
            BleGapEvent::NumericComparisonRequest => {
                log::info!("peer asks to confirm a number");
                self.answer_security(true)
            }
            BleGapEvent::AuthenticationComplete { bd_addr, status } => {
                log::info!("security with {bd_addr}: {status:?}");
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Accepts a pairing request of the peer, or the number it shows, as the C++ firmware
    /// does: the robot has no way to ask anyone.
    fn answer_security(&self, numeric_comparison: bool) -> Result<(), EspError> {
        let Some((_, peer)) = self.state().peer else {
            return Ok(());
        };

        let mut address = peer.addr();

        // SAFETY: the address is a valid six-byte buffer for the duration of the call.
        sys::esp!(unsafe {
            if numeric_comparison {
                sys::esp_ble_confirm_reply(address.as_mut_ptr(), true)
            } else {
                sys::esp_ble_gap_security_rsp(address.as_mut_ptr(), true)
            }
        })
    }

    /// Handles events of the GATT server.
    fn on_server(&self, interface: GattInterface, event: &GattsEvent<'_>) -> Result<(), EspError> {
        log::debug!("server event: {event:?}");

        match *event {
            GattsEvent::ServiceRegistered {
                status: GattStatus::Ok,
                ..
            } => self.announce(interface),
            GattsEvent::ServiceCreated {
                status: GattStatus::Ok,
                service_handle,
                ..
            } => {
                self.state().service = Some(service_handle);
                self.add_messages(service_handle)
            }
            GattsEvent::CharacteristicAdded {
                status: GattStatus::Ok,
                attr_handle,
                service_handle,
                ..
            } => self.on_characteristic(service_handle, attr_handle),
            GattsEvent::DescriptorAdded {
                status: GattStatus::Ok,
                attr_handle,
                service_handle,
                ..
            } => {
                self.state().client_config = Some(attr_handle);
                self.add_commands(service_handle)
            }
            GattsEvent::PeerConnected {
                conn_id,
                addr,
                ref conn_params,
                ..
            } => {
                log::info!("{addr} connected: {conn_params:?}");
                let mut state = self.state();
                state.peer = Some((conn_id, addr));
                state.mtu = DEFAULT_MTU;
                state.subscribed = false;
                Ok(())
            }
            GattsEvent::Mtu { mtu, .. } => {
                log::info!("attribute payload is now {mtu} bytes");
                self.state().mtu = mtu;
                Ok(())
            }
            GattsEvent::PeerDisconnected { addr, reason, .. } => {
                log::info!("{addr} disconnected: {reason:?}");
                let mut state = self.state();
                state.peer = None;
                state.subscribed = false;
                drop(state);

                self.emit(Event::Disconnected);
                self.gap.start_advertising()
            }
            GattsEvent::Write {
                conn_id,
                trans_id,
                handle,
                need_rsp,
                is_prep,
                value,
                ..
            } => {
                if !is_prep {
                    self.on_write(handle, value);
                }

                if need_rsp {
                    self.acknowledge(interface, conn_id, trans_id)?;
                }

                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Sets the device name and the advertising data, and creates the service.
    fn announce(&self, interface: GattInterface) -> Result<(), EspError> {
        self.state().interface = Some(interface);

        self.gap.set_device_name(DEVICE_NAME)?;
        self.gap.set_adv_conf(&AdvConfiguration {
            appearance: AppearanceCategory::Computer,
            flag: ADV_FLAGS,
            service_uuid: Some(BtUuid::uuid128(ADVERTISED_UUID)),
            ..AdvConfiguration::default()
        })?;
        self.gap.set_adv_conf(&AdvConfiguration {
            set_scan_rsp: true,
            include_name: true,
            ..AdvConfiguration::default()
        })?;

        let service = GattServiceId {
            id: GattId {
                uuid: uuid(SERVICE_UUID),
                inst_id: 0,
            },
            is_primary: true,
        };

        self.server
            .create_service(interface, &service, SERVICE_HANDLES)
    }

    /// Adds the characteristic that notifies messages. It comes first, so that the
    /// descriptor added next belongs to it.
    fn add_messages(&self, service: Handle) -> Result<(), EspError> {
        let messages = GattCharacteristic::new(
            uuid(MESSAGE_UUID),
            Permission::Read.into(),
            Property::Notify.into(),
            butterbot_protocol::MAX_MESSAGE_LEN,
            AutoResponse::ByApp,
        );

        self.server.add_characteristic(service, &messages, &[])
    }

    /// Continues the set-up of the service after a characteristic was added.
    fn on_characteristic(&self, service: Handle, handle: Handle) -> Result<(), EspError> {
        let mut state = self.state();

        if state.messages.is_none() {
            state.messages = Some(handle);
            drop(state);

            let client_config = GattDescriptor::new(
                BtUuid::uuid16(CLIENT_CONFIG_UUID),
                Permission::Read | Permission::Write,
            );

            return self.server.add_descriptor(service, &client_config);
        }

        state.commands = Some(handle);
        drop(state);

        self.server.start_service(service)
    }

    /// Adds the characteristic the controller writes commands to.
    fn add_commands(&self, service: Handle) -> Result<(), EspError> {
        let commands = GattCharacteristic::new(
            uuid(COMMAND_UUID),
            Permission::Write.into(),
            Property::Write.into(),
            MAX_COMMAND_LEN,
            AutoResponse::ByApp,
        );

        self.server.add_characteristic(service, &commands, &[])
    }

    /// Handles a write of the peer: a command, or the switch for the notifications.
    fn on_write(&self, handle: Handle, value: &[u8]) {
        let mut state = self.state();

        if state.client_config == Some(handle) {
            let subscribed = value.first().is_some_and(|flags| flags & 1 != 0);
            let changed = state.subscribed != subscribed;
            state.subscribed = subscribed;
            drop(state);

            // The C++ firmware counts the link as connected from the subscription on.
            if changed && subscribed {
                self.emit(Event::Connected);
            }
        } else if state.commands == Some(handle) {
            drop(state);

            match Command::decode(value) {
                Some(command) => self.emit(Event::Command(command)),
                None => log::warn!("unknown command from the controller: {value:02x?}"),
            }
        }
    }

    /// Confirms a write that asks for a response.
    fn acknowledge(
        &self,
        interface: GattInterface,
        connection: ConnectionId,
        transfer: TransferId,
    ) -> Result<(), EspError> {
        self.server
            .send_response(interface, connection, transfer, GattStatus::Ok, None)
    }
}

/// A UUID of the protocol crate, which keeps them least significant byte first.
fn uuid(bytes: [u8; 16]) -> BtUuid {
    BtUuid::uuid128(u128::from_le_bytes(bytes))
}

/// The security settings of the C++ firmware: secure connections with bonding, no input or
/// output on the robot, encryption and identity keys in both directions.
fn security() -> SecurityConfiguration {
    SecurityConfiguration {
        auth_req_mode: AuthenticationRequest::SecureBonding,
        io_capabilities: IOCapabilities::NoInputNoOutput,
        initiator_key: Some(KeyMask::EncryptionKey | KeyMask::IdentityResolvingKey),
        responder_key: Some(KeyMask::EncryptionKey | KeyMask::IdentityResolvingKey),
        max_key_size: Some(16),
        ..SecurityConfiguration::default()
    }
}

/// Logs the error of an event handler; Bluedroid callbacks cannot return one.
fn report(result: Result<(), EspError>) {
    if let Err(error) = result {
        log::error!("Bluetooth call failed: {error}");
    }
}
