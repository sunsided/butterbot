//! Decodes a generated clip in the format of the robot's sound files.
//!
//! The fixture is half a second of a 440 Hz sine, encoded with
//! `ffmpeg -f lavfi -i sine=frequency=440:sample_rate=16000:duration=0.5 -ac 1 -c:a aac
//! -profile:a aac_low -b:a 24k -f adts`.

use butterbot_audio::{Error, decode_aac};

/// The fixture, AAC-LC in ADTS framing, 16 kHz, mono.
const SINE: &[u8] = include_bytes!("fixtures/sine-440hz-16khz-mono.aac");

#[test]
fn decodes_all_samples() {
    let samples = decode_aac(SINE.to_vec()).unwrap();

    // Half a second is 8000 samples; the encoder adds up to two frames of padding.
    assert!(
        (8000..=8000 + 2 * 1024).contains(&samples.len()),
        "{} samples",
        samples.len()
    );
}

#[test]
fn decoded_audio_is_the_sine() {
    let samples = decode_aac(SINE.to_vec()).unwrap();
    // Skip the start, where the encoder fades in.
    let steady = &samples[2048..7168];

    let crossings = steady
        .windows(2)
        .filter(|pair| pair[0] < 0 && pair[1] >= 0)
        .count();
    let peak = steady
        .iter()
        .map(|sample| sample.unsigned_abs())
        .max()
        .unwrap();

    // 5120 samples at 16 kHz are 0.32 s, so 440 Hz gives about 141 periods.
    assert!((139..=143).contains(&crossings), "{crossings} periods");
    assert!(peak > 2000, "peak {peak}");
}

#[test]
fn garbage_is_rejected() {
    assert!(matches!(decode_aac(vec![0x55; 512]), Err(Error::Format(_))));
}
