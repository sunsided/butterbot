//! The Bluetooth links to the controller and to the phone.
//!
//! The robot is a GATT server with two services of the same shape: the peer writes to one
//! characteristic and subscribes to notifications of the other. The controller uses one
//! service for its commands and the messages of the robot, the Android app the other for
//! lines of text. Names, UUIDs, advertising data, security settings and connection
//! parameters are those of the C++ firmware, so both peers find the robot as before.
//!
//! ```mermaid
//! sequenceDiagram
//!     participant P as Peer
//!     participant R as Robot
//!     R->>P: advertise
//!     P->>R: connect
//!     P->>R: subscribe to one service
//!     Note over R: Event::Connected(channel)
//!     P->>R: write
//!     Note over R: Event::Command or Event::PhoneData
//!     R->>P: notify
//! ```
//!
//! A peer owns the service it subscribed to until it unsubscribes or disconnects. Up to
//! [`MAX_PEERS`] peers are connected at a time; the robot advertises while there is room.

use butterbot_protocol::{COMMAND_UUID, Command, MESSAGE_UUID, Message, SERVICE_UUID};
use esp_idf_svc::bt::ble::gap::{
    AdvConfiguration, AppearanceCategory, AuthenticationRequest, BleGapEvent, EspBleGap,
    IOCapabilities, KeyMask, SecurityConfiguration,
};
use esp_idf_svc::bt::ble::gatt::server::{ConnectionId, EspGatts, GattsEvent, TransferId};
use esp_idf_svc::bt::ble::gatt::{
    self, AutoResponse, GattCharacteristic, GattDescriptor, GattId, GattInterface, GattResponse,
    GattServiceId, GattStatus, Handle, Permission, Property,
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

/// UUID of the service of the phone, least significant byte first: the Nordic UART service.
/// Its two characteristics have the UUIDs of those of the controller service.
const PHONE_SERVICE_UUID: [u8; 16] = [
    0x9e, 0xca, 0xdc, 0x24, 0x0e, 0xe5, 0xa9, 0xe0, 0x93, 0xf3, 0xa3, 0xb5, 0x01, 0x00, 0x40, 0x6e,
];

/// UUID of the descriptor through which a client switches notifications on and off.
const CLIENT_CONFIG_UUID: u16 = 0x2902;

/// Advertising flags: general discoverable, no classic Bluetooth.
const ADV_FLAGS: u8 = 0x02 | 0x04;

/// Handles a service needs: its declaration, two characteristics with a declaration and a
/// value each, and one descriptor.
const SERVICE_HANDLES: u16 = 6;

/// Most bytes one write may carry, prepared writes included.
const MAX_WRITE_LEN: usize = 1024;

/// Attribute payload of a link whose peer did not ask for more.
const DEFAULT_MTU: u16 = 23;

/// Bytes of the attribute payload that a notification cannot use. The protocol needs
/// three; the C++ firmware leaves four, and so does this.
const NOTIFY_OVERHEAD: u16 = 4;

/// Peers that can be connected at a time: the controller and the phone.
pub const MAX_PEERS: usize = 2;

/// Shortest connection interval the robot asks a peer for, in milliseconds.
const INTERVAL_MIN_MS: u32 = 30;

/// Longest connection interval the robot asks a peer for, in milliseconds.
const INTERVAL_MAX_MS: u32 = 50;

/// Time without an answer after which a peer counts as lost, in milliseconds. This is how
/// long the robot keeps driving when the controller vanishes.
const SUPERVISION_TIMEOUT_MS: u32 = 4000;

/// The two services of the robot, named after the peer that uses them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Channel {
    /// Commands from the controller, messages to it.
    Controller,
    /// Lines of text from and to the Android app.
    Phone,
}

impl Channel {
    /// Both channels, in the order their services are created.
    const ALL: [Self; 2] = [Self::Controller, Self::Phone];

    /// UUID of the service of the channel.
    fn service_uuid(self) -> BtUuid {
        uuid(match self {
            Self::Controller => SERVICE_UUID,
            Self::Phone => PHONE_SERVICE_UUID,
        })
    }
}

/// What happens on the links.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A peer subscribed to the channel and listens on it.
    Connected(Channel),
    /// The peer of the channel unsubscribed or is gone.
    Disconnected(Channel),
    /// The controller sent a command.
    Command(Command),
    /// The phone sent bytes: lines of text, possibly cut anywhere.
    PhoneData(Vec<u8>),
}

/// Why something could not be sent.
#[derive(Debug)]
pub enum SendError {
    /// No peer listens on the channel.
    NotConnected,
    /// The message is too long for the link.
    TooLong,
    /// The Bluetooth stack refused it.
    Esp(EspError),
}

impl core::fmt::Display for SendError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotConnected => f.write_str("no peer is connected"),
            Self::TooLong => f.write_str("message is too long for the link"),
            Self::Esp(error) => write!(f, "Bluetooth: {error}"),
        }
    }
}

impl std::error::Error for SendError {}

/// One of the two GATT services.
struct Service {
    /// The channel the service carries.
    channel: Channel,
    /// Handle of the service; `None` until Bluedroid created it.
    handle: Option<Handle>,
    /// Value handle of the characteristic that notifies.
    notify: Option<Handle>,
    /// Handle of the descriptor that switches the notifications.
    client_config: Option<Handle>,
    /// Value handle of the characteristic the peer writes to.
    write: Option<Handle>,
    /// The peer that subscribed and with that owns the service.
    subscriber: Option<BdAddr>,
    /// Bytes of a write that arrives in pieces and is not complete yet.
    prepared: Vec<u8>,
}

impl Service {
    /// A service that is not created yet.
    const fn new(channel: Channel) -> Self {
        Self {
            channel,
            handle: None,
            notify: None,
            client_config: None,
            write: None,
            subscriber: None,
            prepared: Vec::new(),
        }
    }
}

/// A connected peer.
struct Peer {
    /// Its connection.
    connection: ConnectionId,
    /// Its address.
    address: BdAddr,
    /// Attribute payload agreed with it.
    mtu: u16,
    /// Whether it may still be pairing. The robot does not advertise meanwhile, as the C++
    /// firmware does not.
    settling: bool,
    /// Whether the connection parameters wait for the encryption to finish.
    parameters_due: bool,
}

/// What the link knows about its services and peers.
struct State {
    /// Interface of the server registration; `None` until Bluedroid confirms it.
    interface: Option<GattInterface>,
    /// The two services.
    services: [Service; 2],
    /// Index of the service that is being created; services are created one by one.
    building: usize,
    /// The connected peers.
    peers: Vec<Peer>,
}

impl State {
    /// The service with the given service handle.
    fn service_mut(&mut self, handle: Handle) -> Option<&mut Service> {
        self.services
            .iter_mut()
            .find(|service| service.handle == Some(handle))
    }

    /// The peer with the given address.
    fn peer_mut(&mut self, address: BdAddr) -> Option<&mut Peer> {
        self.peers.iter_mut().find(|peer| peer.address == address)
    }

    /// The peer a security event is about. A peer may pair under another address than it
    /// connected with; then it is the only one that is still settling.
    fn pairing_peer_mut(&mut self, address: BdAddr) -> Option<&mut Peer> {
        if self.peers.iter().any(|peer| peer.address == address) {
            return self.peer_mut(address);
        }

        let mut settling = self.peers.iter_mut().filter(|peer| peer.settling);

        match (settling.next(), settling.next()) {
            (Some(peer), None) => Some(peer),
            _ => None,
        }
    }

    /// Whether the robot should advertise: there is room for a peer and nobody is pairing.
    fn wants_advertising(&self) -> bool {
        self.peers.len() < MAX_PEERS && !self.peers.iter().any(|peer| peer.settling)
    }
}

/// What a write of a peer means.
enum Written {
    /// The peer switched notifications of a channel on or off.
    Subscription(Channel, bool),
    /// The peer wrote data to a channel.
    Data(Channel),
}

/// The links to the controller and the phone.
pub struct Link {
    /// Advertising, security and bonding.
    gap: EspBleGap<'static, Ble, Driver>,
    /// The robot as GATT server.
    server: EspGatts<'static, Ble, Driver>,
    /// State of the services and the peers.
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
            state: Mutex::new(State {
                interface: None,
                services: Channel::ALL.map(Service::new),
                building: 0,
                peers: Vec::new(),
            }),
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

    /// Sends a message to the controller.
    ///
    /// # Errors
    ///
    /// See [`SendError`].
    pub fn send(&self, message: &Message) -> Result<(), SendError> {
        let bytes = message.encode().map_err(|_| SendError::TooLong)?;

        self.notify(Channel::Controller, &bytes)
    }

    /// Sends bytes to the phone.
    ///
    /// # Errors
    ///
    /// See [`SendError`].
    pub fn send_to_phone(&self, bytes: &[u8]) -> Result<(), SendError> {
        self.notify(Channel::Phone, bytes)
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

    /// Notifies the peer of a channel. Bytes that do not fit into one notification go out
    /// in pieces, as the C++ firmware sends them.
    fn notify(&self, channel: Channel, bytes: &[u8]) -> Result<(), SendError> {
        let state = self.state();
        let service = &state.services[channel as usize];
        let peer = service
            .subscriber
            .and_then(|address| state.peers.iter().find(|peer| peer.address == address));

        let (Some(interface), Some(handle), Some(peer)) = (state.interface, service.notify, peer)
        else {
            return Err(SendError::NotConnected);
        };

        let connection = peer.connection;
        let piece = usize::from(peer.mtu.saturating_sub(NOTIFY_OVERHEAD).max(1));
        drop(state);

        bytes
            .chunks(piece)
            .try_for_each(|chunk| self.server.notify(interface, connection, handle, chunk))
            .map_err(SendError::Esp)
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

    /// Starts advertising if there is room for a peer and nobody is pairing.
    fn advertise_if_wanted(&self) -> Result<(), EspError> {
        if self.state().wants_advertising() {
            self.gap.start_advertising()?;
        }

        Ok(())
    }

    /// Asks a peer for the connection parameters of the C++ firmware.
    fn request_parameters(&self, address: BdAddr) -> Result<(), EspError> {
        self.gap.set_conn_params_conf(
            address,
            INTERVAL_MIN_MS,
            INTERVAL_MAX_MS,
            0,
            SUPERVISION_TIMEOUT_MS,
        )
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
                self.on_secured(*bd_addr, *status == BtStatus::Success)
            }
            BleGapEvent::ConnectionParamsConfigured {
                addr,
                status,
                conn_int,
                ..
            } => {
                log::info!("connection parameters of {addr}: {status:?}, interval {conn_int}");
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Accepts a pairing request of a peer, or the number it shows, as the C++ firmware
    /// does: the robot has no way to ask anyone.
    ///
    /// Bluedroid does not say which peer asks; it is the one that is still settling.
    fn answer_security(&self, numeric_comparison: bool) -> Result<(), EspError> {
        let state = self.state();
        let Some(peer) = state.peers.iter().rev().find(|peer| peer.settling) else {
            return Ok(());
        };

        let mut address = peer.address.addr();
        drop(state);

        // SAFETY: the address is a valid six-byte buffer for the duration of the call.
        sys::esp!(unsafe {
            if numeric_comparison {
                sys::esp_ble_confirm_reply(address.as_mut_ptr(), true)
            } else {
                sys::esp_ble_gap_security_rsp(address.as_mut_ptr(), true)
            }
        })
    }

    /// Continues after the pairing or encryption with a peer ended, well or not.
    fn on_secured(&self, address: BdAddr, success: bool) -> Result<(), EspError> {
        let mut state = self.state();
        let Some(peer) = state.pairing_peer_mut(address) else {
            return Ok(());
        };

        peer.settling = false;
        let parameters_for = (success && peer.parameters_due).then_some(peer.address);
        peer.parameters_due = false;
        drop(state);

        if let Some(address) = parameters_for {
            self.request_parameters(address)?;
        }

        self.advertise_if_wanted()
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
            } => self.on_service_created(service_handle),
            GattsEvent::CharacteristicAdded {
                status: GattStatus::Ok,
                attr_handle,
                service_handle,
                ..
            } => self.on_characteristic(interface, service_handle, attr_handle),
            GattsEvent::DescriptorAdded {
                status: GattStatus::Ok,
                attr_handle,
                service_handle,
                ..
            } => self.on_descriptor(service_handle, attr_handle),
            GattsEvent::PeerConnected {
                conn_id,
                addr,
                ref conn_params,
                ..
            } => {
                log::info!("{addr} connected: {conn_params:?}");
                self.on_connected(conn_id, addr)
            }
            GattsEvent::Mtu { conn_id, mtu } => {
                log::info!("attribute payload of connection {conn_id} is now {mtu} bytes");
                let mut state = self.state();

                if let Some(peer) = state
                    .peers
                    .iter_mut()
                    .find(|peer| peer.connection == conn_id)
                {
                    peer.mtu = mtu;
                }

                Ok(())
            }
            GattsEvent::PeerDisconnected { addr, reason, .. } => {
                log::info!("{addr} disconnected: {reason:?}");
                self.on_disconnected(addr)
            }
            GattsEvent::Write {
                conn_id,
                trans_id,
                addr,
                handle,
                offset,
                need_rsp,
                is_prep,
                value,
            } => {
                let status = self.on_write(addr, handle, offset, is_prep, value);

                if need_rsp {
                    let echo =
                        (is_prep && status == GattStatus::Ok).then_some((handle, offset, value));
                    self.respond(interface, conn_id, trans_id, status, echo)?;
                }

                Ok(())
            }
            GattsEvent::ExecWrite {
                conn_id,
                trans_id,
                canceled,
                ..
            } => {
                self.on_exec_write(canceled);
                self.respond(interface, conn_id, trans_id, GattStatus::Ok, None)
            }
            _ => Ok(()),
        }
    }

    /// Sets the device name and the advertising data, and creates the first service.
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

        self.create_service(interface, Channel::ALL[0])
    }

    /// Asks Bluedroid for the service of a channel.
    fn create_service(&self, interface: GattInterface, channel: Channel) -> Result<(), EspError> {
        let service = GattServiceId {
            id: GattId {
                uuid: channel.service_uuid(),
                inst_id: 0,
            },
            is_primary: true,
        };

        self.server
            .create_service(interface, &service, SERVICE_HANDLES)
    }

    /// Adds the notifying characteristic to a new service. It comes first, so that the
    /// descriptor added next belongs to it.
    fn on_service_created(&self, service: Handle) -> Result<(), EspError> {
        let mut state = self.state();
        let building = state.building;

        if let Some(slot) = state.services.get_mut(building) {
            slot.handle = Some(service);
        }

        drop(state);

        let notify = GattCharacteristic::new(
            uuid(MESSAGE_UUID),
            Permission::Read.into(),
            Property::Notify.into(),
            butterbot_protocol::MAX_MESSAGE_LEN,
            AutoResponse::ByApp,
        );

        self.server.add_characteristic(service, &notify, &[])
    }

    /// Continues the set-up of a service after a characteristic was added: after the first
    /// comes its descriptor, after the second the service starts and the next one is created.
    fn on_characteristic(
        &self,
        interface: GattInterface,
        service: Handle,
        handle: Handle,
    ) -> Result<(), EspError> {
        let mut state = self.state();
        let Some(slot) = state.service_mut(service) else {
            return Ok(());
        };

        if slot.notify.is_none() {
            slot.notify = Some(handle);
            drop(state);

            let client_config = GattDescriptor::new(
                BtUuid::uuid16(CLIENT_CONFIG_UUID),
                Permission::Read | Permission::Write,
            );

            return self.server.add_descriptor(service, &client_config);
        }

        slot.write = Some(handle);
        state.building += 1;
        let next = Channel::ALL.get(state.building).copied();
        drop(state);

        self.server.start_service(service)?;

        match next {
            Some(channel) => self.create_service(interface, channel),
            None => Ok(()),
        }
    }

    /// Adds the characteristic the peer writes to, after the descriptor of the first.
    fn on_descriptor(&self, service: Handle, handle: Handle) -> Result<(), EspError> {
        if let Some(slot) = self.state().service_mut(service) {
            slot.client_config = Some(handle);
        }

        let write = GattCharacteristic::new(
            uuid(COMMAND_UUID),
            Permission::Write.into(),
            Property::Write.into(),
            MAX_WRITE_LEN,
            AutoResponse::ByApp,
        );

        self.server.add_characteristic(service, &write, &[])
    }

    /// Takes in a new peer.
    fn on_connected(&self, connection: ConnectionId, address: BdAddr) -> Result<(), EspError> {
        // A peer the robot is bonded with encrypts the link first; its parameters wait for
        // that, as in the C++ firmware.
        let bonded = Self::bonds().contains(&address);

        let mut state = self.state();
        state.peers.retain(|peer| peer.address != address);
        state.peers.push(Peer {
            connection,
            address,
            mtu: DEFAULT_MTU,
            settling: true,
            parameters_due: bonded,
        });
        let full = state.peers.len() >= MAX_PEERS;
        drop(state);

        if !bonded {
            self.request_parameters(address)?;
        }

        if full {
            self.gap.stop_advertising()?;
        }

        Ok(())
    }

    /// Forgets a peer, frees the services it owned and advertises again.
    fn on_disconnected(&self, address: BdAddr) -> Result<(), EspError> {
        let mut state = self.state();
        state.peers.retain(|peer| peer.address != address);

        let mut freed = Vec::new();

        for service in &mut state.services {
            if service.subscriber == Some(address) {
                service.subscriber = None;
                service.prepared.clear();
                freed.push(service.channel);
            }
        }

        drop(state);

        for channel in freed {
            self.emit(Event::Disconnected(channel));
        }

        self.advertise_if_wanted()
    }

    /// Handles a write of a peer: data, or the switch for the notifications.
    fn on_write(
        &self,
        address: BdAddr,
        handle: Handle,
        offset: u16,
        prepared: bool,
        value: &[u8],
    ) -> GattStatus {
        let mut state = self.state();

        let written = state.services.iter().find_map(|service| {
            if service.client_config == Some(handle) {
                let subscribe = value.first().is_some_and(|flags| flags & 1 != 0);
                Some(Written::Subscription(service.channel, subscribe))
            } else if service.write == Some(handle) {
                Some(Written::Data(service.channel))
            } else {
                None
            }
        });

        match written {
            Some(Written::Subscription(channel, subscribe)) if !prepared => {
                let service = &mut state.services[channel as usize];
                let owner = service.subscriber;

                if subscribe && owner.is_none() {
                    service.subscriber = Some(address);

                    // The app never pairs, so its peer is settled once it claimed its service.
                    let settled = channel == Channel::Phone;

                    if let Some(peer) = state.peer_mut(address).filter(|_| settled) {
                        peer.settling = false;
                    }

                    drop(state);
                    self.emit(Event::Connected(channel));

                    if settled {
                        report(self.advertise_if_wanted());
                    }
                } else if !subscribe && owner == Some(address) {
                    service.subscriber = None;
                    service.prepared.clear();
                    drop(state);
                    self.emit(Event::Disconnected(channel));
                }

                GattStatus::Ok
            }
            Some(Written::Data(channel)) => {
                let service = &mut state.services[channel as usize];

                // Only the controller that owns the service may command the robot.
                if channel == Channel::Controller && service.subscriber != Some(address) {
                    log::warn!("dropped a command of {address}, which is not the controller");
                    return GattStatus::Ok;
                }

                if !prepared {
                    drop(state);
                    self.deliver(channel, value);
                    return GattStatus::Ok;
                }

                if usize::from(offset) > service.prepared.len() {
                    return GattStatus::InvalidOffset;
                }

                if usize::from(offset) + value.len() > MAX_WRITE_LEN {
                    return GattStatus::InvalidAttrLen;
                }

                service.prepared.truncate(usize::from(offset));
                service.prepared.extend_from_slice(value);

                GattStatus::Ok
            }
            _ => GattStatus::Ok,
        }
    }

    /// Ends a write that arrived in pieces: hands the collected bytes on, or drops them.
    fn on_exec_write(&self, canceled: bool) {
        let mut state = self.state();
        let complete: Vec<(Channel, Vec<u8>)> = state
            .services
            .iter_mut()
            .filter(|service| !service.prepared.is_empty())
            .map(|service| (service.channel, core::mem::take(&mut service.prepared)))
            .collect();
        drop(state);

        if canceled {
            return;
        }

        for (channel, bytes) in complete {
            self.deliver(channel, &bytes);
        }
    }

    /// Hands data of a peer on as an event.
    fn deliver(&self, channel: Channel, bytes: &[u8]) {
        match channel {
            Channel::Controller => match Command::decode(bytes) {
                Some(command) => self.emit(Event::Command(command)),
                None => log::warn!("unknown command from the controller: {bytes:02x?}"),
            },
            Channel::Phone => self.emit(Event::PhoneData(bytes.to_vec())),
        }
    }

    /// Answers a write that asks for a response. A piece of a prepared write is echoed, as
    /// the protocol asks.
    fn respond(
        &self,
        interface: GattInterface,
        connection: ConnectionId,
        transfer: TransferId,
        status: GattStatus,
        echo: Option<(Handle, u16, &[u8])>,
    ) -> Result<(), EspError> {
        let Some((handle, offset, value)) = echo else {
            return self
                .server
                .send_response(interface, connection, transfer, status, None);
        };

        // The response holds a buffer of 600 bytes; keep it off the small Bluetooth stack.
        let mut response = Box::new(GattResponse::new());
        response.attr_handle(handle).offset(offset).value(value)?;

        self.server
            .send_response(interface, connection, transfer, status, Some(&response))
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
