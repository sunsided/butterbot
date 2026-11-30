//! Phase 1: board bring-up.
//!
//! Talks to everything on the main board that is not audio, radio or camera, and logs what
//! it finds: both I²C buses, the I/O expander, the clock, the accelerometer, the base board
//! with motors and charger, the battery voltage, the status LED and the power button.
//!
//! The power button drives the two interactive checks:
//!
//! - a short press runs the motor check, see [`motor_check`]. **The wheels turn.**
//! - holding it for two seconds switches the robot off.

mod battery;
mod motor_check;
mod power;

use battery::Battery;
use bm8563::Bm8563;
use butterbot_base_board::{BaseBoard, Event};
use core::cell::RefCell;
use embedded_hal::i2c::I2c;
use embedded_hal_bus::i2c::RefCellDevice;
use esp_idf_svc::hal::adc::attenuation::DB_2_5;
use esp_idf_svc::hal::adc::oneshot::config::{AdcChannelConfig, Calibration};
use esp_idf_svc::hal::adc::oneshot::{AdcChannelDriver, AdcDriver};
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::{PinDriver, Pull};
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::sys;
use motor_check::MotorCheck;
use power::{Button, Press};
use sc7a20::Sc7a20;
use std::error::Error;
use std::time::{Duration, Instant};
use tca9555_ng::Tca9555;

/// Speed of both I²C buses, as in the C++ firmware.
const I2C_KILOHERTZ: u32 = 400;

/// Expander pin of the status LED.
const EXPANDER_LED: u16 = 1 << 0;

/// Expander pin that puts the 2.5 V reference on the battery input.
const EXPANDER_CALIB_EN: u16 = 1 << 1;

/// Expander pin that enables the speaker amplifier. Stays low here: no sound in bring-up.
const EXPANDER_AMP_ENABLE: u16 = 1 << 4;

/// Period of the main loop.
const TICK: Duration = Duration::from_millis(10);

/// Half period of the status LED.
const BLINK: Duration = Duration::from_millis(500);

/// Interval of the status report on the log.
const REPORT: Duration = Duration::from_secs(5);

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;

    // PIN_BTN = 42, high while pressed.
    let button_pin = PinDriver::input(pins.gpio42, Pull::Floating)?;
    #[cfg(feature = "power-button-check")]
    power::confirm_power_on(|| button_pin.is_high());

    let config = I2cConfig::new().baudrate(I2C_KILOHERTZ.kHz().into());

    // Pins.hpp of the C++ firmware: I2C_MAIN on 47/48, I2C_UMAX (the module port) on 41/40.
    let bus = RefCell::new(I2cDriver::new(
        peripherals.i2c0,
        pins.gpio47,
        pins.gpio48,
        &config,
    )?);
    let mut modules = I2cDriver::new(peripherals.i2c1, pins.gpio41, pins.gpio40, &config)?;
    log_devices("main bus", &mut RefCellDevice::new(&bus));
    log_devices("module bus", &mut modules);

    let mut expander = Tca9555::new(RefCellDevice::new(&bus));
    let expander_ok = report("expander", start_expander(&mut expander)).is_some();

    let mut clock = Bm8563::new(RefCellDevice::new(&bus));
    let mut accelerometer = Sc7a20::new(RefCellDevice::new(&bus));
    let accelerometer_ok = report("accelerometer", accelerometer.init(&mut FreeRtos)).is_some();

    let mut base = BaseBoard::new(RefCellDevice::new(&bus));
    let base_ok = report("base board", start_base_board(&mut base)).is_some();

    // PIN_BATT = 6, attenuation and width as in Battery.h.
    let adc = AdcDriver::new(peripherals.adc1)?;
    let adc_config = AdcChannelConfig {
        attenuation: DB_2_5,
        calibration: Calibration::Curve,
        ..AdcChannelConfig::default()
    };
    let mut tap = AdcChannelDriver::new(&adc, pins.gpio6, &adc_config)?;
    let mut battery = Battery::new();

    if expander_ok {
        report(
            "battery calibration",
            calibrate(&mut battery, &mut expander, &mut || tap.read()),
        );
    }

    // MOTOR_BRD_INT = 20, high while events wait.
    let events_pin = PinDriver::input(pins.gpio20, Pull::Down)?;
    let mut button = Button::new();
    let mut motor_check = MotorCheck::new();

    let mut led_on = false;
    let mut next_blink = Instant::now();
    let mut next_report = Instant::now();

    log::info!("bring-up running: short press = motor check (wheels turn), 2 s hold = power off");

    loop {
        let now = Instant::now();

        match button.update(button_pin.is_high(), now) {
            Press::Short if base_ok => motor_check.start(),
            Press::Short => log::warn!("no base board, no motor check"),
            Press::Hold => {
                report("motor stop", base.set_motors(0, 0));
                power::off(|| button_pin.is_high());
            }
            Press::None => {}
        }

        if base_ok {
            report("motor check", motor_check.tick(&mut base, now));

            if events_pin.is_high() {
                report("base board events", log_events(&mut base));
            }
        }

        if expander_ok && now >= next_blink {
            next_blink = now + BLINK;
            led_on = !led_on;
            report("status LED", set_pin(&mut expander, EXPANDER_LED, led_on));
        }

        if now >= next_report {
            next_report = now + REPORT;

            report(
                "clock",
                clock
                    .read_datetime()
                    .map(|time| log::info!("clock: {time:?}")),
            );

            if accelerometer_ok {
                let sample = accelerometer.read_sample();
                report(
                    "accelerometer",
                    sample.map(|g| log::info!("acceleration: {g:?}")),
                );
            }

            if base_ok {
                let state = base.charging_state();
                report(
                    "charger",
                    state.map(|state| log::info!("charger: {state:?}")),
                );
                // The answer arrives as an event, which exercises the interrupt line.
                report("proximity request", base.request_proximity_state());
            }

            let reading = battery.read(&mut || tap.read());
            report(
                "battery",
                reading.map(|mv| log::info!("battery: {mv} mV, {} %", Battery::percent(mv))),
            );
        }

        std::thread::sleep(TICK);
    }
}

/// Logs the address of every device that answers on a bus.
fn log_devices(name: &str, bus: &mut impl I2c) {
    for address in 0x08..0x78 {
        // An empty write is just the address byte; a device shows itself by acknowledging it.
        if bus.write(address, &[]).is_ok() {
            log::info!("{name}: device at {address:#04x}");
        }
    }
}

/// Logs the state the expander is in, then takes over the pins bring-up drives.
///
/// A reset of the ESP32 does not reset the expander, so its registers hold whatever ran
/// before. The LED, the reference switch and the amplifier enable become outputs and start
/// low. Every other pin stays as it is.
fn start_expander<I: I2c>(expander: &mut Tca9555<I>) -> Result<(), I::Error> {
    log::info!(
        "expander before: inputs {:#06x}, outputs {:#06x}, inversion {:#06x}, configuration {:#06x}",
        expander.read_inputs()?,
        expander.read_outputs()?,
        expander.read_polarity_inversion()?,
        expander.read_configuration()?,
    );

    expander.make_outputs(EXPANDER_LED | EXPANDER_CALIB_EN | EXPANDER_AMP_ENABLE, 0)?;

    log::info!(
        "expander now: inputs {:#06x}, outputs {:#06x}, configuration {:#06x}",
        expander.read_inputs()?,
        expander.read_outputs()?,
        expander.read_configuration()?,
    );

    Ok(())
}

/// Checks that the base board answers, resets it so that the motors are stopped, and
/// switches its proximity scanning on.
fn start_base_board<I: I2c>(
    base: &mut BaseBoard<I>,
) -> Result<(), butterbot_base_board::Error<I::Error>> {
    let id = base.identify()?;

    if id != butterbot_base_board::ID {
        return Err(butterbot_base_board::Error::UnexpectedValue(id));
    }

    base.reset(&mut FreeRtos)?;
    log::info!(
        "base board: id {id:#04x}, charger {:?}",
        base.charging_state()?
    );
    // With scanning on, the base board reports by itself when a proximity sensor changes.
    base.set_proximity_scanning(true)?;

    Ok(())
}

/// Measures the 2.5 V reference to calibrate the battery reading.
fn calibrate<I: I2c>(
    battery: &mut Battery,
    expander: &mut Tca9555<I>,
    read_tap: &mut impl FnMut() -> Result<u16, sys::EspError>,
) -> Result<(), Box<dyn Error>>
where
    I::Error: Error + 'static,
{
    expander.set_high(EXPANDER_CALIB_EN)?;
    let result = battery.calibrate(read_tap);
    expander.set_low(EXPANDER_CALIB_EN)?;
    std::thread::sleep(battery::SETTLE);

    let reference_mv = result?;
    log::info!(
        "battery: reference reads {reference_mv} mV, expected {} mV",
        battery::REFERENCE_MV
    );

    Ok(())
}

/// Drives expander pins high or low.
fn set_pin<I: I2c>(expander: &mut Tca9555<I>, pins: u16, high: bool) -> Result<(), I::Error> {
    if high {
        expander.set_high(pins)
    } else {
        expander.set_low(pins)
    }
}

/// Fetches and logs all events that wait on the base board.
fn log_events<I: I2c>(
    base: &mut BaseBoard<I>,
) -> Result<(), butterbot_base_board::Error<I::Error>> {
    let mut events = [Event::Unknown([0; Event::WIRE_LEN]); butterbot_base_board::MAX_EVENTS];

    loop {
        let count = base.read_events(&mut events)?;

        if count == 0 {
            return Ok(());
        }

        for event in &events[..count] {
            log::info!("base board: {event:?}");
        }
    }
}

/// Logs a failed step and carries on; bring-up should show everything that works.
fn report<T, E: core::fmt::Debug>(step: &str, result: Result<T, E>) -> Option<T> {
    result
        .map_err(|error| log::error!("{step} failed: {error:?}"))
        .ok()
}
