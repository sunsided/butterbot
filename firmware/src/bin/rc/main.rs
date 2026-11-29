//! Phase 4, second step: remote control without motors.
//!
//! When the controller starts remote control, the robot joins its Wi-Fi network and reports
//! that there is no camera feed. The controller then opens its remote-control screen and
//! sends the joystick position, which is logged. Nothing is carried out: the motors stay
//! off.

use butterbot_firmware::diagnostics::free_internal_ram;
use butterbot_firmware::link::{Event, Link};
use butterbot_firmware::station::Station;
use butterbot_protocol::{Action, Command, Message, Network, Rc};
use esp_idf_svc::bt::BtDriver;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys;
use std::error::Error;
use std::sync::Arc;

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let (wifi_modem, bluetooth_modem) = peripherals.modem.split();

    // Never `take()`: it erases the partition when it is full or has a newer format, and
    // the partition holds the bonds and settings of the stock firmware.
    let nvs = EspDefaultNvsPartition::take_with(false)?;
    let driver = Arc::new(BtDriver::new(bluetooth_modem, Some(nvs))?);
    let (link, events) = Link::start(driver)?;
    let mut station = Station::new(wifi_modem, EspSystemEventLoop::take()?)?;

    log::info!("{} bytes of internal RAM free", free_internal_ram());

    for event in events {
        match event {
            Event::Command(Command::EnterRc(network)) => enter(&link, &mut station, &network),
            Event::Command(Command::ExitRc) | Event::Disconnected => {
                log::info!("{event:?}: leaving the network");
                station.leave();
            }
            _ => log::info!("{event:?}"),
        }
    }

    Ok(())
}

/// Joins the network of the controller and tells it that no camera feed will come.
fn enter(link: &Link, station: &mut Station, network: &Network) {
    log::info!("joining \"{}\"", String::from_utf8_lossy(network.ssid()));

    match station.join(network) {
        Ok(address) => {
            log::info!(
                "joined as {address}; {} bytes of internal RAM free",
                free_internal_ram()
            );
        }
        Err(error) => {
            log::error!("cannot join: {error}");
            return;
        }
    }

    let no_feed = Message {
        action: Action::Rc(Rc::FeedStatus),
        payload: vec![0],
    };

    if let Err(error) = link.send(&no_feed) {
        log::error!("cannot report the feed status: {error}");
    }
}
