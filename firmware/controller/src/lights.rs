//! The lights of the controller and the backlight of its display, all dimmable.

use esp_idf_svc::hal::gpio::{Gpio7, Gpio8, Gpio9, Gpio45, Gpio46};
use esp_idf_svc::hal::ledc::config::TimerConfig;
use esp_idf_svc::hal::ledc::{
    CHANNEL0, CHANNEL1, CHANNEL2, CHANNEL3, CHANNEL4, LedcDriver, LedcTimerDriver, TIMER0,
};
use esp_idf_svc::hal::units::Hertz;
use esp_idf_svc::sys::EspError;

/// How often a light switches per second; fast enough to look steady.
const FREQUENCY: Hertz = Hertz(5_000);

/// One of the lights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light {
    /// The big green light.
    BigGreen,
    /// Lit while the robot is connected.
    Wifi,
    /// Lit while the controller is on.
    Power,
    /// Flashes when the battery is low.
    BatteryLow,
    /// The backlight of the display.
    Backlight,
}

impl Light {
    /// All lights, in the order of [`Lights::outputs`].
    pub const ALL: [Self; 5] = [
        Self::BigGreen,
        Self::Wifi,
        Self::Power,
        Self::BatteryLow,
        Self::Backlight,
    ];

    /// Whether the light is on while its pin is low.
    fn is_inverted(self) -> bool {
        self == Self::Backlight
    }
}

/// The pins and timer the lights need.
pub struct Pins {
    /// Timer that sets the frequency of all lights.
    pub timer: TIMER0<'static>,
    /// One channel for each light, in the order of [`Light::ALL`].
    pub channels: (
        CHANNEL0<'static>,
        CHANNEL1<'static>,
        CHANNEL2<'static>,
        CHANNEL3<'static>,
        CHANNEL4<'static>,
    ),
    /// `LED_BIG`.
    pub big_green: Gpio46<'static>,
    /// `LED_WIFI`.
    pub wifi: Gpio7<'static>,
    /// `LED_POWER`.
    pub power: Gpio8<'static>,
    /// `LED_BATTLOW`.
    pub battery_low: Gpio9<'static>,
    /// `TFT_BL`.
    pub backlight: Gpio45<'static>,
}

/// All lights of the controller.
pub struct Lights {
    /// The outputs, in the order of [`Light::ALL`].
    outputs: [LedcDriver<'static>; 5],
}

impl Lights {
    /// GPIO numbers of the lights, in the order of [`Light::ALL`]; for switching off for
    /// good, see [`crate::power::shutdown`].
    pub const GPIOS: [i32; 5] = [46, 7, 8, 9, 45];

    /// Takes the pins. All lights are off after.
    ///
    /// # Errors
    ///
    /// Fails if the timer or a channel cannot be set up.
    pub fn new(pins: Pins) -> Result<Self, EspError> {
        let timer = LedcTimerDriver::new(pins.timer, &TimerConfig::new().frequency(FREQUENCY))?;
        let mut lights = Self {
            outputs: [
                LedcDriver::new(pins.channels.0, &timer, pins.big_green)?,
                LedcDriver::new(pins.channels.1, &timer, pins.wifi)?,
                LedcDriver::new(pins.channels.2, &timer, pins.power)?,
                LedcDriver::new(pins.channels.3, &timer, pins.battery_low)?,
                LedcDriver::new(pins.channels.4, &timer, pins.backlight)?,
            ],
        };

        // The timer has to run for as long as the lights are used.
        core::mem::forget(timer);

        for light in Light::ALL {
            lights.set(light, 0.0)?;
        }

        Ok(lights)
    }

    /// Sets the brightness of a light, 0 (off) to 1.
    ///
    /// # Errors
    ///
    /// Fails if the output cannot be changed.
    pub fn set(&mut self, light: Light, brightness: f32) -> Result<(), EspError> {
        let output = &mut self.outputs[light as usize];
        let max = output.get_max_duty();
        let share = if light.is_inverted() {
            1.0 - brightness
        } else {
            brightness
        };

        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "a share of 0 to 1 of a duty of a few bits"
        )]
        let duty = (share.clamp(0.0, 1.0) * max as f32).round() as u32;

        output.set_duty(duty)
    }
}
