//! Safe wrapper around the esp-sr audio front end (AFE).
//!
//! The AFE takes raw microphone samples on one task ([`Afe::feed`]) and hands out processed
//! audio together with the voice activity state on another ([`Afe::fetch`]). The settings
//! are those of the C++ firmware: two microphones, no wake word, no echo cancellation, voice
//! activity detection and automatic gain control.

use core::ffi::CStr;
use core::ptr::NonNull;
use esp_idf_svc::sys::esp_sr;

/// Label of the flash partition that holds the esp-sr models, as in `partitions.csv`.
const MODEL_PARTITION: &CStr = c"model";

/// Input format of the AFE: two microphone channels, no reference channel.
const INPUT_FORMAT: &CStr = c"MM";

/// Why the audio front end could not be created.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Error {
    /// The model partition is missing or holds no models.
    NoModels,
    /// esp-sr rejected the configuration.
    InvalidConfig,
    /// esp-sr could not allocate the front end, usually for lack of memory.
    CreateFailed,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NoModels => "no esp-sr models in the model partition",
            Self::InvalidConfig => "esp-sr rejected the audio front end configuration",
            Self::CreateFailed => "esp-sr could not create the audio front end",
        })
    }
}

impl std::error::Error for Error {}

/// Voice activity as reported with each block of processed audio.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum VoiceActivity {
    /// Nobody is speaking.
    Silence,
    /// Speech is ongoing.
    Speech,
}

/// A running esp-sr audio front end.
pub struct Afe {
    /// The function table of the front end implementation esp-sr picked for the config.
    iface: &'static esp_sr::esp_afe_sr_iface_t,
    /// The front end instance. Owned; destroyed on drop.
    data: NonNull<esp_sr::esp_afe_sr_data_t>,
    /// The configuration the instance was created from. Owned; freed on drop.
    config: NonNull<esp_sr::afe_config_t>,
    /// The models loaded from flash. Owned; released on drop.
    models: NonNull<esp_sr::srmodel_list_t>,
}

// SAFETY: esp-sr documents `feed` and `fetch` as callable from two different tasks at the
// same time; they hand data over through an internal ring buffer. Every other access goes
// through `&self` methods that only read values fixed at creation.
unsafe impl Send for Afe {}
// SAFETY: see `Send`.
unsafe impl Sync for Afe {}

impl Afe {
    /// Loads the models from flash and starts the front end.
    ///
    /// # Errors
    ///
    /// See [`Error`].
    pub fn new() -> Result<Self, Error> {
        // SAFETY: the label is NUL-terminated and outlives the call.
        let models = unsafe { esp_sr::esp_srmodel_init(MODEL_PARTITION.as_ptr()) };
        let models = NonNull::new(models).ok_or(Error::NoModels)?;

        let config = configure(models)?;

        // SAFETY: `config` is a valid configuration returned by `afe_config_init`.
        let iface = unsafe { esp_sr::esp_afe_handle_from_config(config.as_ptr()).as_ref() };
        let iface = iface.ok_or(Error::InvalidConfig)?;
        let create = iface.create_from_config.ok_or(Error::InvalidConfig)?;

        // SAFETY: `config` is valid and matches the function table it was derived from.
        let data = NonNull::new(unsafe { create(config.as_ptr()) }).ok_or(Error::CreateFailed)?;

        Ok(Self {
            iface,
            data,
            config,
            models,
        })
    }

    /// The number of samples [`feed`](Self::feed) takes: one chunk of every input channel,
    /// interleaved.
    pub fn feed_len(&self) -> usize {
        let chunk = self
            .iface
            .get_feed_chunksize
            .expect("AFE without chunk size");
        let channels = self
            .iface
            .get_channel_num
            .expect("AFE without channel count");

        // SAFETY: `data` is the live instance belonging to `iface`.
        let (chunk, channels) =
            unsafe { (chunk(self.data.as_ptr()), channels(self.data.as_ptr())) };

        usize::try_from(chunk * channels).expect("AFE reported a negative buffer size")
    }

    /// Hands one block of interleaved 16 kHz microphone samples to the front end.
    ///
    /// # Panics
    ///
    /// Panics if `samples` is not exactly [`feed_len`](Self::feed_len) long.
    pub fn feed(&self, samples: &[i16]) {
        assert_eq!(samples.len(), self.feed_len(), "wrong AFE feed block size");
        let feed = self.iface.feed.expect("AFE without feed");

        // SAFETY: `data` is the live instance and `samples` holds the block size esp-sr reads.
        unsafe { feed(self.data.as_ptr(), samples.as_ptr()) };
    }

    /// Waits for the next block of processed audio and returns the voice activity in it.
    ///
    /// Returns `None` if esp-sr reports an error, for example because nothing was fed for
    /// two seconds.
    pub fn fetch(&self) -> Option<VoiceActivity> {
        let fetch = self.iface.fetch.expect("AFE without fetch");

        // SAFETY: `data` is the live instance. The result points into the instance and is
        // only read before the next call into esp-sr.
        let result = unsafe { fetch(self.data.as_ptr()).as_ref() }?;

        if result.ret_value == esp_sr::ESP_FAIL {
            return None;
        }

        Some(if result.vad_state == esp_sr::vad_state_t_VAD_SPEECH {
            VoiceActivity::Speech
        } else {
            VoiceActivity::Silence
        })
    }
}

impl Drop for Afe {
    fn drop(&mut self) {
        // SAFETY: the three pointers are owned by `self`, still valid, and released in the
        // reverse order of their creation.
        unsafe {
            if let Some(destroy) = self.iface.destroy {
                destroy(self.data.as_ptr());
            }

            esp_sr::afe_config_free(self.config.as_ptr());
            esp_sr::esp_srmodel_deinit(self.models.as_ptr());
        }
    }
}

/// Builds the front end configuration of the C++ firmware.
fn configure(
    models: NonNull<esp_sr::srmodel_list_t>,
) -> Result<NonNull<esp_sr::afe_config_t>, Error> {
    // SAFETY: the format string is NUL-terminated and `models` is a live model list.
    let config = unsafe {
        esp_sr::afe_config_init(
            INPUT_FORMAT.as_ptr(),
            models.as_ptr(),
            esp_sr::afe_type_t_AFE_TYPE_SR,
            esp_sr::afe_mode_t_AFE_MODE_HIGH_PERF,
        )
    };
    let mut config = NonNull::new(config).ok_or(Error::InvalidConfig)?;

    // SAFETY: `config` was just allocated by esp-sr and nothing else refers to it yet.
    let settings = unsafe { config.as_mut() };
    settings.wakenet_init = false;
    settings.aec_init = false;
    settings.se_init = false;
    settings.ns_init = false;
    settings.afe_ringbuf_size = 50;
    settings.memory_alloc_mode = esp_sr::afe_memory_alloc_mode_t_AFE_MEMORY_ALLOC_MORE_PSRAM;
    settings.vad_init = true;
    settings.vad_mode = esp_sr::vad_mode_t_VAD_MODE_0;
    settings.vad_min_speech_ms = 64;
    settings.vad_delay_ms = 384;
    settings.agc_init = true;
    settings.agc_mode = esp_sr::afe_agc_mode_t_AFE_AGC_MODE_WEBRTC;
    settings.agc_compression_gain_db = 9;
    settings.agc_target_level_dbfs = -3;

    Ok(config)
}
