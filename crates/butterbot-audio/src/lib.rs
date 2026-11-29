//! Audio decoding for the Rust firmware of the `CircuitMess` `ButterBot`.
//!
//! The sound clips of the robot are AAC-LC in ADTS framing, 16 kHz, mono. The C++ firmware
//! decodes them with the Helix decoder; this crate uses the pure-Rust Symphonia instead, so
//! the same code runs on the robot and in tests on the host.
//!
//! Ported from the firmware of `CircuitMess` (MIT, Copyright (c) 2026 `CircuitMess` d.o.o.); the
//! notice is in `LICENSE-CircuitMess.md` at the root of the repository.

#![forbid(unsafe_code)]

pub mod effects;
pub mod playlist;

use std::io::Cursor;
use symphonia::core::audio::sample::Sample;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;

/// Sample rate of the speaker path of the robot, in Hz. Clips must have this rate.
pub const SAMPLE_RATE_HZ: u32 = 16_000;

/// Why a clip could not be decoded.
#[derive(Debug)]
pub enum Error {
    /// The data is not an AAC stream Symphonia understands.
    Format(SymphoniaError),
    /// The clip has no audio track with known parameters.
    NoAudio,
    /// The clip is not mono; the value is its number of channels.
    NotMono(usize),
    /// The clip has another sample rate than [`SAMPLE_RATE_HZ`]; the value is its rate.
    SampleRate(u32),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Format(error) => write!(f, "not a decodable AAC clip: {error}"),
            Self::NoAudio => f.write_str("clip has no audio track"),
            Self::NotMono(channels) => write!(f, "clip has {channels} channels, expected mono"),
            Self::SampleRate(rate) => {
                write!(f, "clip has {rate} Hz, expected {SAMPLE_RATE_HZ} Hz")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Format(error) => Some(error),
            _ => None,
        }
    }
}

impl From<SymphoniaError> for Error {
    fn from(error: SymphoniaError) -> Self {
        Self::Format(error)
    }
}

/// Decodes a whole AAC clip (ADTS framing) to 16-bit mono samples at [`SAMPLE_RATE_HZ`].
///
/// The clips of the robot are a few kilobytes each, so decoding one in a single step is
/// fine. A frame that fails to decode is skipped, as the C++ firmware does.
///
/// # Errors
///
/// See [`Error`].
pub fn decode_aac(clip: Vec<u8>) -> Result<Vec<i16>, Error> {
    let stream = MediaSourceStream::new(
        Box::new(Cursor::new(clip)),
        MediaSourceStreamOptions::default(),
    );
    let mut format = symphonia::default::get_probe().probe(
        &Hint::new(),
        stream,
        FormatOptions::default(),
        MetadataOptions::default(),
    )?;

    let track = format
        .default_track(TrackType::Audio)
        .ok_or(Error::NoAudio)?;
    let track_id = track.id;
    let parameters = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio());
    let parameters = parameters.ok_or(Error::NoAudio)?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(parameters, &AudioDecoderOptions::default())?;

    let mut samples = Vec::new();
    let mut frame = Vec::new();

    while let Some(packet) = format.next_packet()? {
        if packet.track_id != track_id {
            continue;
        }

        let audio = match decoder.decode(&packet) {
            Ok(audio) => audio,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(error) => return Err(error.into()),
        };

        let spec = audio.spec();

        if spec.channels().count() != 1 {
            return Err(Error::NotMono(spec.channels().count()));
        }

        if spec.rate() != SAMPLE_RATE_HZ {
            return Err(Error::SampleRate(spec.rate()));
        }

        frame.resize(audio.samples_interleaved(), i16::MID);
        audio.copy_to_slice_interleaved(&mut frame);
        samples.extend_from_slice(&frame);
    }

    Ok(samples)
}
