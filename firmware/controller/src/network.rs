//! The Wi-Fi network of the controller, over which the robot sends the pictures of its
//! camera during remote control. `WiFiAccessPoint` of the C++ firmware.
//!
//! The network is hidden, takes one station and has a new random name and password after
//! every start. The robot gets both over Bluetooth with the command that starts remote
//! control. Nobody hands out addresses: the controller is [`ADDRESS`], the robot knows
//! its own.

use butterbot_protocol::Network;
use esp_idf_svc::eventloop::{EspSubscription, EspSystemEventLoop, System};
use esp_idf_svc::hal::modem::WifiModem;
use esp_idf_svc::ipv4::{self, Mask, RouterConfiguration, Subnet};
use esp_idf_svc::netif::{EspNetif, NetifConfiguration, NetifStack};
use esp_idf_svc::sys::{self, EspError};
use esp_idf_svc::wifi::{
    AccessPointConfiguration, AuthMethod, Configuration, EspWifi, WifiDriver, WifiEvent,
};
use std::net::Ipv4Addr;
use std::sync::mpsc::{self, Receiver};

/// Address of the controller in its network, as in the C++ firmware.
pub const ADDRESS: Ipv4Addr = Ipv4Addr::new(11, 0, 0, 1);

/// Length of the network part of the addresses, in bits.
const NETWORK_BITS: u8 = 24;

/// The Wi-Fi channel of the network; the robot looks only there.
const CHANNEL: u8 = 1;

/// What name and password are made of.
const CHARSET: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// How many characters name and password have: a zero ends each on the wire.
const TEXT_LEN: usize = Network::FIELD_LEN - 1;

/// The robot joining or leaving the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// The robot joined.
    Joined,
    /// The robot left.
    Left,
}

/// The running network of the controller.
pub struct AccessPoint {
    /// Name and password, as the robot gets them.
    network: Network,
    /// The driver; the network ends with it.
    _wifi: EspWifi<'static>,
    /// Tells when the robot joins or leaves.
    _subscription: EspSubscription<'static, System>,
}

impl AccessPoint {
    /// Starts the network. The receiver tells when the robot joins or leaves.
    ///
    /// The driver gets no storage: name and password live only until the controller is
    /// switched off, and the NVS partition stays as it is.
    ///
    /// # Errors
    ///
    /// Returns the error of the Wi-Fi driver.
    pub fn start(
        modem: WifiModem<'static>,
        events: &EspSystemEventLoop,
    ) -> Result<(Self, Receiver<Presence>), EspError> {
        let (name, name_text) = random_text();
        let (password, password_text) = random_text();
        let router = RouterConfiguration {
            subnet: Subnet {
                gateway: ADDRESS,
                mask: Mask(NETWORK_BITS),
            },
            // The feed needs the only UDP socket there is.
            dhcp_enabled: false,
            dns: None,
            secondary_dns: None,
        };
        let interface = EspNetif::new_with_conf(&NetifConfiguration {
            ip_configuration: Some(ipv4::Configuration::Router(router)),
            ..NetifConfiguration::wifi_default_router()
        })?;
        let driver = WifiDriver::new(modem, events.clone(), None)?;
        let mut wifi = EspWifi::wrap_all(driver, EspNetif::new(NetifStack::Sta)?, interface)?;
        let (sender, receiver) = mpsc::channel();
        let subscription = events.subscribe::<WifiEvent, _>(move |event| {
            let presence = match event {
                WifiEvent::ApStaConnected(_) => Presence::Joined,
                WifiEvent::ApStaDisconnected(_) => Presence::Left,
                _ => return,
            };

            // Nobody listens once the controller switches off.
            let _ = sender.send(presence);
        })?;

        wifi.set_configuration(&Configuration::AccessPoint(AccessPointConfiguration {
            ssid: name_text.as_str().try_into().unwrap_or_default(),
            ssid_hidden: true,
            channel: CHANNEL,
            auth_method: AuthMethod::WPA2Personal,
            password: password_text.as_str().try_into().unwrap_or_default(),
            max_connections: 1,
            ..AccessPointConfiguration::default()
        }))?;
        wifi.start()?;

        log::info!(
            "network: {:?}, up: {:?}",
            wifi.ap_netif().get_ip_info().map(|info| info.ip),
            wifi.ap_netif().is_up()
        );

        Ok((
            Self {
                network: Network {
                    ssid: name,
                    password,
                },
                _wifi: wifi,
                _subscription: subscription,
            },
            receiver,
        ))
    }

    /// Name and password of the network, for the robot.
    #[must_use]
    pub fn network(&self) -> Network {
        self.network
    }
}

/// Random letters and digits from the generator of the chip, as a field for the wire and
/// as text.
///
/// The C++ firmware means to do the same, but takes the size of a pointer for the number
/// of characters to choose from, so its names are made of `0`, `1` and `2` only.
fn random_text() -> ([u8; Network::FIELD_LEN], String) {
    let mut field = [0; Network::FIELD_LEN];

    // SAFETY: the pointer and the length are those of the part of the field to fill.
    unsafe { sys::esp_fill_random(field.as_mut_ptr().cast(), TEXT_LEN) };

    for byte in &mut field[..TEXT_LEN] {
        // The few numbers that make some characters a little more likely do not matter
        // for a password that lives for one session.
        *byte = CHARSET[usize::from(*byte) % CHARSET.len()];
    }

    let text = String::from_utf8_lossy(&field[..TEXT_LEN]).into_owned();

    (field, text)
}
