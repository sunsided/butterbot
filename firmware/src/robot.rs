//! The behaviour of the robot: what it does when idle, when spoken to, and when told to do
//! something.
//!
//! One thread owns the behaviour. It waits for what happens (a command from the controller,
//! a voice command) and answers with a routine, which may block while the robot speaks.
//!
//! ```mermaid
//! stateDiagram-v2
//!     [*] --> Idle
//!     Idle --> Listening: Listen command
//!     Listening --> Idle: nothing understood, or called off
//!     Listening --> Idle: command understood, routine done
//!     Idle --> Idle: poke or scenario command, routine done
//! ```
//!
//! Not ported yet: the routines the robot starts by itself, most scenarios, remote control
//! from here, and the power button.

use crate::audio::{Audio, Sound};
use crate::link::{Event, Link};
use crate::voice::microphones::Microphones;
use crate::voice::{Heard, Listener};
use butterbot_behaviour::listen::{Phase, intro};
use butterbot_behaviour::poke::Pokes;
use butterbot_phrases::{Phrase, Picker, RANDOM_MAX};
use butterbot_protocol::{Action, Command, Idle, Message, Scenario};
use butterbot_voice::activations::ACTIVATIONS;
use esp_idf_svc::sys;
use std::io;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

/// Longest time the robot waits for its own sounds to end.
const SOUND_TIMEOUT: Duration = Duration::from_secs(30);

/// How often the behaviour looks for what the voice thread heard while nothing else happens.
const POLL: Duration = Duration::from_millis(100);

/// Stack of the thread that listens for voice commands, in bytes.
const VOICE_STACK_BYTES: usize = 8 * 1024;

/// A random number from 0 to [`RANDOM_MAX`], from the hardware generator.
fn random() -> u32 {
    // SAFETY: the call has no preconditions.
    let number = unsafe { sys::esp_random() };

    number & RANDOM_MAX
}

/// The thread that listens for voice commands, seen from the behaviour.
struct Voice {
    /// Asks the thread to listen for one command.
    requests: Sender<()>,
    /// What the thread heard, one answer per request.
    heard: Receiver<Heard>,
    /// Whether a request is out and its answer has not come yet.
    busy: bool,
}

impl Voice {
    /// Starts the thread. It loads the speech models and the commands, which takes a few
    /// seconds, and then serves requests.
    fn start(microphones: Microphones<'static>) -> io::Result<Self> {
        let (requests, wanted) = channel::<()>();
        let (answers, heard) = channel();

        thread::Builder::new()
            .name("voice".into())
            .stack_size(VOICE_STACK_BYTES)
            .spawn(move || {
                let commands = ACTIVATIONS
                    .iter()
                    .map(|activation| (activation.text, activation.phrase()));
                let listener = Listener::new(microphones)
                    .and_then(|mut listener| listener.set_commands(commands).map(|_| listener));

                let mut listener = match listener {
                    Ok(listener) => listener,
                    Err(error) => {
                        log::error!("no voice commands: {error}");
                        return;
                    }
                };

                log::info!("voice commands ready");

                while wanted.recv().is_ok() {
                    if answers.send(listener.listen()).is_err() {
                        break;
                    }
                }
            })?;

        Ok(Self {
            requests,
            heard,
            busy: false,
        })
    }
}

/// What the robot is doing between routines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Waiting for something to happen.
    Idle,
    /// Listening for a voice command.
    Listening,
}

/// The robot and what its routines work with.
pub struct Robot {
    /// The link to the controller.
    link: Arc<Link>,
    /// What comes over the link.
    events: Receiver<Event>,
    /// The speaker.
    audio: Audio,
    /// The thread that listens for voice commands.
    voice: Voice,
    /// Chooses the wordings of what the robot says.
    picker: Picker,
    /// The pokes in a row.
    pokes: Pokes,
    /// When the robot started.
    started: Instant,
    /// What the robot is doing.
    state: State,
}

impl Robot {
    /// Puts the robot together and starts the thread for voice commands.
    ///
    /// # Errors
    ///
    /// Fails if that thread cannot be created.
    pub fn new(
        link: Arc<Link>,
        events: Receiver<Event>,
        audio: Audio,
        microphones: Microphones<'static>,
    ) -> io::Result<Self> {
        Ok(Self {
            link,
            events,
            audio,
            voice: Voice::start(microphones)?,
            picker: Picker::new(),
            pokes: Pokes::new(),
            started: Instant::now(),
            state: State::Idle,
        })
    }

    /// Runs the behaviour until the link is gone, which does not happen in practice.
    pub fn run(&mut self) {
        loop {
            match self.events.recv_timeout(POLL) {
                Ok(event) => self.on_event(&event),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }

            if let Ok(heard) = self.voice.heard.try_recv() {
                self.voice.busy = false;
                self.on_heard(&heard);
            }
        }
    }

    /// Tells the controller something. A controller that is not there misses it.
    fn tell(&self, action: Action, payload: &[u8]) {
        let message = Message {
            action,
            payload: payload.to_vec(),
        };

        if let Err(error) = self.link.send(&message) {
            log::info!("controller not told {action:?}: {error}");
        }
    }

    /// Plays sounds and waits until they are over.
    fn play(&self, sounds: impl IntoIterator<Item = Sound>) {
        self.audio.play(sounds);

        if !self.audio.wait_end(SOUND_TIMEOUT) {
            log::warn!("the sounds did not end in time");
        }
    }

    /// Picks a wording of a phrase. `None` if the phrase has none to pick.
    fn wording(&mut self, phrase: Phrase) -> Option<(u8, &'static str)> {
        let number = self.picker.pick(phrase, random())?;

        Some((u8::try_from(number).ok()?, phrase.outputs()[number].spoken))
    }

    /// Speaks a wording of a phrase and waits until it is said.
    fn say(&mut self, phrase: Phrase) {
        if let Some((_, text)) = self.wording(phrase) {
            self.play([Sound::Speech(text.into())]);
        }
    }

    /// Goes back to idle after a routine. Pokes that came while the routine ran are stale
    /// and dropped, as in the C++ firmware; everything else still counts.
    fn become_idle(&mut self) {
        self.state = State::Idle;

        let waiting: Vec<Event> = self.events.try_iter().collect();

        self.tell(Action::Idle(Idle::None), &[]);

        for event in waiting
            .iter()
            .filter(|event| !matches!(event, Event::Command(Command::Poke)))
        {
            self.on_event(event);
        }
    }

    /// Handles what came over the link.
    fn on_event(&mut self, event: &Event) {
        match (self.state, event) {
            (State::Idle, Event::Command(Command::Poke)) => self.poke(),
            (State::Idle, Event::Command(Command::Listen)) => self.listen(),
            (State::Idle, Event::Command(Command::Scenario(scenario, detail))) => {
                self.scenario(*scenario, *detail);
                self.become_idle();
            }
            (State::Listening, Event::Command(Command::Listen | Command::ShutUp)) => {
                self.call_off();
            }
            // Never the bytes of the phone: they can carry the text of notifications.
            (_, Event::PhoneData(bytes)) => {
                log::info!("link: {} bytes from the phone", bytes.len());
            }
            (state, other) => log::info!("{state:?}, not handled: {other:?}"),
        }
    }

    /// Answers a poke: tells the controller how annoyed the robot is and says so.
    fn poke(&mut self) {
        let now = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let level = self.pokes.poke(now);

        if let Some((number, text)) = self.wording(level.phrase()) {
            log::info!("poke: {level:?}, wording {number}");

            self.tell(Action::Idle(Idle::Poke), &level.message(number));
            self.play([Sound::Speech(text.into())]);
        }

        self.become_idle();
    }

    /// Starts to listen for a voice command: plays the intro and asks the voice thread.
    fn listen(&mut self) {
        if self.voice.busy {
            // shortcut: listening that was called off runs on until its own time-out;
            // interrupt the recognizer instead once that annoys.
            log::warn!("still listening from before; not listening again yet");
            return;
        }

        let intro = intro(random);
        let effects = intro
            .effects
            .into_iter()
            .map(|file| Sound::Clip(file.into()));

        self.audio
            .play(effects.chain([Sound::Speech(intro.prompt.into())]));
        self.tell(Action::Listen, &Phase::Listening.message());

        if !self.audio.wait_end(SOUND_TIMEOUT) {
            log::warn!("the intro did not end in time");
        }

        if self.voice.requests.send(()).is_ok() {
            log::info!("listening");
            self.voice.busy = true;
            self.state = State::Listening;
        } else {
            log::error!("no voice commands");
            self.become_idle();
        }
    }

    /// Calls listening off, because the controller said so.
    fn call_off(&mut self) {
        log::info!("listening called off");
        self.audio.stop();
        self.tell(Action::Listen, &Phase::Aborted.message());
        self.say(Phrase::ListenAbort);
        self.become_idle();
    }

    /// Handles what the voice thread heard.
    fn on_heard(&mut self, heard: &Heard) {
        if self.state != State::Listening {
            // Listening was called off meanwhile.
            return;
        }

        match heard {
            Heard::Command { index, .. } => {
                let Some(command) = ACTIVATIONS.get(*index) else {
                    log::error!("voice command {index} is not in the list");
                    self.become_idle();
                    return;
                };

                log::info!("heard: {}", command.text);
                self.scenario(command.scenario, command.data);
            }
            Heard::Abort => {
                log::info!("heard: never mind");
                self.tell(Action::Listen, &Phase::Aborted.message());
                self.say(Phrase::ListenAbort);
            }
            Heard::Nothing(_) => {
                log::info!("heard: nothing understood");
                self.tell(Action::Listen, &Phase::NotUnderstood.message());
                self.say(Phrase::ListeningTimeout);
            }
        }

        self.become_idle();
    }

    /// Runs the routine of a scenario, to its end.
    fn scenario(&mut self, scenario: Scenario, detail: u8) {
        let phrase = match scenario {
            Scenario::Joke => Phrase::Joke,
            Scenario::Fact => Phrase::Fact,
            Scenario::PassTheButter => Phrase::PassTheButter,
            Scenario::YouPassButter => Phrase::YouPassButter,
            Scenario::Profanity => Phrase::Profanity,
            other => {
                log::warn!("scenario {other:?} (detail {detail}) is not ported yet");
                return;
            }
        };

        // These routines all work alike: tell the controller which wording, and speak it.
        if let Some((number, text)) = self.wording(phrase) {
            log::info!("{scenario:?}: wording {number}");

            self.tell(Action::Scenario(scenario), &[number]);
            self.play([Sound::Speech(text.into())]);
        }
    }
}
