//! A small reverb for speech.

/// Delay lengths of the parallel comb filters, in samples, tuned for 16 kHz.
const COMB_LENGTHS: [usize; 4] = [401, 431, 461, 487];

/// Delay lengths of the serial allpass filters, in samples.
const ALLPASS_LENGTHS: [usize; 2] = [199, 157];

/// Feedback of the comb filters: room size 0.2 on the scale of the C++ firmware, which maps
/// 0..1 to 0.70..0.90.
const FEEDBACK: f32 = 0.70 + 0.2 * 0.20;

/// Damping of the comb filters: 0 is bright and metallic, 1 dark and absorbing.
const DAMPING: f32 = 0.8;

/// Share of the reverb in the output; the dry signal gets the rest.
const WET: f32 = 0.05;

/// Feedback of the allpass filters.
const ALLPASS_FEEDBACK: f32 = 0.5;

/// Schroeder-Moorer reverb: four parallel feedback comb filters into two serial allpass
/// filters, with the speech settings of the C++ firmware.
///
/// The delay lines keep ringing between calls and are never cleared, as in the C++ firmware.
#[derive(Debug, Clone)]
pub struct Reverb {
    /// The parallel comb filters.
    combs: [Comb; 4],
    /// The serial allpass filters.
    allpasses: [Allpass; 2],
}

impl Reverb {
    /// Creates a silent reverb.
    #[must_use]
    pub fn new() -> Self {
        Self {
            combs: COMB_LENGTHS.map(Comb::new),
            allpasses: ALLPASS_LENGTHS.map(Allpass::new),
        }
    }

    /// Adds reverb to the samples in place.
    pub fn process(&mut self, samples: &mut [i16]) {
        for sample in samples {
            *sample = self.step(*sample);
        }
    }

    /// Processes one sample.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the value is clamped to the range of i16"
    )]
    fn step(&mut self, sample: i16) -> i16 {
        let input = f32::from(sample) * (1.0 / 32768.0);

        let mut sum = 0.0;

        for comb in &mut self.combs {
            sum += comb.step(input);
        }

        let mut reverb = sum * 0.25;

        for allpass in &mut self.allpasses {
            reverb = allpass.step(reverb);
        }

        let output = input * (1.0 - WET) + reverb * WET;

        (output * 32768.0).clamp(-32768.0, 32767.0) as i16
    }
}

impl Default for Reverb {
    fn default() -> Self {
        Self::new()
    }
}

/// Feedback comb filter with a low-pass in the feedback path.
#[derive(Debug, Clone)]
struct Comb {
    /// The delay line. Never empty.
    line: Vec<f32>,
    /// Position of the oldest sample in the delay line.
    position: usize,
    /// State of the low-pass filter.
    filtered: f32,
}

impl Comb {
    /// Creates a comb filter with a delay of `length` samples.
    fn new(length: usize) -> Self {
        Self {
            line: vec![0.0; length],
            position: 0,
            filtered: 0.0,
        }
    }

    /// Feeds one sample and returns the delayed one.
    fn step(&mut self, input: f32) -> f32 {
        let output = self.line[self.position];

        self.filtered = output * (1.0 - DAMPING) + self.filtered * DAMPING;
        self.line[self.position] = input + self.filtered * FEEDBACK;
        self.position = (self.position + 1) % self.line.len();

        output
    }
}

/// Allpass filter that smears the echoes of the comb filters.
#[derive(Debug, Clone)]
struct Allpass {
    /// The delay line. Never empty.
    line: Vec<f32>,
    /// Position of the oldest sample in the delay line.
    position: usize,
}

impl Allpass {
    /// Creates an allpass filter with a delay of `length` samples.
    fn new(length: usize) -> Self {
        Self {
            line: vec![0.0; length],
            position: 0,
        }
    }

    /// Feeds one sample and returns the filtered one.
    fn step(&mut self, input: f32) -> f32 {
        let delayed = self.line[self.position];

        self.line[self.position] = input + delayed * ALLPASS_FEEDBACK;
        self.position = (self.position + 1) % self.line.len();

        delayed - input
    }
}
