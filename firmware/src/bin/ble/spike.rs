//! The Bluetooth round of the spike, driven by Bluedroid events.
//!
//! ```mermaid
//! sequenceDiagram
//!     participant C as Central
//!     participant R as Robot
//!     R->>C: advertise
//!     C->>R: connect
//!     R->>R: open client on the same link
//!     R->>C: security request
//!     C->>R: pair and bond
//!     R->>C: find Generic Access, read Device Name
//!     C->>R: read greeting (encrypted)
//! ```

use esp_idf_svc::bt::ble::gap::{
    AdvConfiguration, AppearanceCategory, AuthenticationRequest, BleEncryption, BleGapEvent,
    EspBleGap, IOCapabilities, KeyMask, SecurityConfiguration,
};
use esp_idf_svc::bt::ble::gatt::client::{
    CharacteristicElement, EspGattc, GattAuthReq, GattcEvent, LinkRole,
};
use esp_idf_svc::bt::ble::gatt::server::{EspGatts, GattsEvent};
use esp_idf_svc::bt::ble::gatt::{
    self, AutoResponse, GattCharacteristic, GattId, GattInterface, GattServiceId, GattStatus,
    Handle, Permission, Property,
};
use esp_idf_svc::bt::{BdAddr, Ble, BtDriver, BtStatus, BtUuid};
use esp_idf_svc::sys::{self, EspError};
use std::sync::{Arc, Mutex, MutexGuard};

/// The Bluetooth driver, shared by the three Bluedroid front ends.
type Driver = Arc<BtDriver<'static, Ble>>;

/// Advertised name. Not the name of the stock firmware, so the two cannot be mixed up.
const DEVICE_NAME: &str = "ButterBot Rust 0b";

/// Application id for both the server and the client registration.
const APP_ID: u16 = 0;

/// MTU offered to the peer, as in the C++ firmware.
const LOCAL_MTU: u16 = 500;

/// Service the robot offers in this spike. Random; not a service of the C++ firmware.
const SERVICE_UUID: u128 = 0x6f1c_0b00_5a3e_4c59_9d1b_b07e_7b07_0b01;

/// Characteristic of [`SERVICE_UUID`] that holds [`GREETING`]. Readable on an encrypted link.
const GREETING_UUID: u128 = 0x6f1c_0b01_5a3e_4c59_9d1b_b07e_7b07_0b01;

/// The value of the greeting characteristic.
const GREETING: &[u8] = b"hello from Rust";

/// Generic Access service, present on every central.
const GENERIC_ACCESS_UUID: u16 = 0x1800;

/// Device Name characteristic of the Generic Access service.
const DEVICE_NAME_UUID: u16 = 0x2A00;

/// Advertising flags: general discoverable, no classic Bluetooth.
const ADV_FLAGS: u8 = 0x02 | 0x04;

/// What the spike knows about the current link.
#[derive(Default)]
struct Link {
    /// Interface of the client registration; `None` until Bluedroid confirms it.
    client_if: Option<GattInterface>,
    /// The connected central.
    peer: Option<BdAddr>,
    /// Connection id of the client side of the link; `None` until it is open.
    client_conn: Option<u16>,
    /// Handle range of the central's Generic Access service, once found.
    generic_access: Option<(Handle, Handle)>,
}

/// The spike: Bluedroid front ends plus the state of the one link it handles.
pub struct Spike {
    /// Advertising, security and bonding.
    gap: EspBleGap<'static, Ble, Driver>,
    /// The robot as GATT server.
    server: EspGatts<'static, Ble, Driver>,
    /// The robot as GATT client of the connected central.
    client: EspGattc<'static, Ble, Driver>,
    /// State of the current link.
    link: Mutex<Link>,
}

impl Spike {
    /// Brings up server, client and security, and starts the event handling.
    ///
    /// Advertising starts by itself once Bluedroid has taken the configuration.
    ///
    /// # Errors
    ///
    /// Returns the error of the first Bluedroid call that fails.
    pub fn start(driver: Driver) -> Result<Arc<Self>, EspError> {
        let spike = Arc::new(Self {
            gap: EspBleGap::new(driver.clone())?,
            server: EspGatts::new(driver.clone())?,
            client: EspGattc::new(driver)?,
            link: Mutex::default(),
        });

        let handler = Arc::clone(&spike);
        spike
            .gap
            .subscribe(move |event| report(handler.on_gap(&event)))?;

        let handler = Arc::clone(&spike);
        spike
            .server
            .subscribe(move |(interface, event)| report(handler.on_server(interface, &event)))?;

        let handler = Arc::clone(&spike);
        spike
            .client
            .subscribe(move |(interface, event)| report(handler.on_client(interface, &event)))?;

        gatt::set_local_mtu(LOCAL_MTU)?;
        spike.gap.set_security_conf(&security())?;
        spike.server.register_app(APP_ID)?;
        spike.client.register_app(APP_ID)?;
        Self::log_bonds();

        Ok(spike)
    }

    /// Logs how many bonds Bluedroid has stored.
    pub fn log_bonds() {
        // SAFETY: plain query of the Bluedroid bond storage, which answers zero while the stack
        // is down.
        let bonds = unsafe { sys::esp_ble_get_bond_device_num() };
        log::info!("stored bonds: {bonds}");
    }

    /// The link state. A panic in another handler does not stop the spike.
    fn link(&self) -> MutexGuard<'_, Link> {
        self.link
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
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
            BleGapEvent::AuthenticationComplete {
                bd_addr,
                status: BtStatus::Success,
            } => {
                log::info!("link to {bd_addr} is encrypted");
                Self::log_bonds();
                self.find_generic_access()
            }
            BleGapEvent::AuthenticationComplete { bd_addr, status } => {
                log::error!("pairing with {bd_addr} failed: {status:?}");
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Handles events of the robot's own GATT server.
    fn on_server(&self, interface: GattInterface, event: &GattsEvent<'_>) -> Result<(), EspError> {
        log::debug!("server event: {event:?}");

        match event {
            GattsEvent::ServiceRegistered {
                status: GattStatus::Ok,
                ..
            } => self.announce(interface),
            GattsEvent::ServiceCreated {
                status: GattStatus::Ok,
                service_handle,
                ..
            } => self.publish_greeting(*service_handle),
            GattsEvent::PeerConnected { addr, .. } => {
                log::info!("central {addr} connected");
                Ok(())
            }
            GattsEvent::Read { addr, .. } => {
                log::info!("central {addr} read the greeting");
                Ok(())
            }
            GattsEvent::PeerDisconnected { addr, .. } => {
                log::info!("central {addr} disconnected");
                let mut link = self.link();
                *link = Link {
                    client_if: link.client_if,
                    ..Link::default()
                };
                drop(link);

                self.gap.start_advertising()
            }
            _ => Ok(()),
        }
    }

    /// Handles events of the robot as client of the central.
    fn on_client(&self, interface: GattInterface, event: &GattcEvent<'_>) -> Result<(), EspError> {
        log::debug!("client event: {event:?}");

        match event {
            GattcEvent::ClientRegistered {
                status: GattStatus::Ok,
                ..
            } => {
                self.link().client_if = Some(interface);
                Ok(())
            }
            // Bluedroid reports every new link to the client side as well, with the address
            // type the server event lacks.
            GattcEvent::Connected {
                link_role: LinkRole::Slave,
                addr,
                addr_type,
                ..
            } => {
                self.link().peer = Some(*addr);
                self.client.open(interface, addr, *addr_type, true)
            }
            GattcEvent::Open {
                status: GattStatus::Ok,
                conn_id,
                addr,
                ..
            } => {
                log::info!("client side of the link to {addr} is open");
                self.link().client_conn = Some(*conn_id);
                self.gap
                    .set_encryption(*addr, BleEncryption::EncryptionMitm)
            }
            GattcEvent::Open { status, addr, .. } => {
                log::error!("could not open the client side of the link to {addr}: {status:?}");
                Ok(())
            }
            GattcEvent::SearchResult {
                start_handle,
                end_handle,
                ..
            } => {
                self.link().generic_access = Some((*start_handle, *end_handle));
                Ok(())
            }
            GattcEvent::SearchComplete { conn_id, .. } => {
                self.read_device_name(interface, *conn_id)
            }
            GattcEvent::ReadCharacteristic {
                status: GattStatus::Ok,
                value: Some(name),
                ..
            } => {
                log::info!("central calls itself \"{}\"", String::from_utf8_lossy(name));
                log::info!("spike 0b: bonded, and the robot read the central as client");
                Ok(())
            }
            GattcEvent::ReadCharacteristic { status, .. } => {
                log::error!("reading the central's device name failed: {status:?}");
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Sets the device name and the advertising data, and creates the spike's service.
    fn announce(&self, interface: GattInterface) -> Result<(), EspError> {
        self.gap.set_device_name(DEVICE_NAME)?;
        self.gap.set_adv_conf(&AdvConfiguration {
            appearance: AppearanceCategory::Computer,
            flag: ADV_FLAGS,
            service_uuid: Some(BtUuid::uuid128(SERVICE_UUID)),
            ..AdvConfiguration::default()
        })?;
        self.gap.set_adv_conf(&AdvConfiguration {
            set_scan_rsp: true,
            include_name: true,
            ..AdvConfiguration::default()
        })?;

        let service = GattServiceId {
            id: GattId {
                uuid: BtUuid::uuid128(SERVICE_UUID),
                inst_id: 0,
            },
            is_primary: true,
        };

        // One service declaration, one characteristic declaration, one value.
        self.server.create_service(interface, &service, 4)
    }

    /// Adds the greeting characteristic to the service and starts it.
    fn publish_greeting(&self, service: Handle) -> Result<(), EspError> {
        let greeting = GattCharacteristic::new(
            BtUuid::uuid128(GREETING_UUID),
            Permission::ReadEncrypted.into(),
            Property::Read.into(),
            GREETING.len(),
            AutoResponse::ByGatt,
        );

        self.server
            .add_characteristic(service, &greeting, GREETING)?;
        self.server.start_service(service)
    }

    /// Asks the central for its Generic Access service.
    fn find_generic_access(&self) -> Result<(), EspError> {
        let link = self.link();
        let (Some(interface), Some(conn)) = (link.client_if, link.client_conn) else {
            log::warn!("link is encrypted, but its client side is not open");
            return Ok(());
        };

        self.client
            .search_service(interface, conn, Some(&BtUuid::uuid16(GENERIC_ACCESS_UUID)))
    }

    /// Reads the Device Name of the central, once its Generic Access service is known.
    fn read_device_name(&self, interface: GattInterface, conn: u16) -> Result<(), EspError> {
        let Some((start, end)) = self.link().generic_access else {
            log::error!("central has no Generic Access service");
            return Ok(());
        };

        let mut found = [CharacteristicElement::new()];
        let count = self.client.get_characteristic_by_uuid(
            interface,
            conn,
            start,
            end,
            &BtUuid::uuid16(DEVICE_NAME_UUID),
            &mut found,
        );

        if !matches!(count, Ok(1..)) {
            log::error!("central has no Device Name characteristic: {count:?}");
            return Ok(());
        }

        self.client
            .read_characteristic(interface, conn, found[0].handle(), GattAuthReq::None)
    }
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
