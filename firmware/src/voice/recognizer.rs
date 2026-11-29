//! Safe wrapper around `MultiNet`, the speech command recognizer of esp-sr.

use super::afe::Afe;
use core::ptr::NonNull;
use esp_idf_svc::sys::{self, EspError, esp, esp_sr};
use std::ffi::{CStr, CString, c_char};
use std::sync::Arc;

/// How long the recognizer listens for a command before it gives up, in milliseconds.
const LISTEN_MILLIS: i32 = 4000;

/// How sure the recognizer has to be to report a command, as in the C++ firmware.
const DETECTION_THRESHOLD: f32 = 0.35;

/// Phrases registered between two pauses that let other tasks run.
const PHRASES_PER_PAUSE: usize = 8;

/// Why the recognizer could not be set up.
#[derive(Debug)]
pub enum Error {
    /// The model partition holds no English `MultiNet` model.
    NoModel,
    /// esp-sr could not create the recognizer, usually for lack of memory.
    CreateFailed,
    /// A phrase contains a NUL character.
    InvalidPhrase,
    /// esp-sr rejected a call.
    Esp(EspError),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NoModel => f.write_str("no English MultiNet model in the model partition"),
            Self::CreateFailed => f.write_str("esp-sr could not create the speech recognizer"),
            Self::InvalidPhrase => f.write_str("phrase contains a NUL character"),
            Self::Esp(error) => write!(f, "esp-sr: {error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<EspError> for Error {
    fn from(error: EspError) -> Self {
        Self::Esp(error)
    }
}

/// What the recognizer made of the audio so far.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Still listening. Carries the phonemes heard so far, if any.
    Listening(Option<String>),
    /// A registered phrase was recognized.
    Recognized {
        /// Position of the phrase in the list given to [`Recognizer::set_phrases`].
        index: usize,
        /// The phrase as the recognizer reports it.
        transcript: String,
        /// How sure the recognizer is, between 0 and 1.
        confidence: f32,
    },
    /// The listening time ran out. Carries the phonemes of the last thing heard.
    TimedOut(String),
}

/// A running `MultiNet` recognizer.
///
/// esp-sr keeps the list of phrases in global state, so there can only be one recognizer.
pub struct Recognizer {
    /// The function table of the model.
    iface: &'static esp_sr::esp_mn_iface_t,
    /// The model instance. Owned; destroyed on drop.
    data: NonNull<esp_sr::model_iface_data_t>,
    /// Keeps the models in flash mapped while the recognizer lives.
    _afe: Arc<Afe>,
}

// SAFETY: the instance is only reached through `&mut self` and is not bound to a thread.
unsafe impl Send for Recognizer {}

impl Recognizer {
    /// Loads the English `MultiNet` model that the front end found in flash.
    ///
    /// # Errors
    ///
    /// See [`Error`].
    pub fn new(afe: Arc<Afe>) -> Result<Self, Error> {
        // SAFETY: the model list is alive as long as `afe`; the keywords are NUL-terminated.
        let name = unsafe {
            esp_sr::esp_srmodel_filter(
                afe.models().as_ptr(),
                esp_sr::ESP_MN_PREFIX.as_ptr().cast(),
                esp_sr::ESP_MN_ENGLISH.as_ptr().cast(),
            )
        };

        if name.is_null() {
            return Err(Error::NoModel);
        }

        // SAFETY: `name` is a model name from the list.
        let iface =
            unsafe { esp_sr::esp_mn_handle_from_name(name).as_ref() }.ok_or(Error::NoModel)?;
        let create = iface.create.ok_or(Error::NoModel)?;

        // SAFETY: `name` belongs to the function table it was looked up for.
        let data =
            NonNull::new(unsafe { create(name, LISTEN_MILLIS) }).ok_or(Error::CreateFailed)?;
        let recognizer = Self {
            iface,
            data,
            _afe: afe,
        };

        // SAFETY: `data` is the live instance of `iface`; the phrase list is created once,
        // here, and freed in `drop`.
        unsafe {
            if let Some(set_threshold) = iface.set_det_threshold {
                set_threshold(data.as_ptr(), DETECTION_THRESHOLD);
            }

            esp!(esp_sr::esp_mn_commands_alloc(iface, data.as_ptr()))?;
        }

        Ok(recognizer)
    }

    /// Replaces the phrases the recognizer listens for.
    ///
    /// Each phrase is its text and its phonemes; see `butterbot-voice` for the alphabet.
    /// Returns how many phrases esp-sr could not use; those are skipped, as in the C++
    /// firmware.
    ///
    /// # Errors
    ///
    /// See [`Error`].
    pub fn set_phrases<'a>(
        &mut self,
        phrases: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<usize, Error> {
        // SAFETY: the phrase list exists since `new`; the strings are NUL-terminated and
        // copied by esp-sr.
        unsafe {
            esp!(esp_sr::esp_mn_commands_clear())?;

            for (index, (text, phonemes)) in phrases.into_iter().enumerate() {
                let id = i32::try_from(index + 1).map_err(|_| Error::InvalidPhrase)?;
                let text = CString::new(text).map_err(|_| Error::InvalidPhrase)?;
                let phonemes = CString::new(phonemes).map_err(|_| Error::InvalidPhrase)?;

                esp!(esp_sr::esp_mn_commands_phoneme_add(
                    id,
                    text.as_ptr(),
                    phonemes.as_ptr()
                ))?;

                // Registering a few hundred phrases takes long enough to starve the idle
                // task and trip its watchdog.
                if (index + 1) % PHRASES_PER_PAUSE == 0 {
                    sys::vTaskDelay(1);
                }
            }

            let rejected = esp_sr::esp_mn_commands_update().as_ref();

            Ok(rejected.map_or(0, |rejected| usize::try_from(rejected.num).unwrap_or(0)))
        }
    }

    /// Hands one block of processed audio to the recognizer.
    ///
    /// After [`Outcome::Recognized`] and [`Outcome::TimedOut`] the recognizer starts over.
    ///
    /// # Panics
    ///
    /// Panics if the model lacks its detection functions, which would break its contract.
    pub fn detect(&mut self, samples: &[i16]) -> Outcome {
        let detect = self.iface.detect.expect("MultiNet without detect");
        let results = self.iface.get_results.expect("MultiNet without results");

        // SAFETY: `data` is the live instance. esp-sr only reads the samples, although its
        // signature is not const. The results point into the instance and are copied
        // before the next call into esp-sr.
        unsafe {
            let state = detect(self.data.as_ptr(), samples.as_ptr().cast_mut());
            let results = results(self.data.as_ptr()).as_ref();

            let outcome = match state {
                esp_sr::esp_mn_state_t_ESP_MN_STATE_DETECTED => results.map(recognized),
                esp_sr::esp_mn_state_t_ESP_MN_STATE_TIMEOUT => Some(Outcome::TimedOut(
                    results.map_or_else(String::new, |r| text(&r.raw_string)),
                )),
                _ => {
                    let heard = results
                        .map(|r| text(&r.raw_string))
                        .filter(|heard| !heard.is_empty());
                    return Outcome::Listening(heard);
                }
            };

            if let Some(clean) = self.iface.clean {
                clean(self.data.as_ptr());
            }

            outcome.unwrap_or_else(|| Outcome::TimedOut(String::new()))
        }
    }

    /// Makes the recognizer forget what it heard so far and start its listening time anew.
    pub fn restart(&mut self) {
        if let Some(clean) = self.iface.clean {
            // SAFETY: `data` is the live instance.
            unsafe { clean(self.data.as_ptr()) };
        }
    }
}

impl Drop for Recognizer {
    fn drop(&mut self) {
        // SAFETY: the phrase list and the instance were created in `new` and are released
        // once, here.
        unsafe {
            esp_sr::esp_mn_commands_free();

            if let Some(destroy) = self.iface.destroy {
                destroy(self.data.as_ptr());
            }
        }
    }
}

/// The best result of a detection as an [`Outcome`].
fn recognized(results: &esp_sr::esp_mn_results_t) -> Outcome {
    // Command numbers start at 1.
    match usize::try_from(results.command_id[0] - 1) {
        Ok(index) => Outcome::Recognized {
            index,
            transcript: text(&results.string),
            confidence: results.prob[0],
        },
        Err(_) => Outcome::TimedOut(text(&results.raw_string)),
    }
}

/// Copies a NUL-terminated buffer of esp-sr into a string.
fn text(buffer: &[c_char]) -> String {
    // SAFETY: reinterprets the bytes of the buffer; `c_char` and `u8` have the same layout.
    let bytes = unsafe { core::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), buffer.len()) };

    CStr::from_bytes_until_nul(bytes)
        .map(|text| text.to_string_lossy().into_owned())
        .unwrap_or_default()
}
