//! The red status light on the head of the robot.
//!
//! A thread of its own switches the light, so that it keeps flashing while the behaviour
//! is busy with a routine. It shares the I/O expander with the amplifier of the speaker.

use crate::audio::Audio;
use crate::base::BusDevice;
use crate::threads::with_external_stacks;
use butterbot_behaviour::light::Pattern;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use tca9555_ng::Tca9555;

/// The I/O expander, shared between the threads that switch its pins. One lock around each
/// change: the driver reads the pins and writes them back, which must not interleave.
pub type SharedExpander = Arc<Mutex<Tca9555<BusDevice>>>;

/// The pin of the expander that lights the status light when high (`EXP_PIN_LED`).
pub const EXPANDER_LED: u16 = 1 << 0;

/// How often the thread looks whether the light has to change.
const TICK: Duration = Duration::from_millis(10);

/// Stack of the thread, in bytes.
const STACK_BYTES: usize = 3 * 1024;

/// Handle to the status light.
pub struct Light {
    /// Whether the robot listens for a voice command.
    listening: Arc<AtomicBool>,
}

impl Light {
    /// Starts the thread of the light. The expander pin must be an output already.
    ///
    /// # Errors
    ///
    /// Fails if the thread cannot be created.
    pub fn start(expander: SharedExpander, audio: Audio) -> io::Result<Self> {
        let listening = Arc::new(AtomicBool::new(false));
        let for_thread = Arc::clone(&listening);
        let builder = thread::Builder::new()
            .name("light".into())
            .stack_size(STACK_BYTES);

        with_external_stacks(|| builder.spawn(move || run(&expander, &audio, &for_thread)))?;

        Ok(Self { listening })
    }

    /// Tells the light whether the robot listens for a voice command.
    pub fn set_listening(&self, listening: bool) {
        self.listening.store(listening, Ordering::Relaxed);
    }
}

/// Switches the light for as long as the robot runs.
fn run(expander: &Mutex<Tca9555<BusDevice>>, audio: &Audio, listening: &AtomicBool) -> ! {
    let mut pattern = Pattern::Idle;
    let mut since = Instant::now();
    let mut lit = None;

    loop {
        let wanted = Pattern::of(listening.load(Ordering::Relaxed), audio.is_playing());

        if wanted != pattern {
            pattern = wanted;
            since = Instant::now();
        }

        let elapsed_ms = u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX);
        let now_lit = pattern.is_lit(elapsed_ms);

        if lit != Some(now_lit) {
            let mut expander = expander.lock().unwrap_or_else(PoisonError::into_inner);
            let switched = if now_lit {
                expander.set_high(EXPANDER_LED)
            } else {
                expander.set_low(EXPANDER_LED)
            };

            // A failed switch is tried again at the next tick.
            if switched.is_ok() {
                lit = Some(now_lit);
            }
        }

        thread::sleep(TICK);
    }
}
