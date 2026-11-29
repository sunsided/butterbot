//! Phase 4, first step: the link to the controller.
//!
//! Advertises like the stock firmware and logs what a connected controller sends. Nothing
//! is carried out: the motors stay off.

use butterbot_firmware::diagnostics::free_internal_ram;
use butterbot_firmware::link::Link;
use esp_idf_svc::bt::BtDriver;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys;
use std::error::Error;
use std::sync::Arc;

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;

    // Never `take()`: it erases the partition when it is full or has a newer format, and
    // the partition holds the bonds and settings of the stock firmware.
    let nvs = EspDefaultNvsPartition::take_with(false)?;
    let driver = Arc::new(BtDriver::new(peripherals.modem, Some(nvs))?);
    // The link has to stay alive for as long as events are read.
    let (_link, events) = Link::start(driver)?;

    let bonds: Vec<String> = Link::bonds().iter().map(ToString::to_string).collect();
    log::info!(
        "bonded with {bonds:?}; {} bytes of internal RAM free",
        free_internal_ram()
    );

    for event in events {
        log::info!("{event:?}");
    }

    Ok(())
}
