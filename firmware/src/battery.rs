//! The battery at work: a thread reads its voltage ten times a second and asks the base
//! board once a second whether the charger is connected, and reports what changes.

use crate::base::Base;
use crate::light::SharedExpander;
use crate::threads::with_external_stacks;
use butterbot_base_board::ChargingState;
use butterbot_behaviour::battery::{Charge, Gauge, Level};
use esp_idf_svc::hal::adc::ADC1;
use esp_idf_svc::hal::adc::attenuation::DB_2_5;
use esp_idf_svc::hal::adc::oneshot::config::{AdcChannelConfig, Calibration};
use esp_idf_svc::hal::adc::oneshot::{AdcChannelDriver, AdcDriver};
use esp_idf_svc::hal::gpio::Gpio6;
use esp_idf_svc::sys::EspError;
use std::io;
use std::sync::PoisonError;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

/// Expander pin that puts the 2.5 V reference on the battery input.
pub const EXPANDER_CALIB_EN: u16 = 1 << 1;

/// Time between two readings of the battery.
const EVERY: Duration = Duration::from_millis(100);

/// Every how many readings the thread asks for the charger.
const CHARGER_EVERY: u32 = 10;

/// Time the input needs to settle after the reference was switched.
const SETTLE: Duration = Duration::from_millis(100);

/// How many readings of the reference are thrown away, and then how many are averaged.
const REFERENCE_READS: u16 = 10;

/// Pause between two readings of the reference.
const REFERENCE_EVERY: Duration = Duration::from_millis(10);

/// Stack of the thread, in bytes.
const STACK_BYTES: usize = 6 * 1024;

/// Something about the battery changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// How full the battery is. Also sent after every change of the charger.
    Level(Level),
    /// Whether the charger is connected.
    Charge(Charge),
}

/// What the thread needs of the hardware.
pub struct Hardware {
    /// The ADC of the battery input.
    pub adc: ADC1<'static>,
    /// The battery input.
    pub pin: Gpio6<'static>,
    /// The I/O expander, for the switch of the reference. The pin must be an output.
    pub expander: SharedExpander,
    /// The base, which knows about the charger.
    pub base: Base,
}

/// Starts the thread. It reports level and charger once at the start.
///
/// # Errors
///
/// Fails if the thread cannot be created.
pub fn watch(hardware: Hardware) -> io::Result<Receiver<Event>> {
    let (events, receiver) = channel();
    let builder = thread::Builder::new()
        .name("battery".into())
        .stack_size(STACK_BYTES);

    with_external_stacks(|| {
        builder.spawn(move || {
            if let Err(error) = run(hardware, &events) {
                log::error!("the battery is not watched: {error}");
            }
        })
    })?;

    Ok(receiver)
}

/// Watches the battery until nobody listens any more.
fn run(hardware: Hardware, events: &Sender<Event>) -> Result<(), EspError> {
    let adc = AdcDriver::new(hardware.adc)?;
    let config = AdcChannelConfig {
        attenuation: DB_2_5,
        calibration: Calibration::Curve,
        ..AdcChannelConfig::default()
    };
    let mut input = AdcChannelDriver::new(&adc, hardware.pin, &config)?;
    let mut gauge = Gauge::new();

    match reference(&hardware.expander, &mut || input.read()) {
        Ok(reading) => {
            log::info!("battery: the reference reads {reading} mV at the input");
            gauge.calibrate(reading);
        }
        Err(error) => log::warn!("battery: not calibrated: {error}"),
    }

    let mut charge = charge_of(&hardware.base, Charge::Unplugged);
    let percent = gauge.read(f32::from(input.read()?), true);

    log::info!("battery: {percent:.0} %, {:?}, {charge:?}", gauge.level());

    let mut listening = events.send(Event::Charge(charge)).is_ok()
        && events.send(Event::Level(gauge.level())).is_ok();
    let mut ticks = 0;

    while listening {
        thread::sleep(EVERY);
        ticks += 1;

        let now = if ticks % CHARGER_EVERY == 0 {
            charge_of(&hardware.base, charge)
        } else {
            charge
        };
        let fresh = now != charge;

        if fresh {
            charge = now;
            listening &= events.send(Event::Charge(charge)).is_ok();
        }

        // On the charger the voltage says little, so the level stands still there.
        if !fresh && charge != Charge::Unplugged {
            continue;
        }

        let Ok(reading) = input.read() else {
            continue;
        };

        let before = gauge.level();
        let percent = gauge.read(f32::from(reading), fresh);

        if fresh || gauge.level() != before {
            log::info!("battery: {percent:.0} %, {:?}, {charge:?}", gauge.level());
            listening &= events.send(Event::Level(gauge.level())).is_ok();
        }
    }

    Ok(())
}

/// Whether the charger is connected. If the base board does not answer, the state stays
/// as it was `before`, so one lost answer does not look like the charger being pulled.
fn charge_of(base: &Base, before: Charge) -> Charge {
    match base.charging_state() {
        Some(ChargingState::Charging) => Charge::Charging,
        Some(ChargingState::Full) => Charge::Full,
        Some(ChargingState::Unplugged) => Charge::Unplugged,
        None => before,
    }
}

/// Puts the 2.5 V reference on the battery input and returns its mean reading in mV.
fn reference(
    expander: &SharedExpander,
    read: &mut impl FnMut() -> Result<u16, EspError>,
) -> Result<f32, String> {
    let switch = |on: bool| {
        let mut expander = expander.lock().unwrap_or_else(PoisonError::into_inner);
        let switched = if on {
            expander.set_high(EXPANDER_CALIB_EN)
        } else {
            expander.set_low(EXPANDER_CALIB_EN)
        };

        switched.map_err(|error| format!("reference switch: {error:?}"))
    };

    switch(true)?;
    thread::sleep(SETTLE);

    let mut sum = 0.0;

    for number in 0..2 * REFERENCE_READS {
        let reading = read();

        thread::sleep(REFERENCE_EVERY);

        // The first half is thrown away, as in the C++ firmware.
        if number >= REFERENCE_READS {
            match reading {
                Ok(reading) => sum += f32::from(reading),
                Err(error) => {
                    switch(false)?;
                    return Err(error.to_string());
                }
            }
        }
    }

    switch(false)?;
    thread::sleep(SETTLE);

    Ok(sum / f32::from(REFERENCE_READS))
}
