//! Dynamic range compressor for speech.

/// Sample rate the time constants are computed for, in Hz.
const SAMPLE_RATE: f32 = 16_000.0;

/// Level above which the gain is reduced, as a fraction of full scale (about -14 dBFS).
const THRESHOLD: f32 = 0.2;

/// Compression ratio: 4 means 4:1.
const RATIO: f32 = 4.0;

/// Gain applied after the compression.
const MAKEUP: f32 = 1.5;

/// Time the level follower takes to react to a rising level, in seconds.
const ATTACK_SECONDS: f32 = 0.005;

/// Time the level follower takes to react to a falling level, in seconds.
const RELEASE_SECONDS: f32 = 0.080;

/// Single-channel feed-forward compressor.
///
/// A one-pole peak follower with a fast attack and a slow release drives a gain reduction
/// above the threshold; a makeup gain then lifts the whole signal. It carries the followed
/// level as state, so call [`Self::reset`] at the start of each utterance.
#[derive(Debug, Clone)]
pub struct Compressor {
    /// Follower coefficient while the level rises.
    attack: f32,
    /// Follower coefficient while the level falls.
    release: f32,
    /// The followed peak level, between 0 and 1.
    envelope: f32,
}

impl Compressor {
    /// Creates a compressor with the settings of the C++ firmware.
    #[must_use]
    pub fn new() -> Self {
        Self {
            attack: (-1.0 / (ATTACK_SECONDS * SAMPLE_RATE)).exp(),
            release: (-1.0 / (RELEASE_SECONDS * SAMPLE_RATE)).exp(),
            envelope: 0.0,
        }
    }

    /// Clears the followed level.
    pub fn reset(&mut self) {
        self.envelope = 0.0;
    }

    /// Compresses the samples in place.
    pub fn process(&mut self, samples: &mut [i16]) {
        for sample in samples {
            *sample = self.step(*sample);
        }
    }

    /// Compresses one sample.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the value is clamped to the range of i16"
    )]
    fn step(&mut self, sample: i16) -> i16 {
        let input = f32::from(sample) * (1.0 / 32768.0);
        let level = input.abs();

        let coefficient = if level > self.envelope {
            self.attack
        } else {
            self.release
        };
        self.envelope = coefficient * self.envelope + (1.0 - coefficient) * level;

        let reduction = if self.envelope > THRESHOLD {
            (self.envelope / THRESHOLD).powf(1.0 / RATIO - 1.0)
        } else {
            1.0
        };

        // The C++ firmware scales by 32767 here and by 32768 in the reverb; kept as is.
        (input * reduction * MAKEUP * 32767.0).clamp(-32768.0, 32767.0) as i16
    }
}

impl Default for Compressor {
    fn default() -> Self {
        Self::new()
    }
}
