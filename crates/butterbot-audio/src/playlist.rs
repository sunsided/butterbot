//! The queue of sounds waiting to be played, with the rules of the C++ firmware.
//!
//! Free of hardware and threads: the playback service of the firmware keeps a [`Playlist`]
//! behind a lock, callers change it, and the playing thread takes sounds from it.

use std::collections::VecDeque;

/// Sounds to play, in order, and whether one is playing.
///
/// Every change that makes the current sound obsolete starts a new *generation*. The
/// playing thread remembers the generation its sound came from and stops the sound when
/// [`Self::generation`] has moved on.
#[derive(Debug)]
pub struct Playlist<S> {
    /// Sounds that wait for their turn.
    waiting: VecDeque<S>,
    /// Whether a sound was handed out by [`Self::take_next`] and no end was reported since.
    playing: bool,
    /// Counts [`Self::play`] and [`Self::stop`] calls.
    generation: u64,
}

impl<S> Playlist<S> {
    /// Creates an empty playlist.
    #[must_use]
    pub fn new() -> Self {
        Self {
            waiting: VecDeque::new(),
            playing: false,
            generation: 0,
        }
    }

    /// Plays the sounds now: drops everything that waits and makes the current sound
    /// obsolete. Does nothing without sounds.
    pub fn play(&mut self, sounds: impl IntoIterator<Item = S>) {
        let mut sounds = sounds.into_iter().peekable();

        if sounds.peek().is_none() {
            return;
        }

        self.stop();
        self.waiting.extend(sounds);
    }

    /// Plays the sounds after everything that plays or waits already.
    pub fn enqueue(&mut self, sounds: impl IntoIterator<Item = S>) {
        self.waiting.extend(sounds);
    }

    /// Drops everything that waits and makes the current sound obsolete.
    pub fn stop(&mut self) {
        self.waiting.clear();
        self.generation += 1;
    }

    /// Takes the next sound to play, with the generation it belongs to.
    ///
    /// `None` means there is nothing left; the playlist then counts as not playing.
    pub fn take_next(&mut self) -> Option<(S, u64)> {
        let sound = self.waiting.pop_front();
        self.playing = sound.is_some();

        sound.map(|sound| (sound, self.generation))
    }

    /// The current generation; see the type description.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether a sound is playing or waiting.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.playing || !self.waiting.is_empty()
    }

    /// Whether no sound is waiting. A sound may still be playing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }
}

impl<S> Default for Playlist<S> {
    fn default() -> Self {
        Self::new()
    }
}
