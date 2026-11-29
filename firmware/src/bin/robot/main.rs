//! Phase 6, first step: everything at once.
//!
//! Starts every part of the robot that the behaviour needs, in one program, and does nothing
//! with them: the robot does not move, speak by itself, or change what is stored. The point
//! is to see whether memory and stacks hold when all parts run together.

use butterbot_firmware::audio::{Audio, Sound};
use butterbot_firmware::base::{self, Base};
use butterbot_firmware::camera::Camera;
use butterbot_firmware::diagnostics::{free_external_ram, free_internal_ram, unused_stack};
use butterbot_firmware::link::{Event, Link};
use butterbot_firmware::speaker::{EXPANDER_AMP_ENABLE, Speaker};
use butterbot_firmware::station::Station;
use butterbot_firmware::voice::Listener;
use butterbot_firmware::voice::microphones::Microphones;
use butterbot_voice::activations::ACTIVATIONS;
use embedded_hal_bus::i2c::MutexDevice;
use esp_idf_svc::bt::BtDriver;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::fs::spiffs::Spiffs;
use esp_idf_svc::hal::gpio::PinDriver;
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::io::vfs::MountedSpiffs;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys;
use std::error::Error;
use std::sync::Arc;
use std::sync::mpsc::RecvTimeoutError;
use std::thread;
use std::time::Duration;
use tca9555_ng::Tca9555;

/// Speed of the main I²C bus.
const I2C_KILOHERTZ: u32 = 400;

/// Gain of the speaker: quiet, for the desk.
const GAIN: f32 = 0.05;

/// Stack of the thread that holds the speech models, in bytes.
const LISTEN_STACK_BYTES: usize = 8 * 1024;

/// Time between two reports of the memory.
const REPORT_EVERY: Duration = Duration::from_secs(10);

/// Logs the free memory after a part has started.
fn report(part: &str) {
    log::info!(
        "after {part}: {} bytes internal, {} bytes external RAM free; {} bytes of this stack unused",
        free_internal_ram(),
        free_external_ram(),
        unused_stack()
    );
}

/// Loads the speech models and the commands, reports, and then keeps them loaded without
/// listening.
fn hold_speech_models(microphones: Microphones<'_>) {
    let listener = Listener::new(microphones).and_then(|mut listener| {
        listener
            .set_commands(
                ACTIVATIONS
                    .iter()
                    .map(|activation| (activation.text, activation.phrase())),
            )
            .map(|rejected| (listener, rejected))
    });

    match listener {
        Ok((_listener, rejected)) => {
            log::info!(
                "{} voice commands registered, {rejected} rejected",
                ACTIVATIONS.len()
            );
            report("the speech models");

            loop {
                thread::sleep(Duration::from_mins(1));
            }
        }
        Err(error) => log::error!("no speech models: {error}"),
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;
    let (wifi_modem, bluetooth_modem) = peripherals.modem.split();
    report("start");

    let config = I2cConfig::new().baudrate(I2C_KILOHERTZ.kHz().into());
    let bus = base::share(I2cDriver::new(
        peripherals.i2c0,
        pins.gpio47,
        pins.gpio48,
        &config,
    )?);
    let mut expander = Tca9555::new(MutexDevice::new(bus));
    expander.make_outputs(EXPANDER_AMP_ENABLE, 0)?;

    // The reset stops the motors, whatever ran before. Nothing here starts them.
    let (_base, base_events) = Base::start(bus)?;
    report("the base board");

    // SAFETY: nothing else in this firmware touches the storage partition.
    let spiffs = unsafe { Spiffs::new("storage") }?;
    let _mounted = MountedSpiffs::mount(spiffs, "/spiffs", 16)?;

    let speaker = Speaker::new(peripherals.i2s1, pins.gpio45, pins.gpio5, pins.gpio3)?;
    let audio = Audio::start(speaker, move |on| {
        let result = if on {
            expander.set_high(EXPANDER_AMP_ENABLE)
        } else {
            expander.set_low(EXPANDER_AMP_ENABLE)
        };

        if let Err(error) = result {
            log::error!("cannot switch the amplifier: {error:?}");
        }
    })?;
    audio.set_gain(GAIN);
    report("audio");

    let microphones = Microphones::new(peripherals.i2s0, pins.gpio46, pins.gpio1)?;
    thread::Builder::new()
        .name("listen".into())
        .stack_size(LISTEN_STACK_BYTES)
        .spawn(move || hold_speech_models(microphones))?;

    let _camera = Camera::start(PinDriver::output(pins.gpio18)?)
        .inspect_err(|error| log::error!("no camera: {error}"))
        .ok();
    report("the camera");

    // Never `take()`: it erases the partition when it is full or has a newer format, and
    // the partition holds the bonds and settings of the stock firmware.
    let nvs = EspDefaultNvsPartition::take_with(false)?;
    let driver = Arc::new(BtDriver::new(bluetooth_modem, Some(nvs))?);
    let (_link, events) = Link::start(driver)?;
    report("Bluetooth");

    let _station = Station::new(wifi_modem, EspSystemEventLoop::take()?)?;
    report("Wi-Fi");

    audio.play([Sound::Speech("Ready.".into())]);

    loop {
        match events.recv_timeout(REPORT_EVERY) {
            // Never the bytes of the phone: they can carry the text of notifications.
            Ok(Event::PhoneData(bytes)) => log::info!("link: {} bytes from the phone", bytes.len()),
            Ok(event) => log::info!("link: {event:?}"),
            Err(RecvTimeoutError::Timeout) => report("a while"),
            Err(RecvTimeoutError::Disconnected) => break,
        }

        for event in base_events.try_iter() {
            log::info!("base board: {event:?}");
        }
    }

    Ok(())
}
