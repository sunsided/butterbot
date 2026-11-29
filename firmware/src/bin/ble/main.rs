//! Phase 0b spike: Bluedroid as GATT server and GATT client on one bonded link.
//!
//! Proves on hardware that the Bluetooth stack of the C++ firmware is usable from Rust:
//! the robot advertises, a central connects and bonds (secure connections, "just works"),
//! reads a characteristic from the robot, and the robot reads the central's device name
//! back over the same link. The phone services of the C++ firmware use that last path.
//!
//! Every step is logged. A full round ends with the lines `spike 0b: bonded, ...` and
//! `central ... read the greeting`.

mod spike;

use esp_idf_svc::bt::BtDriver;
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys;
use spike::Spike;
use std::error::Error;
use std::sync::Arc;

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    // Bluedroid keeps its bonds in the default NVS partition.
    // Never `take()`: it erases the partition when it is full or has a newer format, and
    // the partition holds the bonds and settings of the stock firmware.
    let nvs = EspDefaultNvsPartition::take_with(false)?;
    let driver = Arc::new(BtDriver::new(peripherals.modem, Some(nvs))?);

    // Dropping the spike would unsubscribe its event handlers.
    let _spike = Spike::start(driver)?;
    log_heap();

    loop {
        FreeRtos::delay_ms(10_000);
        Spike::log_bonds();
    }
}

/// Logs the free memory after the Bluetooth stack is up.
fn log_heap() {
    // SAFETY: plain queries of the heap allocator, valid at any time after boot.
    let (internal, psram) = unsafe {
        (
            sys::heap_caps_get_free_size(sys::MALLOC_CAP_INTERNAL),
            sys::heap_caps_get_free_size(sys::MALLOC_CAP_SPIRAM),
        )
    };
    log::info!("free heap with Bluetooth up: {internal} bytes internal, {psram} bytes PSRAM");
}
