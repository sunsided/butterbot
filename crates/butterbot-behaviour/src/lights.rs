//! The LED module: what its lights do, and what the robot says when told to change them.

use butterbot_phrases::Phrase;

/// The brightness of the lights when they are on, of 1.
const BRIGHTNESS: f32 = 0.1;

/// How long a flash of the strobe lasts, in milliseconds.
const STROBE_FLASH_MS: f32 = 50.0;

/// The fastest and the slowest strobe, as time from flash to flash in milliseconds.
const STROBE_PERIODS_MS: (f32, f32) = (100.0, 2_000.0);

/// The fastest and the slowest breathing, as time from breath to breath in milliseconds.
const BREATHE_PERIODS_MS: (f32, f32) = (500.0, 8_000.0);

/// By how much "faster" and "slower" change a period.
const SPEED_STEP: f32 = 1.5;

/// What the lights show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pattern {
    /// Dark.
    Off,
    /// Steady light.
    On,
    /// Short flashes.
    Strobe,
    /// Light that swells and fades.
    Breathe,
}

/// The lights of the LED module.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lights {
    /// What the lights show.
    pattern: Pattern,
    /// Time from flash to flash of the strobe, in milliseconds.
    strobe_period_ms: f32,
    /// Time from breath to breath, in milliseconds.
    breathe_period_ms: f32,
}

impl Default for Lights {
    fn default() -> Self {
        Self::new()
    }
}

impl Lights {
    /// Lights that are off, with the speeds the robot starts with.
    #[must_use]
    pub fn new() -> Self {
        Self {
            pattern: Pattern::Off,
            strobe_period_ms: 400.0,
            breathe_period_ms: 2_000.0,
        }
    }

    /// Lights that are off, with the given times from flash to flash of the strobe and
    /// from breath to breath, in seconds. Times beyond the limits become the limits.
    #[must_use]
    pub fn with_periods(strobe_s: f32, breathe_s: f32) -> Self {
        let within = |seconds: f32, (fastest, slowest): (f32, f32)| {
            (seconds * 1_000.0).max(fastest).min(slowest)
        };

        Self {
            pattern: Pattern::Off,
            strobe_period_ms: within(strobe_s, STROBE_PERIODS_MS),
            breathe_period_ms: within(breathe_s, BREATHE_PERIODS_MS),
        }
    }

    /// The times from flash to flash of the strobe and from breath to breath, in seconds.
    #[must_use]
    pub fn periods(&self) -> (f32, f32) {
        (
            self.strobe_period_ms / 1_000.0,
            self.breathe_period_ms / 1_000.0,
        )
    }

    /// The period of the pattern that shows and its limits (fastest, slowest), if the
    /// pattern has a speed.
    fn speed(&mut self) -> Option<(&mut f32, (f32, f32))> {
        match self.pattern {
            Pattern::Strobe => Some((&mut self.strobe_period_ms, STROBE_PERIODS_MS)),
            Pattern::Breathe => Some((&mut self.breathe_period_ms, BREATHE_PERIODS_MS)),
            Pattern::Off | Pattern::On => None,
        }
    }

    /// Switches the lights on. Returns what the robot says.
    pub fn turn_on(&mut self) -> Phrase {
        if self.pattern != Pattern::Off {
            return Phrase::LEDAlreadyTurnONPhrases;
        }

        self.pattern = Pattern::On;

        Phrase::LEDTurnONPhrases
    }

    /// Switches the lights off. Returns what the robot says.
    pub fn turn_off(&mut self) -> Phrase {
        if self.pattern == Pattern::Off {
            return Phrase::LEDAlreadyTurnOFFPhrases;
        }

        self.pattern = Pattern::Off;

        Phrase::LEDTurnOFFPhrases
    }

    /// Makes the lights flash. Returns what the robot says.
    pub fn strobe(&mut self) -> Phrase {
        self.pattern = Pattern::Strobe;

        Phrase::LEDStrobePhrases
    }

    /// Makes the lights swell and fade. Returns what the robot says.
    pub fn breathe(&mut self) -> Phrase {
        self.pattern = Pattern::Breathe;

        Phrase::LEDBreathePhrases
    }

    /// Speeds the pattern up. Returns what the robot says; as in the C++ firmware, it
    /// agrees even when the lights show nothing that has a speed.
    pub fn faster(&mut self) -> Phrase {
        if let Some((period, (fastest, _))) = self.speed() {
            if *period <= fastest {
                return Phrase::LEDAlreadyFasterPhrases;
            }

            *period = (*period / SPEED_STEP).max(fastest);
        }

        Phrase::LEDFasterPhrases
    }

    /// Slows the pattern down. Returns what the robot says; as in the C++ firmware, it
    /// agrees even when the lights show nothing that has a speed.
    pub fn slower(&mut self) -> Phrase {
        if let Some((period, (_, slowest))) = self.speed() {
            if *period >= slowest {
                return Phrase::LEDAlreadySlowerPhrases;
            }

            *period = (*period * SPEED_STEP).min(slowest);
        }

        Phrase::LEDSlowerPhrases
    }

    /// How bright the lights are, 0 to 1, `elapsed_ms` milliseconds after the pattern was
    /// last changed.
    #[must_use]
    pub fn brightness(&self, elapsed_ms: f32) -> f32 {
        match self.pattern {
            Pattern::Off => 0.0,
            Pattern::On => BRIGHTNESS,
            Pattern::Strobe => {
                let flashing = elapsed_ms % self.strobe_period_ms < STROBE_FLASH_MS;

                if flashing { BRIGHTNESS } else { 0.0 }
            }
            Pattern::Breathe => {
                let turn = core::f32::consts::TAU * elapsed_ms / self.breathe_period_ms;

                BRIGHTNESS * (0.5 - 0.5 * turn.cos())
            }
        }
    }
}
