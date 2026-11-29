//! Voice input: the microphones, the esp-sr audio front end and the command recognizer.
//!
//! [`Listener`] ties them together the way the C++ firmware does: it listens for one
//! command for a few seconds, and if the recognizer could not settle on a phrase, the
//! fuzzy matcher of `butterbot-voice` gets a say on the phonemes that were heard.

pub mod afe;
pub mod microphones;
pub mod recognizer;

use crate::threads::with_external_stacks;
use afe::{Afe, VoiceActivity};
use butterbot_voice::ABORT_PHRASES;
use butterbot_voice::fuzzy::{Phrase, best_match};
use microphones::Microphones;
use recognizer::{Outcome, Recognizer};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Stack of the thread that feeds the microphones to the front end.
const FEED_STACK_BYTES: usize = 8 * 1024;

/// Failed fetches in a row after which listening gives up.
const MAX_FETCH_FAILURES: u32 = 5;

/// Why voice input could not be set up.
#[derive(Debug)]
pub enum Error {
    /// The audio front end failed.
    Afe(afe::Error),
    /// The command recognizer failed.
    Recognizer(recognizer::Error),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Afe(error) => error.fmt(f),
            Self::Recognizer(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

impl From<afe::Error> for Error {
    fn from(error: afe::Error) -> Self {
        Self::Afe(error)
    }
}

impl From<recognizer::Error> for Error {
    fn from(error: recognizer::Error) -> Self {
        Self::Recognizer(error)
    }
}

/// What [`Listener::listen`] heard.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// One of the commands.
    Command {
        /// Position of the command in the list given to [`Listener::set_commands`].
        index: usize,
        /// What the recognizer heard: the phrase, or phonemes for a fuzzy match.
        transcript: String,
        /// How sure the recognizer is, between 0 and 1; `None` for a fuzzy match.
        confidence: Option<f32>,
    },
    /// "Cancel" or "nevermind".
    Abort,
    /// No command. Carries the phonemes that were heard, if any.
    Nothing(String),
}

/// Listens for voice commands.
pub struct Listener<'d> {
    /// The audio front end.
    afe: Arc<Afe>,
    /// The command recognizer.
    recognizer: Recognizer,
    /// The microphones.
    microphones: Microphones<'d>,
    /// The phrases of the recognizer for the fuzzy matcher: the abort phrases, then the
    /// commands.
    phrases: Vec<Phrase<'static>>,
}

impl<'d> Listener<'d> {
    /// Loads the speech models and starts the front end. Takes a few seconds.
    ///
    /// # Errors
    ///
    /// See [`Error`].
    pub fn new(microphones: Microphones<'d>) -> Result<Self, Error> {
        let afe = Arc::new(Afe::new()?);
        let recognizer = Recognizer::new(Arc::clone(&afe))?;

        Ok(Self {
            afe,
            recognizer,
            microphones,
            phrases: Vec::new(),
        })
    }

    /// Sets the commands to listen for, each with its text. "Cancel" and "nevermind" are
    /// always listened for as well.
    ///
    /// Returns how many phrases the recognizer could not use.
    ///
    /// # Errors
    ///
    /// See [`Error`].
    pub fn set_commands(
        &mut self,
        commands: impl IntoIterator<Item = (&'static str, Phrase<'static>)>,
    ) -> Result<usize, Error> {
        let all: Vec<_> = ABORT_PHRASES.into_iter().chain(commands).collect();

        self.phrases = all.iter().map(|(_, phrase)| *phrase).collect();

        Ok(self
            .recognizer
            .set_phrases(all.iter().map(|(text, phrase)| (*text, phrase.phonemes)))?)
    }

    /// Listens for one command, for a few seconds.
    pub fn listen(&mut self) -> Heard {
        let Self {
            afe,
            recognizer,
            microphones,
            phrases,
        } = self;
        let afe: &Afe = afe;

        afe.reset();
        recognizer.restart();

        with_microphones(microphones, afe, || recognize(afe, recognizer, phrases))
            .unwrap_or_else(|| Heard::Nothing(String::new()))
    }

    /// Waits for somebody to say something, whatever it is: speech has to start within
    /// `start_within`, and counts as said when it ends or after `at_most`.
    ///
    /// Returns whether something was said.
    pub fn hear_speech(&mut self, start_within: Duration, at_most: Duration) -> bool {
        let afe: &Afe = &self.afe;

        afe.reset();

        with_microphones(&mut self.microphones, afe, || {
            if !wait_for(afe, VoiceActivity::Speech, start_within) {
                return false;
            }

            // Speech that does not end counts as said, too.
            let _ended = wait_for(afe, VoiceActivity::Silence, at_most);

            true
        })
        .unwrap_or(false)
    }
}

/// Waits until the front end reports `activity`, at most for `timeout`. Returns whether it
/// did.
fn wait_for(afe: &Afe, activity: VoiceActivity, timeout: Duration) -> bool {
    let start = Instant::now();

    while start.elapsed() < timeout {
        match afe.fetch() {
            Some(now) if now == activity => return true,
            Some(_) => {}
            None => return false,
        }
    }

    false
}

/// Runs `work` while a thread feeds the microphones into the front end. `None` if that
/// thread cannot be created.
fn with_microphones<T>(
    microphones: &mut Microphones<'_>,
    afe: &Afe,
    work: impl FnOnce() -> T,
) -> Option<T> {
    let stop = AtomicBool::new(false);

    std::thread::scope(|scope| {
        let builder = std::thread::Builder::new()
            .name("afe-feed".into())
            .stack_size(FEED_STACK_BYTES);
        let feeder =
            with_external_stacks(|| builder.spawn_scoped(scope, || feed(microphones, afe, &stop)));

        let done = match feeder {
            Ok(_) => Some(work()),
            Err(error) => {
                log::error!("cannot start the microphone thread: {error}");
                None
            }
        };

        stop.store(true, Ordering::Relaxed);

        done
    })
}

/// Feeds microphone audio to the front end until told to stop.
fn feed(microphones: &mut Microphones<'_>, afe: &Afe, stop: &AtomicBool) {
    let mut block = vec![0; afe.feed_len()];

    while !stop.load(Ordering::Relaxed) {
        match microphones.read(&mut block) {
            Ok(()) => afe.feed(&block),
            Err(error) => {
                log::error!("microphone read failed: {error}");
                return;
            }
        }
    }
}

/// Runs the recognizer on the audio of the front end until it has a verdict.
fn recognize(afe: &Afe, recognizer: &mut Recognizer, phrases: &[Phrase<'_>]) -> Heard {
    let mut last_heard = String::new();
    let mut failures = 0;

    loop {
        let outcome = afe.fetch_with(|block| {
            // The start of the utterance, which the voice activity detection held back.
            if !block.samples.is_empty() {
                for chunk in block.speech_onset.chunks_exact(block.samples.len()) {
                    let outcome = recognizer.detect(chunk);

                    if !matches!(outcome, Outcome::Listening(_)) {
                        return outcome;
                    }
                }
            }

            recognizer.detect(block.samples)
        });

        match outcome {
            None => {
                failures += 1;

                if failures >= MAX_FETCH_FAILURES {
                    log::error!("the audio front end delivers no audio");
                    return Heard::Nothing(last_heard);
                }
            }
            Some(Outcome::Listening(heard)) => {
                failures = 0;

                if let Some(heard) = heard {
                    last_heard = heard;
                }
            }
            Some(Outcome::Recognized {
                index,
                transcript,
                confidence,
            }) => {
                return heard(index, transcript, Some(confidence));
            }
            Some(Outcome::TimedOut(raw)) => {
                if last_heard.is_empty() {
                    last_heard = raw;
                }

                return match best_match(&last_heard, phrases) {
                    Some(index) => heard(index, last_heard, None),
                    None => Heard::Nothing(last_heard),
                };
            }
        }
    }
}

/// Turns the index of a recognizer phrase into what was heard.
fn heard(phrase: usize, transcript: String, confidence: Option<f32>) -> Heard {
    match phrase.checked_sub(ABORT_PHRASES.len()) {
        Some(index) => Heard::Command {
            index,
            transcript,
            confidence,
        },
        None => Heard::Abort,
    }
}
