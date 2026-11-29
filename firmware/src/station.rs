//! The robot as a station in the Wi-Fi network of the controller.
//!
//! The controller opens an access point and sends its name and password with the command
//! that starts remote control. The robot joins it for as long as remote control lasts; the
//! camera feed travels over it.

use butterbot_protocol::Network;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::WifiModem;
use esp_idf_svc::ipv4::{self, ClientSettings, Mask, Subnet};
use esp_idf_svc::netif::{EspNetif, NetifConfiguration, NetifStack};
use esp_idf_svc::sys::EspError;
use esp_idf_svc::wifi::{
    AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi, ScanMethod, WifiDriver,
};
use std::net::Ipv4Addr;

/// Address of the robot in the network of the controller. The controller hands out none, so
/// both sides use fixed ones, as in the C++ firmware.
pub const ROBOT_ADDRESS: Ipv4Addr = Ipv4Addr::new(11, 0, 0, 2);

/// Address of the controller in its network.
pub const CONTROLLER_ADDRESS: Ipv4Addr = Ipv4Addr::new(11, 0, 0, 1);

/// Length of the network part of the addresses, in bits.
const NETWORK_BITS: u8 = 24;

/// The Wi-Fi channel of the network of the controller.
const CONTROLLER_CHANNEL: u8 = 1;

/// Why the robot could not join a network.
#[derive(Debug)]
pub enum Error {
    /// Name or password of the network are not text, or too long.
    Credentials,
    /// The Wi-Fi driver failed.
    Esp(EspError),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Credentials => f.write_str("name or password of the network are not usable"),
            Self::Esp(error) => write!(f, "Wi-Fi: {error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<EspError> for Error {
    fn from(error: EspError) -> Self {
        Self::Esp(error)
    }
}

/// The Wi-Fi station of the robot. The radio is off until [`Station::join`].
pub struct Station {
    /// The driver, with calls that wait for their result.
    wifi: BlockingWifi<EspWifi<'static>>,
}

impl Station {
    /// Sets up the driver without switching the radio on.
    ///
    /// The driver gets no storage: the network changes with every session, and the NVS
    /// partition stays as it is.
    ///
    /// # Errors
    ///
    /// Returns the error of the Wi-Fi driver.
    pub fn new(modem: WifiModem<'static>, events: EspSystemEventLoop) -> Result<Self, EspError> {
        let fixed = ipv4::ClientConfiguration::Fixed(ClientSettings {
            ip: ROBOT_ADDRESS,
            subnet: Subnet {
                gateway: CONTROLLER_ADDRESS,
                mask: Mask(NETWORK_BITS),
            },
            dns: None,
            secondary_dns: None,
        });
        let interface = EspNetif::new_with_conf(&NetifConfiguration {
            ip_configuration: Some(ipv4::Configuration::Client(fixed)),
            ..NetifConfiguration::wifi_default_client()
        })?;

        let driver = WifiDriver::new(modem, events.clone(), None)?;
        let wifi = EspWifi::wrap_all(driver, interface, EspNetif::new(NetifStack::Ap)?)?;

        Ok(Self {
            wifi: BlockingWifi::wrap(wifi, events)?,
        })
    }

    /// Joins the network and waits until it is usable. Returns the address of the robot.
    ///
    /// # Errors
    ///
    /// See [`Error`]. The radio is off again after a failure.
    pub fn join(&mut self, network: &Network) -> Result<Ipv4Addr, Error> {
        // shortcut: no scan before connecting, unlike the C++ firmware; add one if the
        // access point is not found reliably.
        let configuration = Configuration::Client(ClientConfiguration {
            ssid: text(network.ssid())?
                .try_into()
                .map_err(|_| Error::Credentials)?,
            password: text(network.password())?
                .try_into()
                .map_err(|_| Error::Credentials)?,
            auth_method: AuthMethod::WPA2Personal,
            // The controller is on channel 1, as the C++ firmware assumes too. Starting
            // there and taking the first match saves a scan of all channels, which took
            // five seconds with Bluetooth active.
            channel: Some(CONTROLLER_CHANNEL),
            scan_method: ScanMethod::FastScan,
            ..ClientConfiguration::default()
        });

        let joined = self.connect(&configuration);

        if joined.is_err() {
            self.leave();
        }

        Ok(joined?)
    }

    /// Whether the robot is in a network right now.
    #[must_use]
    pub fn is_joined(&self) -> bool {
        self.wifi.is_connected().unwrap_or(false)
    }

    /// Leaves the network and switches the radio off. Does nothing if it is off already.
    pub fn leave(&mut self) {
        if let Err(error) = self.wifi.stop() {
            log::warn!("cannot stop Wi-Fi: {error}");
        }
    }

    /// Starts the radio, connects with the given settings and waits for the link.
    fn connect(&mut self, configuration: &Configuration) -> Result<Ipv4Addr, EspError> {
        self.wifi.set_configuration(configuration)?;
        self.wifi.start()?;
        self.wifi.connect()?;
        self.wifi.wait_netif_up()?;

        Ok(self.wifi.wifi().sta_netif().get_ip_info()?.ip)
    }
}

/// A field of the network as text.
fn text(field: &[u8]) -> Result<&str, Error> {
    core::str::from_utf8(field).map_err(|_| Error::Credentials)
}
