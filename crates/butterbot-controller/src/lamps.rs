//! How the lights of the controller blink: `LEDController`, `LEDBlinkFunction` and
//! `BigGreenLEDBlinkFunction` of the C++ firmware.
//!
//! | Light | When | Pattern |
//! |---|---|---|
//! | Wi-Fi | looking for the robot | [`Pattern::SEARCHING`] |
//! | Wi-Fi | connected | on |
//! | big green | looking for the robot | [`Pattern::Triple`] |
//! | big green | the robot reports something | [`Pattern::data`] |
//! | battery | battery very low | [`Pattern::BATTERY_LOW`] |

/// Brightness of the small lights when on, from 0 to 1.
pub const DIM: f32 = 0.1;

/// Brightness of the big green light when on, from 0 to 1. A quarter in the C++
/// firmware.
pub const GREEN: f32 = 1.0;

/// Every how long the big green light blinks three times while the controller looks for
/// the robot, in ms.
const TRIPLE_EVERY_MS: u32 = 1_000;

/// How long the three blinks take together, in ms. 250 in the C++ firmware, with blinks
/// half as long as here.
const TRIPLE_FOR_MS: u32 = 520;

/// The time from one blink of the big green light to the next, in ms. 100 in the C++
/// firmware.
const GREEN_BLINK_MS: u32 = 200;

/// How long a blink of the big green light is on, in ms. 50 in the C++ firmware, which
/// is too short to look bright on the device.
const GREEN_ON_MS: u32 = 120;

/// How long a short blink is on, in ms.
const BLINK_ON_MS: u32 = 50;

/// What a light does over time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pattern {
    /// Off.
    #[default]
    Off,
    /// On.
    On,
    /// On at the start of every period.
    Blink {
        /// The time from one blink to the next, in ms.
        period_ms: u32,
        /// How long a blink is on, in ms.
        on_ms: u32,
        /// After how many blinks the light stays off; zero for never.
        count: u32,
    },
    /// Three short blinks every second.
    Triple,
}

impl Pattern {
    /// The Wi-Fi light while the controller looks for the robot.
    pub const SEARCHING: Self = Self::Blink {
        period_ms: 500,
        on_ms: BLINK_ON_MS,
        count: 0,
    };

    /// The battery light while the battery is very low.
    pub const BATTERY_LOW: Self = Self::Blink {
        period_ms: 1_000,
        on_ms: BLINK_ON_MS,
        count: 0,
    };

    /// The big green light for a report of the robot with this many bytes of details: a
    /// blink for every ten bytes, and at least one.
    #[must_use]
    pub fn data(detail_len: usize) -> Self {
        Self::Blink {
            period_ms: GREEN_BLINK_MS,
            on_ms: GREEN_ON_MS,
            count: u32::try_from(detail_len / 10).unwrap_or(u32::MAX).max(1),
        }
    }

    /// Whether the light is on when the pattern runs for `elapsed_ms`.
    #[must_use]
    pub fn is_on(self, elapsed_ms: u32) -> bool {
        match self {
            Self::Off => false,
            Self::On => true,
            Self::Blink {
                period_ms,
                on_ms,
                count,
            } => {
                let over = count != 0 && elapsed_ms / period_ms >= count;

                !over && elapsed_ms % period_ms <= on_ms
            }
            Self::Triple => {
                elapsed_ms % TRIPLE_EVERY_MS <= TRIPLE_FOR_MS
                    && elapsed_ms % GREEN_BLINK_MS <= GREEN_ON_MS
            }
        }
    }
}

/// A light with its pattern.
#[derive(Debug, Clone, Copy, Default)]
pub struct Lamp {
    /// What the light does.
    pattern: Pattern,
    /// Since when, in ms.
    since_ms: u32,
}

impl Lamp {
    /// Starts a pattern at the time `now_ms`. A pattern that already runs goes on as it
    /// is, unless it ends by itself: that one starts anew.
    pub fn set(&mut self, pattern: Pattern, now_ms: u32) {
        let ends = matches!(pattern, Pattern::Blink { count: 1.., .. });

        if pattern != self.pattern || ends {
            *self = Self {
                pattern,
                since_ms: now_ms,
            };
        }
    }

    /// Whether the light is on at the time `now_ms`.
    #[must_use]
    pub fn is_on(&self, now_ms: u32) -> bool {
        self.pattern.is_on(now_ms.wrapping_sub(self.since_ms))
    }
}
