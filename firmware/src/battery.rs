//! The battery at work: a thread reads its voltage ten times a second and asks the base
//! board once a second whether the charger is connected, and reports what changes.
//!
//! The thread owns the ADC, so it also reads the sensor of the gas module when asked.

use crate::base::Base;
use crate::light::SharedExpander;
use crate::threads::with_external_stacks;
use butterbot_base_board::ChargingState;
use butterbot_behaviour::battery::{Charge, Gauge, Level};
use esp_idf_svc::hal::adc::attenuation::{DB_2_5, DB_12};
use esp_idf_svc::hal::adc::oneshot::config::{AdcChannelConfig, Calibration};
use esp_idf_svc::hal::adc::oneshot::{AdcChannelDriver, AdcDriver};
use esp_idf_svc::hal::adc::{ADC1, ADCU1};
use esp_idf_svc::hal::gpio::{Gpio2, Gpio6};
use esp_idf_svc::sys;
use esp_idf_svc::sys::EspError;
use std::io;
use std::sync::PoisonError;
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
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

/// GPIO of the analog input of the module connector (`CTRL_6`). The module detection
/// reads the same pin as a digital input.
const GAS_PIN: i32 = 2;

/// How long a reading of the gas module may take.
const GAS_TIMEOUT: Duration = Duration::from_secs(1);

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

/// Reads the sensor of the gas module through the thread that owns the ADC.
#[derive(Clone)]
pub struct GasSensor(Sender<SyncSender<Option<u16>>>);

impl GasSensor {
    /// The voltage of the sensor in mV. `None` if it cannot be read.
    #[must_use]
    pub fn read(&self) -> Option<u16> {
        let (reply, reading) = sync_channel(1);

        self.0.send(reply).ok()?;
        reading.recv_timeout(GAS_TIMEOUT).ok().flatten()
    }
}

/// Starts the thread. It reports level and charger once at the start.
///
/// # Errors
///
/// Fails if the thread cannot be created.
pub fn watch(hardware: Hardware) -> io::Result<(Receiver<Event>, GasSensor)> {
    let (events, receiver) = channel();
    let (gas, gas_requests) = channel();
    let builder = thread::Builder::new()
        .name("battery".into())
        .stack_size(STACK_BYTES);

    with_external_stacks(|| {
        builder.spawn(move || {
            if let Err(error) = run(hardware, &events, &gas_requests) {
                log::error!("the battery is not watched: {error}");
            }
        })
    })?;

    Ok((receiver, GasSensor(gas)))
}

/// Watches the battery until nobody listens any more.
fn run(
    hardware: Hardware,
    events: &Sender<Event>,
    gas_requests: &Receiver<SyncSender<Option<u16>>>,
) -> Result<(), EspError> {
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

        for reply in gas_requests.try_iter() {
            let reading = read_gas(&adc)
                .inspect_err(|error| log::warn!("gas module not read: {error}"))
                .ok();
            let _ = reply.send(reading);
        }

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

/// Reads the sensor of the gas module in mV, and hands the pin back to the module
/// detection afterwards.
fn read_gas(adc: &AdcDriver<'_, ADCU1>) -> Result<u16, EspError> {
    let config = AdcChannelConfig {
        attenuation: DB_12,
        calibration: Calibration::Curve,
        ..AdcChannelConfig::default()
    };
    // SAFETY: the module detection owns the pin and only reads its level, which says
    // nothing while the gas module drives the pin with a voltage. The second handle
    // lives for this reading only.
    let pin = unsafe { Gpio2::steal() };
    let reading = AdcChannelDriver::new(adc, pin, &config).and_then(|mut input| input.read());
    let digital = sys::gpio_config_t {
        pin_bit_mask: 1 << GAS_PIN,
        mode: sys::gpio_mode_t_GPIO_MODE_INPUT,
        pull_up_en: sys::gpio_pullup_t_GPIO_PULLUP_ENABLE,
        ..Default::default()
    };

    // SAFETY: the configuration is valid and lives for the call. It is what the module
    // detection set the pin up with.
    sys::esp!(unsafe { sys::gpio_config(&raw const digital) })?;

    reading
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
