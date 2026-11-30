//! Everything on the board of the controller, taken into use in the order the C++ firmware
//! does it: the battery first, because an empty one must not start the display.

use crate::battery;
use crate::config;
use crate::display::Panel;
use crate::lights::{Light, Lights, Pins};
use crate::power;
use crate::screen::Screen;
use butterbot_behaviour::battery::{Gauge, Level};
use butterbot_controller::joystick::Joystick;
use butterbot_protocol::Drive;
use esp_idf_svc::hal::adc::attenuation::{DB_2_5, DB_12};
use esp_idf_svc::hal::adc::oneshot::config::{AdcChannelConfig, Calibration};
use esp_idf_svc::hal::adc::oneshot::{AdcChannelDriver, AdcDriver};
use esp_idf_svc::hal::gpio::{Input, PinDriver, Pull};
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::sys::EspError;

/// A button of the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// Hands the robot over to the joystick.
    ManualOverride,
    /// Pokes the robot.
    Poke,
    /// Makes the robot stop or resume talking.
    ShutUp,
    /// Makes the robot listen, or come.
    Summon,
    /// The press of the joystick.
    Joystick,
}

impl Button {
    /// All buttons, in the order of [`Board::buttons`].
    pub const ALL: [Self; 5] = [
        Self::ManualOverride,
        Self::Poke,
        Self::ShutUp,
        Self::Summon,
        Self::Joystick,
    ];
}

/// A reading in mV, or of an ADC without unit.
type Reader<T> = Box<dyn FnMut() -> Result<T, EspError>>;

/// The battery of the controller.
pub struct Battery {
    /// Gives the voltage at the battery input in mV.
    input: Reader<u16>,
    /// Turns the voltage into a charge.
    gauge: Gauge,
}

impl Battery {
    /// Reads the battery and returns its charge in percent. Call this every 200 ms.
    ///
    /// # Errors
    ///
    /// Fails if the input cannot be read.
    pub fn read(&mut self) -> Result<f32, EspError> {
        let reading = (self.input)()?;

        Ok(self.gauge.read(f32::from(reading), false))
    }

    /// How full the battery is, as of the last reading.
    #[must_use]
    pub fn level(&self) -> Level {
        self.gauge.level()
    }
}

/// The joystick of the controller, without its button.
pub struct Stick {
    /// Gives the readings of the horizontal and the vertical axis.
    input: Reader<(u16, u16)>,
    /// Turns the readings into a position.
    joystick: Joystick,
}

impl Stick {
    /// Reads both axes and returns the position. Call this every 20 ms.
    ///
    /// # Errors
    ///
    /// Fails if an axis cannot be read.
    pub fn read(&mut self) -> Result<Drive, EspError> {
        let (horizontal, vertical) = (self.input)()?;

        Ok(self.joystick.read(horizontal, vertical))
    }

    /// The smoothed readings of the horizontal and the vertical axis; zero before the
    /// first reading.
    #[must_use]
    pub fn smoothed(&self) -> (f32, f32) {
        self.joystick.smoothed().unwrap_or_default()
    }
}

/// The board of the controller.
pub struct Board {
    /// The lights and the backlight. The power light and the backlight are on.
    pub lights: Lights,
    /// The user interface library on the display.
    pub screen: Screen,
    /// The battery.
    pub battery: Battery,
    /// The joystick.
    pub stick: Stick,
    /// The buttons, in the order of [`Button::ALL`]. A pressed button reads low.
    pub buttons: [PinDriver<'static, Input>; 5],
    /// The radio, for Bluetooth and Wi-Fi.
    pub modem: Modem<'static>,
}

impl Board {
    /// Takes the board into use. Switches the controller off if the battery is empty.
    ///
    /// # Errors
    ///
    /// Fails if a part of the board cannot be set up.
    pub fn start(peripherals: Peripherals) -> Result<Self, EspError> {
        let pins = peripherals.pins;
        // The ADC is used for as long as the controller is on.
        let adc: &'static AdcDriver<'static, _> =
            Box::leak(Box::new(AdcDriver::new(peripherals.adc1)?));
        let calibrated = AdcChannelConfig {
            attenuation: DB_2_5,
            calibration: Calibration::Curve,
            ..AdcChannelConfig::default()
        };
        let mut battery_input = AdcChannelDriver::new(adc, pins.gpio6, &calibrated)?;
        let mut input: Reader<u16> = Box::new(move || battery_input.read());
        let mut reference = PinDriver::output(pins.gpio19)?;
        let gauge = battery::start(&mut input, &mut reference)?;

        // The reference has to stay off.
        core::mem::forget(reference);

        let mut lights = Lights::new(Pins {
            timer: peripherals.ledc.timer0,
            channels: (
                peripherals.ledc.channel0,
                peripherals.ledc.channel1,
                peripherals.ledc.channel2,
                peripherals.ledc.channel3,
                peripherals.ledc.channel4,
            ),
            big_green: pins.gpio46,
            wifi: pins.gpio7,
            power: pins.gpio8,
            battery_low: pins.gpio9,
            backlight: pins.gpio45,
        })?;

        if gauge.level() == Level::Critical {
            log::error!("battery empty, switching off");
            power::shutdown(&mut lights);
        }

        lights.set(Light::Power, 1.0)?;

        let panel = Panel::open(
            peripherals.spi2,
            pins.gpio14,
            pins.gpio15,
            PinDriver::output(pins.gpio16)?,
            PinDriver::output(pins.gpio17)?,
        )?;
        let screen = Screen::start(panel);

        lights.set(Light::Backlight, 1.0)?;

        let raw = AdcChannelConfig {
            attenuation: DB_12,
            ..AdcChannelConfig::default()
        };
        let mut horizontal = AdcChannelDriver::new(adc, pins.gpio5, &raw)?;
        let mut vertical = AdcChannelDriver::new(adc, pins.gpio4, &raw)?;

        Ok(Self {
            lights,
            screen,
            battery: Battery { input, gauge },
            stick: Stick {
                input: Box::new(move || Ok((horizontal.read_raw()?, vertical.read_raw()?))),
                joystick: Joystick::new(config::JOYSTICK_HORIZONTAL, config::JOYSTICK_VERTICAL),
            },
            buttons: [
                PinDriver::input(pins.gpio10, Pull::Up)?,
                PinDriver::input(pins.gpio11, Pull::Up)?,
                PinDriver::input(pins.gpio18, Pull::Up)?,
                PinDriver::input(pins.gpio13, Pull::Up)?,
                PinDriver::input(pins.gpio21, Pull::Up)?,
            ],
            modem: peripherals.modem,
        })
    }
}
