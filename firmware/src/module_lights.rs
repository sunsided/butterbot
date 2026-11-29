//! The lights of the LED module: a thread drives the first control pin of the module
//! connector (GPIO 39) with PWM while the LED module is plugged in.
//!
//! The pin is low for light: the PWM output is inverted, as in the C++ firmware, so that
//! the lights do not flash when the output starts. While another module is plugged in the
//! pin is an input, because the alarm and the infrared module drive it themselves.

use crate::threads::with_external_stacks;
use butterbot_behaviour::lights::Lights;
use butterbot_phrases::Phrase;
use esp_idf_svc::hal::gpio::Gpio39;
use esp_idf_svc::hal::ledc::{CHANNEL1, TIMER1};
use esp_idf_svc::sys;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// The pin of the lights.
const PIN: i32 = 39;

/// The PWM timer and channel of the lights. The camera clock has timer 0 and channel 0.
const TIMER: sys::ledc_timer_t = sys::ledc_timer_t_LEDC_TIMER_1;

/// See [`TIMER`].
const CHANNEL: sys::ledc_channel_t = sys::ledc_channel_t_LEDC_CHANNEL_1;

/// The speed mode of the PWM; the ESP32-S3 has only this one.
const MODE: sys::ledc_mode_t = sys::ledc_mode_t_LEDC_LOW_SPEED_MODE;

/// The PWM frequency, in Hz.
const FREQUENCY_HZ: u32 = 5_000;

/// The duty that is full brightness: the PWM counts 10 bits.
const FULL_DUTY: f32 = 1024.0;

/// How often the thread sets the brightness.
const EVERY: Duration = Duration::from_millis(10);

/// Stack of the thread, in bytes.
const STACK_BYTES: usize = 3 * 1024;

/// What the robot and the thread share.
struct Shared {
    /// What the lights show.
    lights: Lights,
    /// When the lights were last changed; patterns start there.
    changed: Instant,
    /// Whether the LED module is plugged in.
    plugged: bool,
}

/// The lights of the LED module.
pub struct ModuleLights {
    /// What the robot and the thread share.
    shared: Arc<Mutex<Shared>>,
}

impl ModuleLights {
    /// Starts the thread of the lights, which begin as `lights`. The pin stays an input until the LED module is
    /// plugged in. The arguments make sure nothing else uses the pin, the timer and the
    /// channel.
    ///
    /// # Errors
    ///
    /// Fails if the thread cannot be created.
    pub fn start(
        lights: Lights,
        _pin: Gpio39,
        _timer: TIMER1,
        _channel: CHANNEL1,
    ) -> io::Result<Self> {
        let shared = Arc::new(Mutex::new(Shared {
            lights,
            changed: Instant::now(),
            plugged: false,
        }));
        let builder = thread::Builder::new()
            .name("lights".into())
            .stack_size(STACK_BYTES);
        let for_thread = Arc::clone(&shared);

        with_external_stacks(|| builder.spawn(move || run(&for_thread)))?;

        Ok(Self { shared })
    }

    /// Tells the lights whether the LED module is plugged in. A module that is plugged in
    /// starts dark.
    pub fn set_plugged(&self, plugged: bool) {
        let mut shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);

        shared.plugged = plugged;
        shared.lights.turn_off();
    }

    /// The times from flash to flash of the strobe and from breath to breath, in seconds.
    #[must_use]
    pub fn periods(&self) -> (f32, f32) {
        let shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);

        shared.lights.periods()
    }

    /// Changes the lights, for example with [`Lights::turn_on`], and returns what the
    /// robot says about it.
    pub fn change(&self, change: impl FnOnce(&mut Lights) -> Phrase) -> Phrase {
        let mut shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);

        shared.changed = Instant::now();

        change(&mut shared.lights)
    }
}

/// Sets the brightness of the lights for as long as the robot runs.
fn run(shared: &Mutex<Shared>) {
    let mut driving = false;
    let mut duty = None;

    loop {
        thread::sleep(EVERY);

        let (plugged, brightness) = {
            let shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
            let elapsed_ms = shared.changed.elapsed().as_secs_f32() * 1_000.0;

            (shared.plugged, shared.lights.brightness(elapsed_ms))
        };

        if plugged != driving {
            let result = if plugged {
                start_output()
            } else {
                stop_output()
            };

            // No second try after an error; the next change of the module is one.
            if let Err(error) = result {
                log::error!("lights of the LED module: {error}");
            }

            driving = plugged;
            duty = None;
        }

        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "brightness is 0 to 1, so the duty is 0 to 1024"
        )]
        let wanted = (brightness * FULL_DUTY) as u32;

        if driving && duty != Some(wanted) && set_duty(wanted).is_ok() {
            duty = Some(wanted);
        }
    }
}

/// Makes the pin a PWM output with the lights off.
fn start_output() -> Result<(), sys::EspError> {
    let timer = sys::ledc_timer_config_t {
        speed_mode: MODE,
        duty_resolution: sys::ledc_timer_bit_t_LEDC_TIMER_10_BIT,
        timer_num: TIMER,
        freq_hz: FREQUENCY_HZ,
        clk_cfg: sys::soc_periph_ledc_clk_src_legacy_t_LEDC_AUTO_CLK,
        ..Default::default()
    };
    let mut channel = sys::ledc_channel_config_t {
        gpio_num: PIN,
        speed_mode: MODE,
        channel: CHANNEL,
        intr_type: sys::ledc_intr_type_t_LEDC_INTR_DISABLE,
        timer_sel: TIMER,
        duty: 0,
        hpoint: 0,
        ..Default::default()
    };

    channel.flags.set_output_invert(1);

    // SAFETY: both configurations are valid and live for the calls; this thread is the
    // only user of the timer and the channel.
    sys::esp!(unsafe { sys::ledc_timer_config(&raw const timer) })?;

    // SAFETY: as above.
    sys::esp!(unsafe { sys::ledc_channel_config(&raw const channel) })
}

/// Stops the PWM and makes the pin an input without pull resistors.
fn stop_output() -> Result<(), sys::EspError> {
    let pin = sys::gpio_config_t {
        pin_bit_mask: 1 << PIN,
        mode: sys::gpio_mode_t_GPIO_MODE_INPUT,
        ..Default::default()
    };

    // SAFETY: this thread is the only user of the channel; the idle level 1 is "off".
    sys::esp!(unsafe { sys::ledc_stop(MODE, CHANNEL, 1) })?;

    // SAFETY: the configuration is valid and lives for the call; the pin belongs to this
    // thread.
    sys::esp!(unsafe { sys::gpio_config(&raw const pin) })
}

/// Sets the part of the time the lights are on, of 1024.
fn set_duty(duty: u32) -> Result<(), sys::EspError> {
    // SAFETY: this thread is the only user of the channel, which is configured.
    sys::esp!(unsafe { sys::ledc_set_duty(MODE, CHANNEL, duty) })?;

    // SAFETY: as above.
    sys::esp!(unsafe { sys::ledc_update_duty(MODE, CHANNEL) })
}
