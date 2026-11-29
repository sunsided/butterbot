//! The effects the robot applies to its speech: a compressor, then a touch of reverb.
//!
//! Both are ports of the C++ firmware and work in place on 16-bit mono samples at
//! [`SAMPLE_RATE_HZ`](crate::SAMPLE_RATE_HZ). Sound clips are played without them.

mod compressor;
mod reverb;

pub use compressor::Compressor;
pub use reverb::Reverb;

/// The effect chain for speech, with the settings of the C++ firmware.
#[derive(Debug, Clone, Default)]
pub struct SpeechEffects {
    /// Lifts the quiet body of the speech without clipping its peaks.
    compressor: Compressor,
    /// Adds a short tail. Keeps ringing across utterances, as in the C++ firmware.
    reverb: Reverb,
}

impl SpeechEffects {
    /// Creates the chain in its idle state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Prepares for a new utterance: clears the level the compressor has followed so far.
    pub fn start_utterance(&mut self) {
        self.compressor.reset();
    }

    /// Applies compressor and reverb to the samples.
    pub fn process(&mut self, samples: &mut [i16]) {
        self.compressor.process(samples);
        self.reverb.process(samples);
    }
}
