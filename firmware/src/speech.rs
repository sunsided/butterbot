//! Speech synthesis with flite, the synthesizer of the C++ firmware.
//!
//! Flite and its voice are C code with patches of the C++ firmware; they allocate their
//! working memory in external RAM. This module is the safe front of it: text goes in,
//! 16-bit mono samples come out in chunks while the synthesis runs.

use esp_idf_svc::sys::flite;
use std::ffi::{CStr, CString, NulError, c_char, c_int, c_void};

/// Samples flite collects at least before it hands them over, as in the C++ firmware.
const MIN_CHUNK_SAMPLES: c_int = 512;

/// Receives one chunk of samples with its sample rate in Hz; returns `false` to stop.
type Sink<'a> = &'a mut dyn FnMut(&[i16], u32) -> bool;

/// A synthesis function of flite: takes the input, the voice and the output type, and
/// returns the length of the speech in seconds.
type Synthesis = unsafe extern "C" fn(*const c_char, *mut flite::cst_voice, *const c_char) -> f32;

/// The flite synthesizer with the voice `cmu_us_kal16`.
///
/// Not `Send`: flite keeps global state and the voice is used from one thread only.
pub struct Speech {
    /// The registered voice. Owns the streaming settings attached to its features.
    voice: *mut flite::cst_voice,
    /// Streaming settings of the voice; `userdata` points to the sink during [`Self::say`].
    streaming: *mut flite::cst_audio_streaming_info,
}

impl Speech {
    /// Starts flite and registers the voice.
    ///
    /// Call this once; flite has no way to shut down again.
    ///
    /// # Panics
    ///
    /// Panics if flite cannot provide the voice, which means it ran out of memory.
    #[must_use]
    pub fn new() -> Self {
        // SAFETY: flite is initialised before any other call to it; the voice and the
        // streaming settings are checked for null before use. The settings are allocated
        // by flite, which frees them together with the voice.
        unsafe {
            flite::flite_init();

            let voice = flite::register_cmu_us_kal16(core::ptr::null());
            let streaming = flite::new_audio_streaming_info();
            assert!(
                !voice.is_null() && !streaming.is_null(),
                "flite is out of memory"
            );

            (*streaming).min_buffsize = MIN_CHUNK_SAMPLES;
            (*streaming).asc = Some(on_chunk);
            flite::feat_set(
                (*voice).features,
                c"streaming_info".as_ptr(),
                flite::audio_streaming_info_val(streaming),
            );

            Self { voice, streaming }
        }
    }

    /// Speaks a US English text and hands the audio to `sink` chunk by chunk.
    ///
    /// Returns when the whole text is synthesized or the sink asked to stop. The sink gets
    /// the samples and their sample rate in Hz; it returns `false` to stop early.
    ///
    /// # Errors
    ///
    /// Fails if the text contains a NUL character.
    pub fn say(
        &mut self,
        text: &str,
        mut sink: impl FnMut(&[i16], u32) -> bool,
    ) -> Result<(), NulError> {
        self.synthesize(flite::flite_text_to_speech, text, &mut sink)
    }

    /// Speaks phones of the synthesizer, separated by spaces, for example
    /// `pau l ih s t pau`, and hands the audio to `sink` like [`Self::say`].
    ///
    /// # Errors
    ///
    /// Fails if `phones` contains a NUL character.
    pub fn say_phones(
        &mut self,
        phones: &str,
        mut sink: impl FnMut(&[i16], u32) -> bool,
    ) -> Result<(), NulError> {
        self.synthesize(flite::flite_phones_to_speech, phones, &mut sink)
    }

    /// Runs one of the synthesis functions of flite on `input`, with the audio going to
    /// `sink`.
    fn synthesize(
        &mut self,
        flite: Synthesis,
        input: &str,
        sink: Sink<'_>,
    ) -> Result<(), NulError> {
        let input = CString::new(input)?;
        let mut sink = sink;

        // SAFETY: the voice is valid for the life of `self`, and `flite` is a synthesis
        // function of flite that takes a text, a voice and an output type. The sink pointer
        // is only used by `on_chunk` during the synthesis call below and is cleared right
        // after it.
        unsafe {
            (*self.streaming).userdata = (&raw mut sink).cast::<c_void>();
            flite(input.as_ptr(), self.voice, STREAM.as_ptr());
            (*self.streaming).userdata = core::ptr::null_mut();
        }

        Ok(())
    }
}

impl Default for Speech {
    fn default() -> Self {
        Self::new()
    }
}

/// Return value of the streaming callback that keeps the synthesis going.
const CONTINUE: c_int = 0;

/// Output type that makes flite deliver the audio through the streaming callback only.
const STREAM: &CStr = c"stream";

/// Streaming callback of flite: forwards the new part of the wave to the sink.
///
/// # Safety
///
/// Called by flite with a valid wave and the streaming settings of [`Speech`], whose
/// `userdata` is null or points to a live [`Sink`].
unsafe extern "C" fn on_chunk(
    wave: *const flite::cst_wave,
    start: c_int,
    size: c_int,
    _last: c_int,
    streaming: *mut flite::cst_audio_streaming_info,
) -> c_int {
    // SAFETY: see the contract above; `start..start + size` lies inside the wave.
    let keep_going = unsafe {
        let Some(sink) = (*streaming).userdata.cast::<Sink<'_>>().as_mut() else {
            return flite::CST_AUDIO_STREAM_STOP;
        };

        let (Ok(start), Ok(size)) = (usize::try_from(start), usize::try_from(size)) else {
            return flite::CST_AUDIO_STREAM_STOP;
        };

        let samples = core::slice::from_raw_parts((*wave).samples.add(start), size);
        sink(samples, u32::try_from((*wave).sample_rate).unwrap_or(0))
    };

    if keep_going {
        CONTINUE
    } else {
        flite::CST_AUDIO_STREAM_STOP
    }
}
