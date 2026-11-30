//! The playback service: plays queued sound clips and speech on its own thread.
//!
//! The queueing rules are those of the C++ firmware: [`Audio::play`] replaces whatever
//! plays, [`Audio::enqueue`] appends, [`Audio::stop`] ends everything. Speech runs through
//! the compressor and the reverb; clips are played as they are.

use crate::speaker::Speaker;
use crate::speech::Speech;
use butterbot_audio::decode_aac;
use butterbot_audio::effects::SpeechEffects;
use butterbot_audio::playlist::Playlist;
use esp_idf_svc::hal::task::thread::{MallocCap, ThreadSpawnConfiguration};
use std::error::Error;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Stack of the playing thread. Speech synthesis was measured to use under 3 KB.
const STACK_BYTES: usize = 16 * 1024;

/// Stack of the thread that decodes a clip. The AAC decoder was measured to use about 75 KB;
/// with 32 KB the chip hangs without a message.
const DECODER_STACK_BYTES: usize = 128 * 1024;

/// Samples sent to the speaker between two checks for a stop.
const CHUNK_SAMPLES: usize = 1024;

/// Silence played before the amplifier is switched off, in samples: 0.1 s.
const TAIL_SAMPLES: usize = 1_600;

/// Something the robot can play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sound {
    /// An AAC clip in a file, for example `/spiffs/dice/roll_1.aac`.
    Clip(PathBuf),
    /// An AAC clip held in memory.
    Aac(Vec<u8>),
    /// A US English text to speak. An empty text plays nothing.
    Speech(String),
    /// Phones of the speech synthesizer to speak, separated by spaces, for a name the
    /// robot knows only by its sound.
    Phones(String),
}

/// What the callers and the playing thread share.
struct Shared {
    /// The sounds to play.
    playlist: Mutex<Playlist<Sound>>,
    /// Signalled when the playlist gets sounds and when playback ends.
    changed: Condvar,
    /// The gain as the bits of an `f32`.
    gain: AtomicU32,
}

impl Shared {
    /// Locks the playlist. A panic of another thread leaves it usable.
    fn playlist(&self) -> MutexGuard<'_, Playlist<Sound>> {
        self.playlist.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The current gain.
    fn gain(&self) -> f32 {
        f32::from_bits(self.gain.load(Ordering::Relaxed))
    }
}

/// Handle to the playback service. Cheap to clone; all clones control the same playback.
#[derive(Clone)]
pub struct Audio {
    /// State shared with the playing thread.
    shared: Arc<Shared>,
}

impl Audio {
    /// Starts the playing thread.
    ///
    /// `amplifier` switches the speaker amplifier on (`true`) and off; the service calls it
    /// when playback starts and ends. The gain starts at `1.0`.
    ///
    /// # Errors
    ///
    /// Fails if the thread cannot be started.
    pub fn start(
        speaker: Speaker<'static>,
        amplifier: impl FnMut(bool) + Send + 'static,
    ) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            playlist: Mutex::new(Playlist::new()),
            changed: Condvar::new(),
            gain: AtomicU32::new(1.0_f32.to_bits()),
        });

        let player = Player {
            shared: Arc::clone(&shared),
            speaker,
            amplifier: Box::new(amplifier),
            amplifier_on: false,
            effects: SpeechEffects::new(),
        };

        std::thread::Builder::new()
            .name("audio".into())
            .stack_size(STACK_BYTES)
            .spawn(move || player.run())?;

        Ok(Self { shared })
    }

    /// Plays the sounds now, in place of whatever plays or waits.
    pub fn play(&self, sounds: impl IntoIterator<Item = Sound>) {
        self.shared.playlist().play(sounds);
        self.shared.changed.notify_all();
    }

    /// Plays the sounds after everything that plays or waits already.
    pub fn enqueue(&self, sounds: impl IntoIterator<Item = Sound>) {
        self.shared.playlist().enqueue(sounds);
        self.shared.changed.notify_all();
    }

    /// Stops playback and drops everything that waits.
    pub fn stop(&self) {
        self.shared.playlist().stop();
    }

    /// Sets the playback level; `1.0` plays sounds as they are.
    pub fn set_gain(&self, gain: f32) {
        self.shared.gain.store(gain.to_bits(), Ordering::Relaxed);
    }

    /// Whether a sound is playing or waiting.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.shared.playlist().is_playing()
    }

    /// Waits until nothing plays any more, at most for `timeout`.
    ///
    /// Returns `false` if the time ran out first.
    #[must_use]
    pub fn wait_end(&self, timeout: Duration) -> bool {
        let (playlist, _) = self
            .shared
            .changed
            .wait_timeout_while(self.shared.playlist(), timeout, |playlist| {
                playlist.is_playing()
            })
            .unwrap_or_else(PoisonError::into_inner);

        !playlist.is_playing()
    }
}

/// The playing thread's side of the service.
struct Player {
    /// State shared with the callers.
    shared: Arc<Shared>,
    /// The output.
    speaker: Speaker<'static>,
    /// Switches the speaker amplifier.
    amplifier: Box<dyn FnMut(bool) + Send>,
    /// Whether the amplifier is on.
    amplifier_on: bool,
    /// The effect chain for speech.
    effects: SpeechEffects,
}

impl Player {
    /// Plays sounds as they arrive. Never returns.
    fn run(mut self) -> ! {
        // Flite is bound to the thread that started it.
        let mut speech = Speech::new();

        loop {
            let next = self.shared.playlist().take_next();

            let Some((sound, generation)) = next else {
                self.idle();
                continue;
            };

            self.set_amplifier(true);

            if let Err(error) = self.play(&mut speech, &sound, generation) {
                log::error!("cannot play {sound:?}: {error}");
            }
        }
    }

    /// Ends playback and sleeps until there are sounds again.
    fn idle(&mut self) {
        self.shared.changed.notify_all();

        if self.amplifier_on {
            self.play_tail();
        }

        // A sound that arrived during the tail keeps the amplifier on.
        if self.shared.playlist().is_empty() {
            self.set_amplifier(false);
        }

        let playlist = self.shared.playlist();
        drop(
            self.shared
                .changed
                .wait_while(playlist, |playlist| playlist.is_empty())
                .unwrap_or_else(PoisonError::into_inner),
        );
    }

    /// Plays a short silence, so that the last sound leaves the output buffers.
    fn play_tail(&mut self) {
        if let Err(error) = self.speaker.play(&[0; TAIL_SAMPLES], 0.0) {
            log::error!("cannot play the silent tail: {error}");
        }
    }

    /// Switches the amplifier if it is not in the wanted state already.
    fn set_amplifier(&mut self, on: bool) {
        if self.amplifier_on != on {
            (self.amplifier)(on);
            self.amplifier_on = on;
        }
    }

    /// Whether the sound of the given generation should still be played.
    fn is_current(&self, generation: u64) -> bool {
        self.shared.playlist().generation() == generation
    }

    /// Plays one sound to its end, or until it is obsolete.
    fn play(
        &mut self,
        speech: &mut Speech,
        sound: &Sound,
        generation: u64,
    ) -> Result<(), Box<dyn Error>> {
        match sound {
            Sound::Clip(path) => self.play_aac(std::fs::read(path)?, generation),
            Sound::Aac(clip) => self.play_aac(clip.clone(), generation),
            Sound::Speech(text) => self.speak(speech, text, false, generation),
            Sound::Phones(phones) => self.speak(speech, phones, true, generation),
        }
    }

    /// Decodes an AAC clip and plays it.
    fn play_aac(&mut self, clip: Vec<u8>, generation: u64) -> Result<(), Box<dyn Error>> {
        let samples = decode(clip)?;

        for chunk in samples.chunks(CHUNK_SAMPLES) {
            if !self.is_current(generation) {
                break;
            }

            self.speaker.play(chunk, self.shared.gain())?;
        }

        Ok(())
    }

    /// Speaks through the effect chain: a text, or with `phones` set the phones of the
    /// synthesizer in `text`.
    fn speak(
        &mut self,
        speech: &mut Speech,
        text: &str,
        phones: bool,
        generation: u64,
    ) -> Result<(), Box<dyn Error>> {
        if text.is_empty() {
            return Ok(());
        }

        self.effects.start_utterance();

        let mut failure = None;
        let mut buffer = Vec::new();

        let sink = |samples: &[i16], _| {
            // Checked for every chunk, so a stop holds for the rest of the text.
            if !self.is_current(generation) {
                return false;
            }

            buffer.clear();
            buffer.extend_from_slice(samples);
            self.effects.process(&mut buffer);

            failure = self.speaker.play(&buffer, self.shared.gain()).err();
            failure.is_none()
        };

        if phones {
            speech.say_phones(text, sink)?;
        } else {
            speech.say(text, sink)?;
        }

        failure.map_or(Ok(()), |error| Err(error.into()))
    }
}

/// Decodes an AAC clip on a thread of its own, whose large stack lies in external RAM.
///
/// Internal RAM is too scarce for that stack. A stack in external RAM is only safe for code
/// that does not touch the flash, which holds for the decoder: the clip is in memory.
fn decode(clip: Vec<u8>) -> Result<Vec<i16>, Box<dyn Error>> {
    let usual = ThreadSpawnConfiguration::get().unwrap_or_default();

    ThreadSpawnConfiguration {
        stack_alloc_caps: MallocCap::Spiram | MallocCap::Cap8bit,
        ..Default::default()
    }
    .set()?;

    let decoder = std::thread::Builder::new()
        .name("aac".into())
        .stack_size(DECODER_STACK_BYTES)
        .spawn(move || decode_aac(clip));

    usual.set()?;

    Ok(decoder?.join().map_err(|_| "the AAC decoder panicked")??)
}
