//! Compares the effects with the C++ firmware.
//!
//! The fixtures are the output of `Compressor.cpp` and `Reverb.cpp` of the C++ firmware
//! (commit e3b8dd5), compiled for the host and fed with the signal of [`input`]:
//! `effects-compressor.s16le` is the compressor alone, `effects-speech.s16le` the compressor
//! followed by the reverb with room size 0.2, damping 0.8 and wet 0.05, in chunks of 512.

use butterbot_audio::effects::{Compressor, SpeechEffects};

/// Output of the C++ compressor.
const COMPRESSOR: &[u8] = include_bytes!("fixtures/effects-compressor.s16le");

/// Output of the C++ speech chain.
const SPEECH: &[u8] = include_bytes!("fixtures/effects-speech.s16le");

/// Half a second of noise whose level ramps up twice, so the compressor works both below
/// and above its threshold.
fn input() -> Vec<i16> {
    let mut seed = 12345_u32;

    (0..8000_i32)
        .map(|index| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let bytes = seed.to_le_bytes();
            let noise = i32::from(i16::from_le_bytes([bytes[2], bytes[3]]));

            i16::try_from(noise * (index % 4000) / 4000).unwrap()
        })
        .collect()
}

/// Asserts that the samples equal the fixture within one step, which allows for different
/// rounding in the last bit of the float maths.
fn assert_matches(samples: &[i16], fixture: &[u8]) {
    let expected: Vec<i16> = fixture
        .chunks_exact(2)
        .map(|bytes| i16::from_le_bytes([bytes[0], bytes[1]]))
        .collect();

    assert_eq!(samples.len(), expected.len());

    for (index, (&ours, &theirs)) in samples.iter().zip(&expected).enumerate() {
        assert!(
            ours.abs_diff(theirs) <= 1,
            "sample {index}: {ours} instead of {theirs}"
        );
    }
}

#[test]
fn compressor_matches_the_cpp_firmware() {
    let mut samples = input();

    Compressor::new().process(&mut samples);

    assert_matches(&samples, COMPRESSOR);
}

#[test]
fn speech_chain_matches_the_cpp_firmware() {
    let mut samples = input();
    let mut effects = SpeechEffects::new();

    effects.start_utterance();

    for chunk in samples.chunks_mut(512) {
        effects.process(chunk);
    }

    assert_matches(&samples, SPEECH);
}

#[test]
fn the_effects_change_the_signal() {
    let mut samples = input();

    SpeechEffects::new().process(&mut samples);

    assert_ne!(samples, input());
}
