//! Decodes AAC clips given on the command line and prints their length.
//!
//! `cargo run -p butterbot-audio --example decode -- path/to/*.aac`

use butterbot_audio::{SAMPLE_RATE_HZ, decode_aac};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for path in std::env::args().skip(1) {
        let samples = decode_aac(std::fs::read(&path)?)?;
        let millis = samples.len() as u64 * 1000 / u64::from(SAMPLE_RATE_HZ);
        println!("{path}: {} samples, {millis} ms", samples.len());
    }

    Ok(())
}
