//! Phase 6: the robot as a whole, as far as it is ported.
//!
//! Starts every part of the robot in one program and hands them to the behaviour in
//! [`butterbot_firmware::robot`]. The robot moves only in remote control, and does not
//! speak by itself or change what is stored.

use bm8563::{Bm8563, DateTime};
use butterbot_behaviour::lights::Lights;
use butterbot_firmware::alarm::Alarm;
use butterbot_firmware::audio::Audio;
use butterbot_firmware::base::{self, Base, BusDevice, SharedBus};
use butterbot_firmware::battery::{self, EXPANDER_CALIB_EN};
use butterbot_firmware::camera::Camera;
use butterbot_firmware::config::{self, GAIN};
use butterbot_firmware::diagnostics::{free_external_ram, free_internal_ram, unused_stack};
use butterbot_firmware::light::{EXPANDER_LED, Light, SharedExpander};
use butterbot_firmware::link::Link;
use butterbot_firmware::module_lights::ModuleLights;
use butterbot_firmware::modules::{self, Connector};
use butterbot_firmware::motion::{self, BottomSensor, Ground, Sensors};
use butterbot_firmware::remotes::Remotes;
use butterbot_firmware::robot::{Parts, Robot};
use butterbot_firmware::settings::Store;
use butterbot_firmware::speaker::{EXPANDER_AMP_ENABLE, Speaker};
use butterbot_firmware::threads::with_external_stacks;
use butterbot_firmware::voice::microphones::Microphones;
use butterbot_protocol::BottomSensorMode;
use embedded_hal_bus::i2c::MutexDevice;
use esp_idf_svc::bt::BtDriver;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::fs::spiffs::Spiffs;
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::{PinDriver, Pull};
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::io::vfs::MountedSpiffs;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys;
use sc7a20::Sc7a20;
use std::error::Error;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;
use tca9555_ng::Tca9555;

/// Speed of the main I²C bus.
const I2C_KILOHERTZ: u32 = 400;

/// How long a chip may hold the clock line of an I²C bus before a transfer fails.
const I2C_CLOCK_HELD: Duration = Duration::from_millis(100);

/// Stack of the thread that reports the memory, in bytes.
const REPORT_STACK_BYTES: usize = 6 * 1024;

/// Time between two reports of the memory.
const REPORT_EVERY: Duration = Duration::from_secs(10);

/// Logs the free memory after a part has started.
fn report(part: &str) {
    // SAFETY: the calls have no preconditions.
    let (largest, lowest) = unsafe {
        (
            sys::heap_caps_get_largest_free_block(sys::MALLOC_CAP_INTERNAL),
            sys::heap_caps_get_minimum_free_size(sys::MALLOC_CAP_INTERNAL),
        )
    };

    log::info!(
        "after {part}: {} bytes internal (largest block {largest}, lowest so far {lowest}), {} bytes external RAM free; {} bytes of this stack unused",
        free_internal_ram(),
        free_external_ram(),
        unused_stack()
    );
}

/// A time to set the clock to, from the build: `BUTTERBOT_SET_CLOCK="2026 11 29 13 5 0 0"`
/// (year, month, day, hour, minute, second, day of the week with Sunday as 0; an eighth
/// number 1 sets a clock that is set already). A stand-in until the robot gets the time
/// from the phone.
const SET_CLOCK: Option<&str> = option_env!("BUTTERBOT_SET_CLOCK");

/// Sets the clock to the time the build carries, if it carries one and the clock shows a
/// year before 2024, which means it was never set. A set clock is left alone, so that a
/// restart does not turn it back, unless the build says otherwise; such a build is for one
/// start only.
fn set_clock_once(clock: &mut Bm8563<MutexDevice<'static, I2cDriver<'static>>>) {
    let Some(wanted) = SET_CLOCK else {
        if let Ok(now) = clock.read_datetime() {
            log::info!("clock: {now:?}");
        }

        return;
    };

    let numbers: Vec<u16> = wanted
        .split(' ')
        .filter_map(|number| number.parse().ok())
        .collect();
    let &[
        year,
        month,
        day,
        hours,
        minutes,
        seconds,
        weekday,
        ref rest @ ..,
    ] = numbers.as_slice()
    else {
        log::error!("clock not set: \"{wanted}\" is not seven numbers");
        return;
    };
    let even_if_set = rest == [1];

    match clock.read_datetime() {
        Ok(now) if now.year >= 2024 && !even_if_set => {
            log::info!("clock already set: {now:?}");
            return;
        }
        Ok(_) => {}
        Err(error) => {
            log::error!("clock not set: cannot read it: {error:?}");
            return;
        }
    }

    let narrow = |number: u16| u8::try_from(number).unwrap_or(u8::MAX);
    let time = DateTime {
        year,
        month: narrow(month),
        day: narrow(day),
        weekday: narrow(weekday),
        hours: narrow(hours),
        minutes: narrow(minutes),
        seconds: narrow(seconds),
    };

    match clock.write_datetime(&time) {
        Ok(()) => log::info!("clock set to {time:?}"),
        Err(error) => log::error!("clock not set: {error:?}"),
    }
}

/// Starts a thread that reports the free memory every [`REPORT_EVERY`]. A thread of its
/// own, because the behaviour blocks while the robot speaks.
fn report_regularly() -> std::io::Result<()> {
    let reporter = thread::Builder::new()
        .name("report".into())
        .stack_size(REPORT_STACK_BYTES);

    with_external_stacks(|| {
        reporter.spawn(|| {
            loop {
                thread::sleep(REPORT_EVERY);
                report("a while");
            }
        })
    })?;

    Ok(())
}

/// Sets the accelerometer up.
fn accelerometer(bus: SharedBus) -> Result<Sc7a20<BusDevice>, String> {
    let mut accelerometer = Sc7a20::new(MutexDevice::new(bus));

    accelerometer
        .init(&mut FreeRtos)
        .map_err(|error| format!("accelerometer: {error:?}"))?;

    Ok(accelerometer)
}

/// Switches the amplifier of the speaker on or off.
fn switch_amplifier(expander: &SharedExpander, on: bool) {
    let mut expander = expander.lock().unwrap_or_else(PoisonError::into_inner);
    let result = if on {
        expander.set_high(EXPANDER_AMP_ENABLE)
    } else {
        expander.set_low(EXPANDER_AMP_ENABLE)
    };

    if let Err(error) = result {
        log::error!("cannot switch the amplifier: {error:?}");
    }
}

/// Makes sure the main I²C bus is usable, and returns how both buses are driven.
///
/// A blocked bus switches the robot off: nothing works without it, and only a chip that
/// loses its power lets go of it. Switching off does that on battery, and saves the
/// battery.
fn bus_config() -> I2cConfig {
    if !base::free_bus() {
        log::error!("the I2C bus stays blocked; switching off");
        butterbot_firmware::power::off(|| false);
    }

    // The base board holds the clock line while it is busy. The driver must wait for it:
    // a transfer given up half way can leave the base board holding the line for good.
    I2cConfig::new()
        .baudrate(I2C_KILOHERTZ.kHz().into())
        .timeout(I2C_CLOCK_HELD.into())
}

/// Opens the stored settings. A use of the sensor under the robot that the owner set for
/// this build counts more than what the controller stored, and is stored in its place.
fn open_settings(nvs: EspDefaultNvsPartition) -> Result<Store, sys::EspError> {
    let mut settings = Store::open(nvs)?;

    if let Some(mode) = config::BOTTOM_SENSOR
        && settings.get().bottom_sensor != mode
    {
        log::info!("sensor under the robot: {mode:?}, by the build settings");
        settings.update(|settings| settings.bottom_sensor = mode);
    }

    Ok(settings)
}

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;
    let ledc = peripherals.ledc;
    // Wi-Fi is not started here: its driver takes 43 KB of internal RAM, which the robot
    // needs while it speaks and listens. Remote control starts it when it begins.
    let (_wifi_modem, bluetooth_modem) = peripherals.modem.split();
    report("start");

    let config = bus_config();
    let bus = base::share(I2cDriver::new(
        peripherals.i2c0,
        pins.gpio47,
        pins.gpio48,
        &config,
    )?);
    let mut clock = Bm8563::new(MutexDevice::new(bus));
    set_clock_once(&mut clock);
    let mut expander = Tca9555::new(MutexDevice::new(bus));
    expander.make_outputs(EXPANDER_AMP_ENABLE | EXPANDER_LED | EXPANDER_CALIB_EN, 0)?;
    let expander: SharedExpander = Arc::new(Mutex::new(expander));
    let amplifier = Arc::clone(&expander);

    // The reset stops the motors, whatever ran before. Nothing here starts them.
    let (base, base_events) = Base::start(bus)?;
    report("the base board");

    // SAFETY: nothing else in this firmware touches the storage partition.
    let spiffs = unsafe { Spiffs::new("storage") }?;
    let _mounted = MountedSpiffs::mount(spiffs, "/spiffs", 16)?;

    let speaker = Speaker::new(peripherals.i2s1, pins.gpio45, pins.gpio5, pins.gpio3)?;
    let audio = Audio::start(speaker, move |on| switch_amplifier(&amplifier, on))?;
    audio.set_gain(GAIN);
    let light = Light::start(Arc::clone(&expander), audio.clone())?;
    let module_bus = Arc::new(Mutex::new(I2cDriver::new(
        peripherals.i2c1,
        pins.gpio41,
        pins.gpio40,
        &config,
    )?));
    let modules = modules::watch(Connector {
        expander: Arc::clone(&expander),
        control_6: PinDriver::input(pins.gpio2, Pull::Up)?,
        bus: Arc::clone(&module_bus),
    })?;
    report("audio");

    let microphones = Microphones::new(peripherals.i2s0, pins.gpio46, pins.gpio1)?;

    let camera = Camera::start(PinDriver::output(pins.gpio18)?)
        .inspect_err(|error| log::error!("no camera: {error}"))
        .ok()
        .map(|camera| Arc::new(Mutex::new(camera)));
    report("the camera");

    // Never `take()`: it erases the partition when it is full or has a newer format, and
    // the partition holds the bonds and settings of the stock firmware.
    let nvs = EspDefaultNvsPartition::take_with(false)?;
    let settings = open_settings(nvs.clone())?;
    let remotes = Remotes::open(nvs.clone())?;
    let stored = settings.get();
    let bottom_sensor = BottomSensor::new(stored.bottom_sensor);
    base.keep_baseline(stored.bottom_sensor == BottomSensorMode::On);
    let lights = Lights::with_periods(stored.strobe_period_s, stored.breathe_period_s);
    let driver = Arc::new(BtDriver::new(bluetooth_modem, Some(nvs))?);
    let (link, events) = Link::start(driver)?;
    report("Bluetooth");

    report_regularly()?;

    let ground = Ground::default();
    let motions = motion::watch(Sensors {
        base: base.clone(),
        base_events,
        accelerometer: accelerometer(bus)?,
        ground: ground.clone(),
        bottom_sensor: bottom_sensor.clone(),
    })?;
    let (battery, gas) = battery::watch(battery::Hardware {
        adc: peripherals.adc1,
        pin: pins.gpio6,
        expander,
        base: base.clone(),
    })?;
    let (alarm, intrusions) = Alarm::start(pins.gpio38)?;
    let parts = Parts {
        link,
        events,
        audio,
        light,
        clock,
        modules,
        alarm,
        intrusions,
        ground,
        // A second handle on the same chip; the driver keeps no state.
        accelerometer: Sc7a20::new(MutexDevice::new(bus)),
        remotes,
        gas,
        battery,
        motions,
        bottom_sensor,
        settings,
        module_bus,
        module_lights: ModuleLights::start(lights, pins.gpio39, ledc.timer1, ledc.channel1)?,
        gain: GAIN,
        microphones,
        base,
        camera,
        button: PinDriver::input(pins.gpio42, Pull::Floating)?,
        system_events: EspSystemEventLoop::take()?,
    };

    Robot::new(parts)?.run();

    Ok(())
}
