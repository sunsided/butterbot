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
//!     Idle --> Driving: EnterRc, network joined
//!     Listening --> Driving: EnterRc, network joined
//!     Driving --> Idle: ExitRc, controller or network lost
//! ```
//!
//! As in the C++ firmware, the motors hold the last joystick position until the next one
//! comes; they stop when remote control ends, or when the controller or its network is
//! lost.
//!
//! Not ported yet: the routines the robot starts by itself, most scenarios, and switching
//! off with the power button.

use crate::alarm::Alarm;
use crate::audio::{Audio, Sound};
use crate::base::{Base, BusDevice};
use crate::battery;
use crate::faces;
use crate::feed::{Feed, SharedCamera};
use crate::infrared;
use crate::light::Light;
use crate::link::{Channel, Event, Link};
use crate::module_lights::ModuleLights;
use crate::modules::{self, SharedModuleBus};
use crate::motion::{BottomSensor, Ground};
use crate::objects;
use crate::power;
use crate::remotes::Remotes;
use crate::settings::Store;
use crate::station::Station;
use crate::voice::microphones::Microphones;
use crate::voice::{Heard, Listener};
use bm8563::{Bm8563, DateTime};
use butterbot_behaviour::alarm;
use butterbot_behaviour::battery::{Charge, Level, Remark, ShutdownReason, status_message};
use butterbot_behaviour::button::{Action as ButtonAction, Button};
use butterbot_behaviour::climate::{self, Reading, Scale};
use butterbot_behaviour::clock;
use butterbot_behaviour::dance::{self, Choreography};
use butterbot_behaviour::dice;
use butterbot_behaviour::drive::{self, Move, Refusal};
use butterbot_behaviour::gas;
use butterbot_behaviour::idle;
use butterbot_behaviour::infrared::{Command as RemoteCommand, process, too_similar};
use butterbot_behaviour::lights::Lights;
use butterbot_behaviour::listen::{Phase, intro};
use butterbot_behaviour::module;
use butterbot_behaviour::motion::{Motion, Pose};
use butterbot_behaviour::poke::Pokes;
use butterbot_behaviour::seek::{self, Summon};
use butterbot_behaviour::settings;
use butterbot_phone::reading::{self, Step};
use butterbot_phone::{Effect, MediaState, Phone, Request as PhoneRequest};
use butterbot_phrases::{Phrase, Picker, RANDOM_MAX, fill};
use butterbot_protocol::{
    Action, ActivityMode, BottomSensorMode, Command, Drive, Idle, Message, Network, Rc, Scenario,
    Settings,
};
use butterbot_vision::face::largest;
use butterbot_vision::object::Class;
use butterbot_voice::activations::ACTIVATIONS;
use butterbot_voice::fuzzy::{DEFAULT_THRESHOLD, Phrase as FuzzyPhrase};
use butterbot_voice::phones;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::delay::TickType;
use esp_idf_svc::hal::gpio::{Input, PinDriver};
use esp_idf_svc::hal::modem::WifiModem;
use esp_idf_svc::sys;
use sc7a20::Sc7a20;
use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// How long a module has to answer on I²C.
const MODULE_TIMEOUT: Duration = Duration::from_millis(50);

/// Longest time the robot waits for its own sounds to end.
const SOUND_TIMEOUT: Duration = Duration::from_secs(30);

/// How often the behaviour looks at the power button and for what the voice thread heard
/// while nothing else happens.
const POLL: Duration = Duration::from_millis(20);

/// Highest motor speed in remote control, of 100: a limit of this port, for the desk.
const SPEED_LIMIT: i8 = 60;

/// The sounds one of which the robot plays in remote control when the controller asks.
const RC_SOUNDS: [&str; 21] = [
    "/spiffs/listen/lasers1/phaseJump1.aac",
    "/spiffs/listen/lasers1/phaseJump2.aac",
    "/spiffs/listen/lasers1/phaseJump3.aac",
    "/spiffs/listen/lasers1/phaseJump4.aac",
    "/spiffs/listen/lasers1/phaseJump5.aac",
    "/spiffs/listen/lasers1/phaserDown1.aac",
    "/spiffs/listen/lasers1/phaserDown2.aac",
    "/spiffs/listen/lasers1/phaserDown3.aac",
    "/spiffs/listen/lasers2/laser1.aac",
    "/spiffs/listen/lasers2/laser2.aac",
    "/spiffs/listen/lasers2/laser3.aac",
    "/spiffs/listen/lasers2/laser4.aac",
    "/spiffs/listen/lasers2/laser5.aac",
    "/spiffs/listen/lasers2/laser6.aac",
    "/spiffs/listen/lasers2/laser7.aac",
    "/spiffs/listen/lasers2/laser8.aac",
    "/spiffs/listen/lasers2/laser9.aac",
    "/spiffs/listen/robot/robot_1.aac",
    "/spiffs/listen/robot/robot_2.aac",
    "/spiffs/listen/robot/robot_3.aac",
    "/spiffs/listen/robot/robot_4.aac",
];

/// How many of [`RC_SOUNDS`], from the start, the robot chooses from when it may speak
/// again.
const UNMUTE_SOUNDS: usize = 8;

/// Free internal RAM in bytes.
fn free_internal() -> usize {
    // SAFETY: the call has no preconditions.
    unsafe { sys::heap_caps_get_free_size(sys::MALLOC_CAP_INTERNAL) }
}

/// Scales a motor speed of the C++ firmware down so that its full speed becomes
/// [`SPEED_LIMIT`]. Both motors keep their ratio, and with it the curve the robot drives.
fn scale(speed: i8) -> i8 {
    let scaled = i16::from(speed) * i16::from(SPEED_LIMIT) / 100;

    i8::try_from(scaled).unwrap_or(0)
}

/// How long the robot waits for the distance sensors to report before it drives.
const SENSORS_WITHIN: Duration = Duration::from_millis(500);

/// How often the robot looks at the sensors while it drives on its own.
const DRIVE_CHECK_EVERY: Duration = Duration::from_millis(20);

/// How long the robot waits for a question to start.
const SPEECH_START: Duration = Duration::from_secs(4);

/// The longest question the robot listens to.
const SPEECH_LONGEST: Duration = Duration::from_secs(30);

/// The pause between asking for a question and listening for it.
const QUESTION_PAUSE: Duration = Duration::from_millis(800);

/// How long the robot looks for a face before it gives up.
const FACE_SEARCH: Duration = Duration::from_secs(8);

/// The file with the face the robot knows.
const FACES_FILE: &core::ffi::CStr = c"/spiffs/face.db";

/// What the robot tells the controller about a search for a face (`FaceDetectData::State`
/// of the C++ firmware).
#[derive(Debug, Clone, Copy)]
#[repr(u8)]
enum FaceState {
    /// The robot looks for a face.
    Scanning,
    /// It sees its owner.
    Recognized,
    /// It sees somebody else.
    NotRecognized,
    /// It sees nobody.
    NoFaceFound,
    /// It has an owner already.
    AlreadySaved,
    /// It has a new owner.
    NewOwner,
}

/// What a search for a face is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FaceSearch {
    /// Say who is there.
    Recognize,
    /// Take the face as the owner's.
    Learn,
}

/// Stack of the thread that listens for voice commands, in bytes.
const VOICE_STACK_BYTES: usize = 8 * 1024;

/// A random number from 0 to [`RANDOM_MAX`], from the hardware generator.
fn random() -> u32 {
    // SAFETY: the call has no preconditions.
    let number = unsafe { sys::esp_random() };

    number & RANDOM_MAX
}

/// The payload of a message about objects the robot sees (`WhatsThisData` and
/// `ObserveData` of the C++ firmware): the phrase, its wording, how many objects, and the
/// first two.
fn objects_message(phrase: Phrase, wording: u8, seen: &[Class]) -> [u8; 6] {
    let class = |at: usize| seen.get(at).map_or(0, |&class| class as u8);
    let [low, high] = (phrase as u16).to_le_bytes();
    let count = u8::try_from(seen.len()).unwrap_or(u8::MAX);

    [low, high, wording, count, class(0), class(1)]
}

/// What the behaviour asks of the voice thread.
enum Request {
    /// Listen for one voice command.
    Command,
    /// Wait for somebody to say something, whatever it is.
    Speech,
    /// Listen for one of these words in place of the voice commands.
    Words(Words),
    /// Listen for one of these words, again and again, until one is heard or the flag
    /// is set.
    Until(Words, Arc<AtomicBool>),
}

/// Words to listen for: what to say, and how the recognizer knows it.
type Words = Vec<(&'static str, FuzzyPhrase<'static>)>;

/// The pause between two names when the robot lists its remote commands.
const BETWEEN_REMOTE_NAMES: Duration = Duration::from_millis(200);

/// How sure the recognizer has to be of the name of a remote command.
const REMOTE_NAME_THRESHOLD: f32 = 0.35;

/// How long the robot waits for the signal of a remote control.
const REMOTE_SCAN: Duration = Duration::from_secs(6);

/// The voice commands as words to listen for.
fn commands() -> Words {
    ACTIVATIONS
        .iter()
        .map(|activation| (activation.text, activation.phrase()))
        .collect()
}

/// Listens for one of `words`, then puts the voice commands back. With `over`, it
/// listens again and again until it hears one of the words or the flag is set.
fn hear_word(listener: &mut Listener<'_>, words: Words, over: Option<&AtomicBool>) -> Heard {
    let started = Instant::now();
    let heard = match listener.set_commands(words) {
        Ok(unusable) => {
            if unusable > 0 {
                log::warn!("the recognizer cannot use {unusable} of the words");
            }

            log::info!("words loaded in {:?}", started.elapsed());

            loop {
                let heard = listener.listen();
                let again = over.is_some_and(|over| !over.load(Ordering::Relaxed));

                if matches!(heard, Heard::Command { .. }) || !again {
                    break heard;
                }
            }
        }
        Err(error) => {
            log::error!("cannot listen for other words: {error}");
            Heard::Nothing(String::new())
        }
    };

    if let Err(error) = listener.set_commands(commands()) {
        log::error!("cannot put the voice commands back: {error}");
    }

    heard
}

/// What the voice thread answers.
enum Answer {
    /// What it heard when it listened for a command.
    Command(Heard),
    /// Whether somebody said something.
    Speech(bool),
}

/// The thread that listens for voice commands, seen from the behaviour.
struct Voice {
    /// Asks the thread to listen.
    requests: Sender<Request>,
    /// What the thread heard, one answer per request.
    heard: Receiver<Answer>,
    /// Whether a request is out and its answer has not come yet.
    busy: bool,
}

impl Voice {
    /// Starts the thread. It loads the speech models and the commands, which takes a few
    /// seconds, and then serves requests.
    fn start(microphones: Microphones<'static>) -> io::Result<Self> {
        let (requests, wanted) = channel::<Request>();
        let (answers, heard) = channel();

        let builder = thread::Builder::new()
            .name("voice".into())
            .stack_size(VOICE_STACK_BYTES);

        // Internal stack: loading the speech models maps flash, which freezes the cache and
        // with it external RAM.
        builder.spawn(move || {
            let listener = Listener::new(microphones)
                .and_then(|mut listener| listener.set_commands(commands()).map(|_| listener));

            let mut listener = match listener {
                Ok(listener) => listener,
                Err(error) => {
                    log::error!("no voice commands: {error}");
                    return;
                }
            };

            log::info!("voice commands ready");

            while let Ok(request) = wanted.recv() {
                let answer = match request {
                    Request::Command => Answer::Command(listener.listen()),
                    Request::Speech => {
                        Answer::Speech(listener.hear_speech(SPEECH_START, SPEECH_LONGEST))
                    }
                    Request::Words(words) => Answer::Command(hear_word(&mut listener, words, None)),
                    Request::Until(words, over) => {
                        Answer::Command(hear_word(&mut listener, words, Some(&over)))
                    }
                };

                if answers.send(answer).is_err() {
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
    /// Driven by the controller.
    Driving,
}

/// What remote control needs while it runs. Dropping it stops the camera feed and Wi-Fi.
struct Remote {
    /// The camera feed to the controller; `None` without a camera. Declared first: it
    /// stops before the network goes.
    _feed: Option<Feed>,
    /// The Wi-Fi network of the controller.
    station: Station,
}

/// The parts of the robot the behaviour works with.
pub struct Parts {
    /// The link to the controller.
    pub link: Arc<Link>,
    /// What comes over the link.
    pub events: Receiver<Event>,
    /// The speaker.
    pub audio: Audio,
    /// The status light.
    pub light: Light,
    /// The clock.
    pub clock: Bm8563<BusDevice>,
    /// Modules that are plugged in or taken off.
    pub modules: Receiver<modules::Event>,
    /// The alarm module.
    pub alarm: Alarm,
    /// What the armed alarm module sees: motion, or its end.
    pub intrusions: Receiver<bool>,
    /// What the distance sensors see, kept up to date by the motion thread.
    pub ground: Ground,
    /// The accelerometer, to tell whether the robot stands upright before it drives.
    pub accelerometer: Sc7a20<BusDevice>,
    /// The learned remote-control commands.
    pub remotes: Remotes,
    /// The sensor of the gas module.
    pub gas: battery::GasSensor,
    /// What changes about the battery.
    pub battery: Receiver<battery::Event>,
    /// What happens to the robot off the ground.
    pub motions: Receiver<Motion>,
    /// How the sensor under the robot is used; shared with the thread behind `motions`.
    pub bottom_sensor: BottomSensor,
    /// The stored settings.
    pub settings: Store,
    /// The lights of the LED module.
    pub module_lights: ModuleLights,
    /// The I²C bus of the module connector.
    pub module_bus: SharedModuleBus,
    /// The gain of the speaker while the robot is not muted.
    pub gain: f32,
    /// The microphones.
    pub microphones: Microphones<'static>,
    /// The motors.
    pub base: Base,
    /// The camera; `None` if it did not start.
    pub camera: Option<SharedCamera>,
    /// The power button; high while pressed.
    pub button: PinDriver<'static, Input>,
    /// The event loop of the system, for Wi-Fi.
    pub system_events: EspSystemEventLoop,
}

/// What the robot knows about the battery.
struct Power {
    /// How full the battery is, once it is known.
    level: Option<Level>,
    /// Whether the charger is connected.
    charge: Charge,
    /// Whether the robot warned about the low battery since it was last charged.
    low_reported: bool,
    /// What the robot has to say about the battery as soon as it is idle.
    remark: Option<Remark>,
}

/// The robot and what its routines work with.
pub struct Robot {
    /// The link to the controller.
    link: Arc<Link>,
    /// What comes over the link.
    events: Receiver<Event>,
    /// The speaker.
    audio: Audio,
    /// The status light.
    light: Light,
    /// The clock.
    clock: Bm8563<BusDevice>,
    /// Modules that are plugged in or taken off.
    modules: Receiver<modules::Event>,
    /// The alarm module.
    alarm: Alarm,
    /// What the armed alarm module sees: motion, or its end.
    intrusions: Receiver<bool>,
    /// Whether the robot last called out an intruder.
    intruder: bool,
    /// What the distance sensors see, kept up to date by the motion thread.
    ground: Ground,
    /// The accelerometer, to tell whether the robot stands upright before it drives.
    accelerometer: Sc7a20<BusDevice>,
    /// The learned remote-control commands.
    remotes: Remotes,
    /// What the app on the phone told: notifications and what plays.
    phone: Phone,
    /// The sensor of the gas module.
    gas: battery::GasSensor,
    /// When a gas module plugged in for the first time counts as set up.
    gas_ready_at: Option<Instant>,
    /// What changes about the battery.
    battery: Receiver<battery::Event>,
    /// What the robot knows about the battery.
    power: Power,
    /// What happens to the robot off the ground.
    motions: Receiver<Motion>,
    /// How the sensor under the robot is used; shared with the thread behind `motions`.
    bottom_sensor: BottomSensor,
    /// The stored settings.
    settings: Store,
    /// When the robot next does something on its own, if ever.
    next_routine: Option<Instant>,
    /// The lights of the LED module.
    module_lights: ModuleLights,
    /// The I²C bus of the module connector.
    module_bus: SharedModuleBus,
    /// The module that is plugged in, if it is one the robot knows.
    plugged: Option<module::Kind>,
    /// The gain of the speaker while the robot is not muted.
    gain: f32,
    /// Whether the controller told the robot to be quiet.
    muted: bool,
    /// The motors.
    base: Base,
    /// The camera; `None` if it did not start.
    camera: Option<SharedCamera>,
    /// The power button; high while pressed.
    button_pin: PinDriver<'static, Input>,
    /// The power button from reading to reading.
    button: Button,
    /// The event loop of the system, for Wi-Fi.
    system_events: EspSystemEventLoop,
    /// Remote control, while it runs.
    remote: Option<Remote>,
    /// The motor speeds commanded last, for the log.
    speeds: (i8, i8),
    /// Whether the next release of the power button belongs to a press that was used up.
    release_used: bool,
    /// What came over the link while a routine ran and still counts, oldest first.
    pending: VecDeque<Event>,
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
    pub fn new(parts: Parts) -> io::Result<Self> {
        Ok(Self {
            link: parts.link,
            events: parts.events,
            audio: parts.audio,
            light: parts.light,
            clock: parts.clock,
            modules: parts.modules,
            alarm: parts.alarm,
            intrusions: parts.intrusions,
            intruder: false,
            ground: parts.ground,
            accelerometer: parts.accelerometer,
            remotes: parts.remotes,
            phone: Phone::default(),
            gas: parts.gas,
            gas_ready_at: None,
            battery: parts.battery,
            power: Power {
                level: None,
                charge: Charge::Unplugged,
                low_reported: false,
                remark: None,
            },
            motions: parts.motions,
            bottom_sensor: parts.bottom_sensor,
            settings: parts.settings,
            next_routine: None,
            module_lights: parts.module_lights,
            module_bus: parts.module_bus,
            plugged: None,
            gain: parts.gain,
            muted: false,
            base: parts.base,
            camera: parts.camera,
            button_pin: parts.button,
            button: Button::new(),
            system_events: parts.system_events,
            remote: None,
            speeds: (0, 0),
            release_used: false,
            pending: VecDeque::new(),
            voice: Voice::start(parts.microphones)?,
            picker: Picker::new(),
            pokes: Pokes::new(),
            started: Instant::now(),
            state: State::Idle,
        })
    }

    /// Milliseconds since the robot started.
    fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Runs the behaviour until the link is gone, which does not happen in practice.
    pub fn run(&mut self) {
        self.schedule_routine();

        loop {
            if let Some(event) = self.pending.pop_front() {
                self.on_event(&event);
            } else {
                match self.events.recv_timeout(POLL) {
                    Ok(event) => self.on_event(&event),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }

            if let Ok(answer) = self.voice.heard.try_recv() {
                self.voice.busy = false;

                if let Answer::Command(heard) = answer {
                    self.on_heard(&heard);
                }
            }

            if let Some(action) = self.button.update(self.button_pin.is_high(), self.now_ms()) {
                self.on_button(action);
            }

            if self.state == State::Idle
                && let Ok(event) = self.modules.try_recv()
            {
                self.module_changed(event);
            }

            while let Ok(event) = self.battery.try_recv() {
                self.on_battery(event);
            }

            // TEMPORARY: say what the front sensor sees, to find out where it looks.
            {
                static LAST: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);
                let now = self.ground.surroundings().front_covered.map_or(2, u8::from);

                if self.state == State::Idle
                    && LAST.swap(now, std::sync::atomic::Ordering::Relaxed) != now
                    && now != 2
                {
                    log::warn!("TEMPORARY front sensor: {now}");
                    self.play([Sound::Speech(
                        if now == 1 { "front" } else { "clear" }.into(),
                    )]);
                }
            }

            if self.state == State::Idle && self.gas_ready_at.is_some_and(|at| Instant::now() >= at)
            {
                self.gas_set_up();
            }

            // Motion that came and went while the robot was busy is no news.
            if self.state == State::Idle
                && let Some(detected) = self.intrusions.try_iter().last()
                && detected != self.intruder
            {
                self.intruder(detected);
            }

            if self.state == State::Idle
                && let Some(remark) = self.power.remark.take()
            {
                self.battery_remark(remark);
            }

            if self.state == State::Idle
                && let Ok(motion) = self.motions.try_recv()
            {
                self.moved(motion);
            }

            if self.state == State::Idle && self.next_routine.is_some_and(|at| Instant::now() >= at)
            {
                self.own_routine();
            }

            let network_lost = self
                .remote
                .as_ref()
                .is_some_and(|remote| !remote.station.is_joined());

            if network_lost {
                log::warn!("network lost");
                self.stop_driving();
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

    /// Goes back to idle after a routine. Pokes and joystick positions that came while the
    /// routine ran are stale and dropped; everything else still counts and is handled next.
    fn become_idle(&mut self) {
        self.state = State::Idle;
        self.light.set_listening(false);

        let stale =
            |event: &Event| matches!(event, Event::Command(Command::Poke | Command::Drive(_)));
        let waiting: Vec<Event> = self
            .events
            .try_iter()
            .filter(|event| !stale(event))
            .collect();

        self.schedule_routine();

        // What happened to the robot while it was busy is stale as well.
        self.motions.try_iter().for_each(drop);
        self.pending.extend(waiting);
        self.tell(Action::Idle(Idle::None), &[]);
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
            (State::Idle, Event::Command(Command::Summon)) => {
                self.summon();
                self.become_idle();
            }
            (State::Listening, Event::Command(Command::Listen)) => self.call_off(),
            (State::Listening, Event::Command(Command::ShutUp)) => {
                self.toggle_mute();
                self.call_off();
            }
            (State::Idle | State::Driving, Event::Command(Command::ShutUp)) => self.toggle_mute(),
            (_, Event::Command(Command::Settings(wanted))) => self.on_settings(*wanted),
            (State::Driving, Event::Command(Command::RcSound)) => self.rc_sound(),
            (State::Idle | State::Listening, Event::Command(Command::EnterRc(network))) => {
                self.start_driving(network);
            }
            (State::Driving, Event::Command(Command::Drive(drive))) => self.drive(*drive),
            (State::Driving, Event::Command(Command::ExitRc)) => self.stop_driving(),
            (state, Event::Disconnected(Channel::Controller)) => {
                if state == State::Driving {
                    self.stop_driving();
                }

                // As the C++ firmware: without its controller the robot may speak again.
                if self.muted {
                    self.toggle_mute();
                }
            }
            (_, Event::Connected(Channel::Controller)) => {
                self.tell_battery();
                self.tell_mute();
            }
            // Never the bytes of the phone: they can carry the text of notifications.
            (_, Event::PhoneData(bytes)) => self.on_phone_data(bytes),
            (_, Event::Disconnected(Channel::Phone)) => {
                if self.phone.disconnect() {
                    self.phone_changed(false);
                }
            }
            (state, other) => log::info!("{state:?}, not handled: {other:?}"),
        }
    }

    /// Handles the power button.
    fn on_button(&mut self, action: ButtonAction) {
        match (self.state, action) {
            (State::Listening, ButtonAction::Pressed) => {
                self.release_used = true;
                self.call_off();
            }
            (_, ButtonAction::Pressed) => self.release_used = false,
            (State::Idle, ButtonAction::ShortPress) if !self.release_used => self.listen(),
            (_, ButtonAction::PowerOff) => self.shut_down(ShutdownReason::Command),
            _ => {}
        }
    }

    /// Tells the controller whether the robot is muted.
    fn tell_mute(&self) {
        self.tell(Action::Idle(Idle::ShutUp), &[u8::from(self.muted)]);
    }

    /// Mutes the robot, or lets it speak again, and tells the controller. Speaking again
    /// starts with a sound, unless the robot is busy.
    fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        self.audio
            .set_gain(if self.muted { 0.0 } else { self.gain });
        self.tell_mute();

        log::info!("muted: {}", self.muted);

        if !self.muted && self.state != State::Listening {
            let sound = RC_SOUNDS[random() as usize % UNMUTE_SOUNDS];

            self.audio.play([Sound::Clip(sound.into())]);
        }
    }

    /// Plays a sound because the controller asked for one, unless one plays already.
    fn rc_sound(&self) {
        if !self.audio.is_playing() {
            let sound = RC_SOUNDS[random() as usize % RC_SOUNDS.len()];

            self.audio.play([Sound::Clip(sound.into())]);
        }
    }

    /// Starts remote control: joins the network of the controller, starts the camera feed
    /// and tells the controller whether there is one.
    fn start_driving(&mut self, network: &Network) {
        // Listening that runs is left to its time-out; its answer is dropped.
        self.audio.stop();
        self.state = State::Idle;
        self.light.set_listening(false);

        log::info!("joining \"{}\"", String::from_utf8_lossy(network.ssid()));

        // SAFETY: the Wi-Fi part of the radio has one user at a time: the station of the
        // last remote control was dropped when that ended, and nothing else takes it.
        let modem = unsafe { WifiModem::steal() };

        let station =
            Station::new(modem, self.system_events.clone()).map_err(|error| error.to_string());
        let station = station.and_then(|mut station| match station.join(network) {
            Ok(address) => {
                log::info!("joined as {address}");
                Ok(station)
            }
            Err(error) => Err(error.to_string()),
        });

        let station = match station {
            Ok(station) => station,
            Err(error) => {
                log::error!("no remote control: {error}");
                self.become_idle();
                return;
            }
        };

        let feed = self.camera.as_ref().and_then(|camera| {
            Feed::start(Arc::clone(camera))
                .inspect_err(|error| log::error!("cannot start the camera feed: {error}"))
                .ok()
        });

        self.tell(Action::Rc(Rc::FeedStatus), &[u8::from(feed.is_some())]);
        self.remote = Some(Remote {
            _feed: feed,
            station,
        });
        self.state = State::Driving;

        log::info!(
            "remote control; {} bytes of internal RAM free",
            free_internal()
        );
    }

    /// Turns a joystick position into motor speeds.
    fn drive(&mut self, drive: Drive) {
        let (left, right) = drive.motor_speeds();
        let speeds = (scale(left), scale(right));

        if speeds != self.speeds {
            log::info!("{drive:?}: motors {speeds:?}");
            self.speeds = speeds;
        }

        self.base.set_speeds(speeds.0, speeds.1);
    }

    /// Ends remote control: stops the motors, the camera feed and Wi-Fi.
    fn stop_driving(&mut self) {
        self.base.stop();
        self.speeds = (0, 0);
        self.remote = None;

        log::info!(
            "remote control ended; {} bytes of internal RAM free",
            free_internal()
        );
        self.become_idle();
    }

    /// Answers a poke: tells the controller how annoyed the robot is and says so.
    fn poke(&mut self) {
        let level = self.pokes.poke(self.now_ms());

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

        // The names of the learned remote commands count as voice commands.
        let request = if self.remotes.names().next().is_some() {
            Request::Words(self.commands_and_remotes())
        } else {
            Request::Command
        };

        if self.voice.requests.send(request).is_ok() {
            log::info!("listening");
            self.light.set_listening(true);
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
        self.light.set_listening(false);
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

        self.light.set_listening(false);

        match heard {
            Heard::Command { index, .. } if *index >= ACTIVATIONS.len() => {
                self.replay_remote(*index - ACTIVATIONS.len());
            }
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

    /// Asks the voice thread for something and waits for the answer, with the light
    /// showing that the robot listens. Listening that still runs from before ends first.
    fn ask_voice(&mut self, request: Request) -> Option<Answer> {
        if self.voice.busy {
            self.voice.busy = self.voice.heard.recv().is_err();
        }

        self.voice.requests.send(request).ok()?;

        self.light.set_listening(true);
        let answer = self.voice.heard.recv().ok();
        self.light.set_listening(false);

        answer
    }

    /// Waits until somebody said something, and returns whether somebody did.
    fn hear_speech(&mut self) -> bool {
        matches!(self.ask_voice(Request::Speech), Some(Answer::Speech(true)))
    }

    /// Listens for one of the words and returns its meaning. Without one, the robot says
    /// why (called off, `silence` if it heard nothing, `unknown` if it heard something
    /// else) and `None` comes back.
    fn hear_one_of<T: Copy>(
        &mut self,
        words: &[dice::Word<T>],
        silence: Phrase,
        unknown: Phrase,
    ) -> Option<T> {
        let list = words.iter().map(|word| (word.text, word.phrase)).collect();

        let reason = match self.ask_voice(Request::Words(list)) {
            Some(Answer::Command(Heard::Command { index, .. })) => {
                return words.get(index).map(|word| word.meaning);
            }
            Some(Answer::Command(Heard::Abort)) => Phrase::ListenAbort,
            Some(Answer::Command(Heard::Nothing(heard))) if !heard.is_empty() => unknown,
            _ => silence,
        };

        log::info!("no word: {reason:?}");
        self.say(reason);

        None
    }

    /// Looks through the camera and returns the objects it names: none, one, or two. The
    /// model is loaded for the look only, because it takes a megabyte.
    fn look_for_objects(&self) -> Vec<Class> {
        let Some(camera) = &self.camera else {
            log::error!("no camera to look with");
            return Vec::new();
        };

        let mut detector = match objects::Detector::load() {
            Ok(detector) => detector,
            Err(error) => {
                log::error!("cannot look for objects: {error}");
                return Vec::new();
            }
        };

        let mut camera = camera.lock().unwrap_or_else(PoisonError::into_inner);

        // The first picture can be an old one that waited in the camera.
        drop(camera.capture());

        camera
            .capture()
            .map_or_else(Vec::new, |picture| detector.detect(&picture))
    }

    /// Says what is in front of the camera, and tells the controller.
    fn whats_this(&mut self) {
        let seen = self.look_for_objects();
        let phrase = match seen.len() {
            0 => Phrase::WhatsThisNone,
            1 => Phrase::WhatsThisOne,
            _ => Phrase::WhatsThisTwo,
        };

        log::info!("what is this: {seen:?}");

        let Some((number, text)) = self.wording(phrase) else {
            return;
        };

        // A wording for one object can name it twice.
        let first = seen.first().map_or("", |class| class.name());
        let second = seen.get(1).map_or(first, |class| class.name());
        let text = fill(text, &[&first, &second]);

        let message = objects_message(phrase, number, &seen);

        self.tell(Action::Scenario(Scenario::WhatsThis), &message);
        self.play([Sound::Speech(text)]);
    }

    /// Tells temperature and humidity, or that the module for it is missing, and tells
    /// the controller.
    fn climate(&mut self) {
        let reading = if self.plugged == Some(module::Kind::TempHum) {
            match self.measure_climate() {
                Ok(reading) => Some(reading),
                Err(error) => {
                    log::error!("cannot read temperature and humidity: {error}");
                    return;
                }
            }
        } else {
            None
        };
        let phrase = if reading.is_some() {
            Phrase::TempHumReading
        } else {
            Phrase::TempHumModuleMissing
        };

        let Some((number, text)) = self.wording(phrase) else {
            return;
        };

        let scale = self.settings.get().scale;
        let text = reading.map_or_else(
            || text.to_owned(),
            |reading| {
                let temperature = scale.spoken(scale.convert(reading.celsius));

                fill(text, &[&temperature, &reading.humidity])
            },
        );

        log::info!("climate: {reading:?}");
        self.tell(
            Action::Scenario(Scenario::TempHumModule),
            &climate::message(number, reading, scale),
        );
        self.play([Sound::Speech(text)]);
    }

    /// Lets the temperature and humidity module measure, and reads the result.
    fn measure_climate(&self) -> Result<Reading, sys::EspError> {
        let timeout = TickType::from(MODULE_TIMEOUT).ticks();
        let mut bus = self
            .module_bus
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut data = [0; 6];

        bus.write(module::TEMP_HUM_I2C_ADDRESS, &climate::MEASURE, timeout)?;
        thread::sleep(Duration::from_millis(climate::MEASURE_MS));
        bus.read(module::TEMP_HUM_I2C_ADDRESS, &mut data, timeout)?;

        Ok(Reading::decode(data))
    }

    /// Switches the scale in which the robot tells the temperature, says so and tells
    /// the controller as `scenario`.
    fn set_scale(&mut self, scenario: Scenario, scale: Scale) {
        self.settings.update(|settings| settings.scale = scale);

        if let Some((number, text)) = self.wording(scale.phrase()) {
            self.tell(Action::Scenario(scenario), &scale.message(number));
            self.play([Sound::Speech(text.into())]);
        }
    }

    /// Sets the time at which the robot next does something on its own.
    fn schedule_routine(&mut self) {
        // shortcut: the pause starts over whenever the robot becomes idle, and is always
        // random; the C++ firmware uses the shortest pause after a command.
        let pause = idle::pause_ms(self.settings.get().activity, random());

        self.next_routine = pause.map(|pause| Instant::now() + Duration::from_millis(pause.into()));
    }

    /// Does something on the robot's own account: rambles, or comments on what it sees.
    fn own_routine(&mut self) {
        let routine = idle::Routine::pick(random(), self.base.is_unplugged());

        log::info!("on its own: {routine:?}");

        match routine {
            Some(idle::Routine::Ramble) => self.ramble(),
            Some(idle::Routine::Observe) => self.observe(),
            Some(idle::Routine::Wander) => self.wander(),
            Some(idle::Routine::Person) => self.person(),
            None => {}
        }

        self.become_idle();
    }

    /// Whether the robot stands upright on the ground. An accelerometer that cannot be
    /// read counts as not upright.
    fn stands_upright(&mut self) -> bool {
        let upright = self
            .accelerometer
            .read_sample()
            .is_ok_and(|sample| Pose::of([sample.x, sample.y, sample.z]) == Pose::Straight);

        !self.ground.is_lifted() && upright
    }

    /// Whether the sensor under the robot alone decides that the ground ends.
    fn trusts_bottom_sensor(&self) -> bool {
        self.bottom_sensor.get() == BottomSensorMode::On
    }

    /// Checks whether the robot may drive: off the charger, upright on the ground, and
    /// with nothing in the way by a fresh reading of the distance sensors.
    fn may_drive(&mut self) -> Result<(), Refusal> {
        if !self.base.is_unplugged() {
            return Err(Refusal::Charging);
        }

        if !self.stands_upright() {
            return Err(Refusal::Unstable);
        }

        let before = self.ground.readings();
        let asked = Instant::now();

        self.base.request_proximity();

        // Without an answer in time the robot goes by what the sensors said last, as
        // the C++ firmware does.
        while self.ground.readings() == before && asked.elapsed() < SENSORS_WITHIN {
            thread::sleep(DRIVE_CHECK_EVERY);
        }

        log::info!(
            "before driving: {:?}, reading arrived: {}",
            self.ground.surroundings(),
            self.ground.readings() != before
        );

        if self
            .ground
            .surroundings()
            .blocked(self.trusts_bottom_sensor())
        {
            return Err(Refusal::Blocked);
        }

        Ok(())
    }

    /// Whether the robot has to stop driving: something is in the way, or, with a trusted
    /// sensor under the robot, the ground ends or the robot is moved by hand.
    fn drive_stopped(&mut self) -> bool {
        let trusted = self.trusts_bottom_sensor();
        let handled = trusted && self.motions.try_recv().is_ok();

        handled || self.ground.surroundings().blocked(trusted)
    }

    /// Looks for a person: turns on the spot in steps and looks for a face after each,
    /// turns towards the face it finds and drives a little towards it. The face models
    /// are loaded for the search only.
    fn seek(&mut self) -> seek::Outcome {
        let Some(camera) = self.camera.clone() else {
            log::error!("no camera to look with");
            return seek::Outcome::NotFound;
        };

        let (Some(mut detector), Some(mut recognizer)) =
            (faces::Detector::load(), faces::Recognizer::open(FACES_FILE))
        else {
            log::error!("no memory for the face models");
            return seek::Outcome::NotFound;
        };

        // Where the middle of the largest face is, from 0 at the left of the picture to
        // 1 at the right, and whether it is a known face. Looks at one picture at least.
        let mut look = |within: Duration| {
            let started = Instant::now();
            let mut pictures = 0_u32;

            loop {
                let mut camera = camera.lock().unwrap_or_else(PoisonError::into_inner);

                if let Some(picture) = camera.capture() {
                    let width = u16::try_from(picture.width()).unwrap_or(u16::MAX);

                    pictures += 1;
                    // Finding a face is quick; whose it is takes longer and is only
                    // asked once there is one.
                    if let Some(face) = largest(&detector.detect(&picture)) {
                        let place = face.place(width, 1);
                        let (_, alike) = recognizer.look(&mut detector, &picture);

                        log::info!(
                            "face in picture {pictures}: {:.2} of the width wide, score {:.2}",
                            place.width,
                            face.score
                        );

                        return Some((place.x + place.width / 2.0, alike.is_some()));
                    }
                }

                if started.elapsed() >= within {
                    if pictures > 1 {
                        log::info!("no face in {pictures} pictures");
                    }

                    return None;
                }
            }
        };

        let turn = seek::turn(random() % 2 == 1);
        let mut seen = None;

        for turns in 0..=seek::TURNS {
            seen = look(Duration::from_millis(seek::LOOK_MS.into()));

            if seen.is_some() || turns == seek::TURNS {
                break;
            }

            if !self.travel(&[turn]) {
                return seek::Outcome::Interrupted;
            }
        }

        let Some((mut x, known)) = seen else {
            return seek::Outcome::NotFound;
        };

        log::info!("face at {x:.2} of the width, known: {known}");

        let started = Instant::now();
        let within = Duration::from_millis(seek::CENTER_WITHIN_MS.into());

        while let Some((left, right)) = seek::steer(x)
            && started.elapsed() < within
        {
            self.base.set_speeds(scale(left), scale(right));

            if self.drive_stopped() {
                self.base.stop();
                return seek::Outcome::Interrupted;
            }

            // A face out of sight keeps the robot turning the way it turned.
            if let Some((now, _)) = look(Duration::ZERO) {
                x = now;
            }
        }

        self.base.stop();

        if self.travel(&[seek::approach(random())]) {
            seek::Outcome::Found { known }
        } else {
            seek::Outcome::Interrupted
        }
    }

    /// Looks for a person on its own, and greets the one it finds. If the robot may not
    /// drive, nothing happens.
    fn person(&mut self) {
        if let Err(refusal) = self.may_drive() {
            log::info!("not looking for a person: {refusal:?}");
            return;
        }

        let outcome = self.seek();

        log::info!("looked for a person: {outcome:?}");

        if let seek::Outcome::Found { known } = outcome
            && let Some((number, text)) = self.wording(seek::greeting(known))
        {
            self.tell(
                Action::Idle(Idle::Person),
                &seek::greeting_message(known, number),
            );
            self.play([Sound::Speech(text.into())]);
        }
    }

    /// Comes when the controller calls: looks for a person and drives towards them.
    fn summon(&mut self) {
        let refused = match self.may_drive() {
            Ok(()) => None,
            Err(Refusal::Charging) => Some(Summon::Charging),
            Err(Refusal::Unstable | Refusal::Blocked) => Some(Summon::Unsafe),
        };

        if let Some(step) = refused {
            self.say_summon(step);
            return;
        }

        self.say_summon(Summon::Start);

        let outcome = self.seek();

        log::info!("summoned: {outcome:?}");
        self.say_summon(outcome.into());
    }

    /// Says a step of coming when called, and tells the controller.
    fn say_summon(&mut self, step: Summon) {
        if let Some((number, text)) = self.wording(step.phrase()) {
            self.tell(Action::Idle(Idle::Summon), &step.message(number));
            self.play([Sound::Speech(text.into())]);
        }
    }

    /// Drives the moves one after the other, at the speed limit of this firmware.
    /// Stops early, and returns `false`, when something comes in the way, the ground
    /// ends, or, with a trusted sensor under the robot, the robot is moved by hand.
    fn travel(&mut self, moves: &[Move]) -> bool {
        let mut finished = true;

        self.motions.try_iter().for_each(drop);

        'moves: for step in moves {
            let until = Instant::now() + Duration::from_millis(step.ms.into());

            log::info!("driving: {step:?}");
            self.base.set_speeds(scale(step.left), scale(step.right));

            while Instant::now() < until {
                thread::sleep(DRIVE_CHECK_EVERY);

                if self.drive_stopped() {
                    log::info!("driving: interrupted");
                    finished = false;
                    break 'moves;
                }
            }
        }

        self.base.stop();

        finished
    }

    /// Drives a little on its own: a turn and a stretch forward. If the robot may not
    /// drive, nothing happens.
    fn wander(&mut self) {
        if let Err(refusal) = self.may_drive() {
            log::info!("not wandering: {refusal:?}");
            return;
        }

        self.tell(Action::Idle(Idle::Wander), &[]);
        self.travel(&drive::wander(random));
    }

    /// Drives as a voice command says, or says why not.
    fn voice_move(&mut self, direction: u8) {
        let Some((phrase, step)) = drive::voice_move(direction) else {
            log::error!("no movement {direction}");
            return;
        };

        if let Err(refusal) = self.may_drive() {
            self.refuse(refusal);
            return;
        }

        self.tell(Action::Scenario(Scenario::VoiceControl), &[direction]);
        self.say(phrase);

        // The robot may have been picked up while it spoke.
        if !self.trusts_bottom_sensor() && !self.stands_upright() {
            self.say(Refusal::Unstable.phrase());
            return;
        }

        if !self.travel(&[step]) {
            self.say(Phrase::RoutineInterrupted);
        }
    }

    /// Says why the robot does not drive, and tells the controller.
    fn refuse(&mut self, refusal: Refusal) {
        log::info!("not driving: {refusal:?}");

        if let Some(message) = refusal.message() {
            self.tell(Action::Idle(Idle::CantMove), &message);
        }

        self.say(refusal.phrase());
    }

    /// Dances: random moves until the time is over, somebody says "stop dancing", or
    /// something comes in between.
    fn dance(&mut self) {
        if let Err(refusal) = self.may_drive() {
            self.refuse(refusal);
            return;
        }

        self.tell(Action::Scenario(Scenario::Dance), &[]);
        self.remark(Phrase::DanceStart);

        // Listening that still runs from before ends first.
        if self.voice.busy {
            self.voice.busy = self.voice.heard.recv().is_err();
        }

        let over = Arc::new(AtomicBool::new(false));
        let request = Request::Until(vec![dance::STOP], Arc::clone(&over));

        self.voice.busy = self.voice.requests.send(request).is_ok();

        let end = self.dance_on();

        self.base.stop();
        over.store(true, Ordering::Relaxed);
        log::info!("dance over: {end:?}");

        if let Some(phrase) = end.phrase() {
            self.say(phrase);
        }
    }

    /// Starts to say a wording of a phrase, without waiting for it.
    fn remark(&mut self, phrase: Phrase) {
        if let Some((_, text)) = self.wording(phrase) {
            self.audio.play([Sound::Speech(text.into())]);
        }
    }

    /// Dances until the dance ends, and returns why. The motors still run then.
    fn dance_on(&mut self) -> dance::End {
        let started = Instant::now();
        let length = Duration::from_millis(dance::length_ms(random()).into());
        let mut choreography = Choreography::default();
        let mut next_move = started;
        let mut next_remark = started + Duration::from_millis(dance::FIRST_REMARK_AFTER_MS.into());

        self.motions.try_iter().for_each(drop);

        loop {
            let now = Instant::now();

            if now >= next_move {
                let step = choreography.next(random);

                self.base.set_speeds(scale(step.left), scale(step.right));
                next_move = now + Duration::from_millis(step.ms.into());
            }

            thread::sleep(DRIVE_CHECK_EVERY);

            if let Ok(answer) = self.voice.heard.try_recv() {
                self.voice.busy = false;

                if matches!(answer, Answer::Command(Heard::Command { .. })) {
                    return dance::End::Voice;
                }
            }

            if self.dance_interrupted() {
                return dance::End::Interrupted;
            }

            if started.elapsed() > length {
                return dance::End::Natural;
            }

            if now >= next_remark {
                next_remark = now + Duration::from_millis(dance::remark_pause_ms(random()).into());

                if dance::remarks(random()) {
                    self.remark(Phrase::DanceInterlude);
                }
            }
        }
    }

    /// Whether something came in between the dance: the sensors, the button, a poke or
    /// "listen" of the controller, or a module. Everything else the controller sent is
    /// kept for later.
    fn dance_interrupted(&mut self) -> bool {
        let mut interrupted = self.drive_stopped();

        match self.button.update(self.button_pin.is_high(), self.now_ms()) {
            Some(ButtonAction::Pressed) => {
                // The release of this press is not a request to listen.
                self.release_used = true;
                interrupted = true;
            }
            Some(ButtonAction::PowerOff) => {
                self.base.stop();
                self.shut_down(ShutdownReason::Command)
            }
            _ => {}
        }

        for event in self.events.try_iter() {
            if matches!(event, Event::Command(Command::Poke | Command::Listen)) {
                interrupted = true;
            } else {
                self.pending.push_back(event);
            }
        }

        if let Ok(event) = self.modules.try_recv() {
            self.base.stop();
            self.module_changed(event);
            interrupted = true;
        }

        interrupted
    }

    /// Says something, and tells the controller.
    fn ramble(&mut self) {
        if let Some((number, text)) = self.wording(Phrase::Ramble) {
            self.tell(Action::Idle(Idle::Ramble), &[number]);
            self.play([Sound::Speech(text.into())]);
        }
    }

    /// Comments on what is in front of the camera, and tells the controller.
    fn observe(&mut self) {
        let seen = self.look_for_objects();
        let phrase = idle::observation(&seen);

        log::info!("observes: {seen:?}");

        let Some((number, text)) = self.wording(phrase) else {
            return;
        };

        let message = objects_message(phrase, number, &seen);

        self.tell(Action::Idle(Idle::Observe), &message);
        self.play([Sound::Speech(text.into())]);
    }

    /// Notes what changed about the battery, tells the controller, and decides what the
    /// robot has to say about it.
    fn on_battery(&mut self, event: battery::Event) {
        match event {
            battery::Event::Charge(charge) => {
                self.power.charge = charge;

                let remark = match charge {
                    Charge::Unplugged => None,
                    Charge::Charging => Some(Remark::Charging),
                    Charge::Full => Some(Remark::ChargingFull),
                };

                // The first report is the state at the start, which is no news; the
                // level is not known before it.
                if remark.is_some() && self.power.level.is_some() {
                    self.power.low_reported = false;
                    self.power.remark = remark;
                }
            }
            battery::Event::Level(level) => {
                self.power.level = Some(level);

                if level == Level::VeryLow && !self.power.low_reported {
                    self.power.low_reported = true;
                    self.power.remark = Some(Remark::Low);
                }

                if level == Level::Critical && self.power.charge == Charge::Unplugged {
                    self.tell_battery();
                    self.shut_down(ShutdownReason::Battery);
                }
            }
        }

        self.tell_battery();
    }

    /// Says goodbye, tells the controller, and switches the robot off. Never returns.
    fn shut_down(&mut self, reason: ShutdownReason) -> ! {
        log::info!("shutting down: {reason:?}");
        self.base.stop();
        self.audio.stop();
        self.module_lights.set_plugged(false);

        // shortcut: the status light does not blink for an empty battery as in the C++
        // firmware; it does what it does for any speech.
        if let Some((number, text)) = self.wording(reason.phrase()) {
            self.tell(
                Action::Scenario(Scenario::Shutdown),
                &reason.message(number),
            );
            self.play([Sound::Speech(text.into())]);
        }

        self.audio.stop();
        power::off(|| self.button_pin.is_high())
    }

    /// Tells the controller how full the battery is and whether the charger is
    /// connected, once the level is known.
    fn tell_battery(&self) {
        if let Some(level) = self.power.level {
            self.tell(
                Action::Idle(Idle::BatteryLevel),
                &status_message(level, self.power.charge),
            );
        }
    }

    /// Says something about the battery, and tells the controller.
    fn battery_remark(&mut self, remark: Remark) {
        let action = match remark {
            Remark::Low => Idle::BatteryLow,
            Remark::Charging => Idle::Charging,
            Remark::ChargingFull => Idle::ChargingFull,
        };

        log::info!("battery: {remark:?}");

        if let Some((number, text)) = self.wording(remark.phrase()) {
            self.tell(Action::Idle(action), &remark.message(number));
            self.play([Sound::Speech(text.into())]);
        }

        self.become_idle();
    }

    /// Takes the settings the controller sent: stores them, and says what changed if
    /// the robot has nothing else to do.
    fn on_settings(&mut self, wanted: Settings) {
        let before = self.settings.get();
        let front_changed = before.front_sensor != wanted.front_sensor;
        let bottom_changed = before.bottom_sensor != wanted.bottom_sensor;
        let activity_changed = before.activity != wanted.activity;

        if !(front_changed || bottom_changed || activity_changed) {
            return;
        }

        self.settings.update(|settings| {
            settings.front_sensor = wanted.front_sensor;
            settings.bottom_sensor = wanted.bottom_sensor;
            settings.activity = wanted.activity;
        });
        self.bottom_sensor.set(wanted.bottom_sensor);
        self.base
            .keep_baseline(wanted.bottom_sensor == BottomSensorMode::On);

        if front_changed || bottom_changed {
            self.base.request_proximity();
        }

        if self.state != State::Idle {
            return;
        }

        let changes = [
            (
                front_changed,
                settings::front_sensor_phrase(wanted.front_sensor),
            ),
            (
                bottom_changed,
                settings::bottom_sensor_phrase(wanted.bottom_sensor),
            ),
            (activity_changed, settings::activity_phrase(wanted.activity)),
        ];

        for (_, phrase) in changes.into_iter().filter(|(changed, _)| *changed) {
            self.say_setting(Action::Idle(Idle::SettingsChange), phrase);
        }

        self.become_idle();
    }

    /// Says `phrase` about a setting and tells the controller as `action`.
    fn say_setting(&mut self, action: Action, phrase: Phrase) {
        if let Some((number, text)) = self.wording(phrase) {
            self.tell(action, &settings::change_message(phrase, number));
            self.play([Sound::Speech(text.into())]);
        }
    }

    /// Sets how much the robot does on its own, by voice: to `known` if the command
    /// named it, else to what the user answers when asked.
    fn set_activity(&mut self, known: Option<ActivityMode>) {
        let action = Action::Scenario(Scenario::SettingsActivity);
        let activity = known.or_else(|| {
            self.say_setting(action, Phrase::SettingsAskActivity);
            self.hear_one_of(
                &settings::ACTIVITIES,
                Phrase::ListeningTimeout,
                Phrase::ListeningTimeout,
            )
        });

        let Some(activity) = activity else {
            return;
        };

        self.settings
            .update(|settings| settings.activity = activity);

        let stored = self.settings.get();
        let sync = Settings {
            front_sensor: stored.front_sensor,
            bottom_sensor: stored.bottom_sensor,
            activity: stored.activity,
        };

        self.tell(Action::Idle(Idle::SettingsSync), &sync.encode());
        self.say_setting(action, settings::activity_phrase(activity));
    }

    /// Complains about what happened to the robot, and tells the controller.
    fn moved(&mut self, motion: Motion) {
        let action = match motion {
            Motion::Fall => Idle::Fall,
            Motion::UpsideDown => Idle::UpsideDown,
            Motion::Pickup => Idle::PickUp,
            Motion::Shake => Idle::Shake,
        };

        self.tell(Action::Idle(action), &[]);
        self.say(motion.phrase());
        self.become_idle();
    }

    /// Changes the lights of the LED module, says what happened and tells the controller
    /// as `scenario`. Without the LED module the robot says that it is missing.
    fn lights(&mut self, scenario: Scenario, change: impl FnOnce(&mut Lights) -> Phrase) {
        let missing = self.plugged != Some(module::Kind::Led);
        let phrase = if missing {
            Phrase::LEDModuleMissingPhrases
        } else {
            self.module_lights.change(change)
        };
        let (strobe, breathe) = self.module_lights.periods();

        self.settings.update(|settings| {
            settings.strobe_period_s = strobe;
            settings.breathe_period_s = breathe;
        });

        self.say_lights(scenario, phrase, missing);
    }

    /// Says `phrase` about the lights and tells the controller, with whether the LED
    /// module is missing.
    fn say_lights(&mut self, scenario: Scenario, phrase: Phrase, missing: bool) {
        if let Some((number, text)) = self.wording(phrase) {
            self.tell(Action::Scenario(scenario), &[number, u8::from(missing)]);
            self.play([Sound::Speech(text.into())]);
        }
    }

    /// The voice commands, and after them the names of the learned remote commands.
    fn commands_and_remotes(&self) -> Words {
        let remotes = self.remotes.names().map(|name| {
            let phrase = FuzzyPhrase {
                phonemes: name,
                core: None,
                threshold: REMOTE_NAME_THRESHOLD,
            };

            (name, phrase)
        });

        commands().into_iter().chain(remotes).collect()
    }

    /// Tells the controller where learning a remote command stands.
    fn tell_learning(&self, state: u8) {
        self.tell(Action::Scenario(Scenario::IrTrain), &[state, 0, 0]);
    }

    /// Waits for the signal of a remote control whose button is held. `None` if none
    /// came in time that the robot can replay.
    fn scan_remote() -> Option<butterbot_behaviour::infrared::Signal> {
        let started = Instant::now();

        loop {
            let remaining = REMOTE_SCAN.checked_sub(started.elapsed())?;
            let frames = infrared::capture(remaining)
                .inspect_err(|error| log::error!("infrared: cannot capture: {error}"))
                .ok()
                .filter(|frames| !frames.is_empty())?;
            let symbols: Vec<usize> = frames.iter().map(|frame| frame.symbols.len()).collect();
            let signal = process(&frames);

            log::info!(
                "infrared: frames of {symbols:?} cycles; {:?}",
                signal.as_ref().map(|signal| {
                    (
                        signal.frame.len(),
                        signal.send_count,
                        signal.period_us,
                        signal.carrier_hz,
                        signal.carrier_duty_percent,
                    )
                })
            );

            if signal.is_some() {
                return signal;
            }
        }
    }

    /// Learns a remote command: takes the signal of a remote control, then a name for
    /// it, and stores both.
    fn learn_remote(&mut self) {
        if self.plugged != Some(module::Kind::Infrared) {
            if let Some((number, text)) = self.wording(Phrase::IRModuleMissing) {
                self.tell(Action::Scenario(Scenario::IrTrain), &[0, number, 1]);
                self.play([Sound::Speech(text.into())]);
            }

            return;
        }

        if self.remotes.is_full() {
            self.tell_learning(0);
            self.say(Phrase::IRTrainFull);
            return;
        }

        self.tell_learning(1);
        self.say(Phrase::IRTrainScanning);

        let Some(signal) = Self::scan_remote() else {
            self.say(Phrase::IRTrainScanTimeout);
            return;
        };

        self.tell_learning(2);
        self.say(Phrase::IRTrainScanSuccess);
        self.tell_learning(3);
        self.say(Phrase::IRTrainAskPhrase);

        loop {
            let refusal = match self.ask_voice(Request::Words(self.commands_and_remotes())) {
                Some(Answer::Command(Heard::Nothing(name))) if !name.is_empty() => {
                    if self.remotes.names().any(|known| too_similar(&name, known)) {
                        Phrase::IRTrainTooSimilar
                    } else {
                        let command = RemoteCommand { name, signal };

                        if self.remotes.add(command) {
                            self.tell_learning(4);
                            self.say(Phrase::IRTrainSaved);
                        }

                        return;
                    }
                }
                Some(Answer::Command(Heard::Nothing(_))) => {
                    self.say(Phrase::IRTrainPhraseTimeout);
                    return;
                }
                Some(Answer::Command(Heard::Command {
                    index, transcript, ..
                })) => {
                    let known = index.checked_sub(ACTIVATIONS.len());
                    let known = known.and_then(|index| self.remotes.names().nth(index));

                    if known.is_some_and(|known| too_similar(&transcript, known)) {
                        Phrase::IRTrainTooSimilar
                    } else {
                        Phrase::IRActionReserved
                    }
                }
                _ => return,
            };

            log::info!("infrared: name refused: {refusal:?}");
            self.say(refusal);
        }
    }

    /// Sends the learned remote command at `index`, and says so. Without the infrared
    /// module nothing happens, as in the C++ firmware.
    fn replay_remote(&mut self, index: usize) {
        let Some(command) = self.remotes.get(index) else {
            log::error!("remote command {index} is not in the list");
            return;
        };

        log::info!("heard remote command {index}: {:?}", command.name);

        if self.plugged != Some(module::Kind::Infrared) {
            return;
        }

        if let Err(error) = infrared::send(&command.signal) {
            log::error!("infrared: cannot send: {error}");
        }

        self.tell(
            Action::Scenario(Scenario::IrAction),
            &[u8::try_from(index).unwrap_or(u8::MAX)],
        );
        self.say(Phrase::IRActionDone);
    }

    /// Forgets the remote command whose name the user says next.
    fn forget_remote(&mut self) {
        let tell = |robot: &Self, state: u8| {
            robot.tell(Action::Scenario(Scenario::IrForget), &[state]);
        };

        if self.remotes.names().next().is_none() {
            tell(self, 3);
            self.say(Phrase::IRListEmpty);
            return;
        }

        tell(self, 0);
        self.say(Phrase::IRForgetAskCommand);

        let names = self.remotes.names().map(|name| {
            let phrase = FuzzyPhrase {
                phonemes: name,
                core: None,
                threshold: REMOTE_NAME_THRESHOLD,
            };

            (name, phrase)
        });

        match self.ask_voice(Request::Words(names.collect())) {
            Some(Answer::Command(Heard::Command { index, .. })) if self.remotes.remove(index) => {
                tell(self, 2);
                self.say(Phrase::IRForgetSuccess);
            }
            Some(Answer::Command(Heard::Nothing(heard))) if heard.is_empty() => {
                self.say(Phrase::IRForgetTimeout);
            }
            Some(Answer::Command(Heard::Command { .. } | Heard::Nothing(_))) => {
                tell(self, 1);
                self.say(Phrase::IRForgetUnknown);
            }
            _ => {}
        }
    }

    /// Says the names of all remote commands, as it heard them. After `IRListRoutine` of
    /// the C++ firmware.
    fn list_remotes(&mut self) {
        let names: Vec<_> = self.remotes.names().map(phones::spoken).collect();

        self.tell(
            Action::Scenario(Scenario::IrList),
            &[u8::from(!names.is_empty())],
        );

        if names.is_empty() {
            self.say(Phrase::IRListEmpty);
            return;
        }

        self.say(Phrase::IRListPrefix);

        for name in names {
            self.play([Sound::Phones(name)]);
            thread::sleep(BETWEEN_REMOTE_NAMES);
        }
    }

    /// Takes bytes of the app on the phone and does what they ask for. The bytes and the
    /// texts in them are never logged: they are private.
    fn on_phone_data(&mut self, bytes: &[u8]) {
        for effect in self.phone.receive(bytes) {
            log::info!("phone: {effect:?}");

            match effect {
                Effect::Send(request) => self.ask_phone(request),
                Effect::Connected => self.phone_changed(true),
                Effect::Time {
                    timestamp,
                    offset_minutes,
                } => self.set_clock(timestamp, offset_minutes),
            }
        }
    }

    /// Sends a line to the app on the phone.
    fn ask_phone(&self, request: PhoneRequest) {
        if let Err(error) = self.link.send_to_phone(request.line().as_bytes()) {
            log::warn!("phone not asked for {request:?}: {error}");
        }
    }

    /// Tells the controller that the phone came or went, and says so if the robot is
    /// idle. After `PhoneConnEventRoutine` of the C++ firmware.
    fn phone_changed(&mut self, connected: bool) {
        let phrase = if connected {
            Phrase::PhoneConnected
        } else {
            Phrase::PhoneDisconnected
        };

        log::info!(
            "phone {}; {} bytes of internal RAM free",
            if connected { "connected" } else { "gone" },
            free_internal()
        );

        // shortcut: said only while idle, a routine that runs is not disturbed; queue the
        // remark if it is missed too often.
        if self.state == State::Idle
            && let Some((number, text)) = self.wording(phrase)
        {
            self.tell(
                Action::Idle(Idle::PhoneConnect),
                &[number, u8::from(connected)],
            );
            self.play([Sound::Speech(text.into())]);
        }
    }

    /// Sets the clock to the time of the phone: seconds since 1970 in UTC, and the offset
    /// of its time zone in minutes. The clock keeps local time.
    fn set_clock(&mut self, timestamp: i64, offset_minutes: i32) {
        let local = timestamp + i64::from(offset_minutes) * 60;
        let Some((time, weekday)) = clock::Time::from_unix(local).filter(|_| timestamp != 0) else {
            return;
        };

        let written = self.clock.write_datetime(&DateTime {
            year: time.year,
            month: time.month,
            day: time.day,
            weekday,
            hours: time.hour,
            minutes: time.minute,
            seconds: time.second,
        });

        match written {
            Ok(()) => log::info!("clock set by the phone: {time:?}"),
            Err(error) => log::error!("cannot set the clock: {error:?}"),
        }
    }

    /// Runs a voice command about the phone, or says that no phone is connected.
    fn phone_routine(&mut self, scenario: Scenario) {
        if !self.phone.is_connected() {
            if let Some((number, text)) = self.wording(Phrase::PhoneNotConnected) {
                self.tell(Action::Scenario(Scenario::PhoneNotConnected), &[number]);
                self.play([Sound::Speech(text.into())]);
            }

            return;
        }

        let (request, phrase) = match scenario {
            Scenario::PhoneListNotifs => return self.read_notifications(),
            Scenario::PhoneWhatsPlaying => return self.whats_playing(),
            Scenario::PhoneNextSong => (PhoneRequest::MediaNext, Phrase::PhoneNextTrack),
            Scenario::PhonePrevSong => (PhoneRequest::MediaPrevious, Phrase::PhonePrevTrack),
            Scenario::PhonePlayMusic => (PhoneRequest::MediaPlay, Phrase::PhonePlayMusic),
            _ => (PhoneRequest::MediaPause, Phrase::PhoneStopMusic),
        };

        self.ask_phone(request);

        // While a track plays, the first step back only goes to its start.
        if request == PhoneRequest::MediaPrevious && self.phone.media_state() == MediaState::Playing
        {
            self.ask_phone(request);
        }

        if let Some((number, text)) = self.wording(phrase) {
            self.tell(Action::Scenario(scenario), &[number]);
            self.play([Sound::Speech(text.into())]);
        }
    }

    /// Says what the phone plays, or that it plays nothing. After `WhatsPlayingRoutine`
    /// of the C++ firmware.
    fn whats_playing(&mut self) {
        let stopped = self.phone.media_state() == MediaState::Stopped;
        let phrase = if stopped {
            Phrase::PhoneNotPlaying
        } else {
            Phrase::PhonePlaying
        };
        let Some((number, text)) = self.wording(phrase) else {
            return;
        };

        let media = self.phone.media();
        let text = if stopped {
            text.to_owned()
        } else {
            reading::playing(media)
        };

        self.tell(
            Action::Scenario(Scenario::PhoneWhatsPlaying),
            &reading::playing_message(number, media),
        );
        self.play([Sound::Speech(text)]);
    }

    /// Reads the notifications of the phone aloud, and asks after every fifth whether to
    /// go on. After `ListNotificationsRoutine` of the C++ firmware.
    fn read_notifications(&mut self) {
        let tell = |robot: &Self, step: Step, wording: u8, count: usize, remaining: usize| {
            robot.tell(
                Action::Scenario(Scenario::PhoneListNotifs),
                &step.message(wording, count, remaining),
            );
        };

        let texts: Vec<String> = reading::worth_reading(self.phone.notifications())
            .into_iter()
            .map(reading::spoken)
            .collect();
        let count = texts.len();

        log::info!("reading {count} notifications");

        if count == 0 {
            tell(self, Step::None, 0, 0, 0);
            self.say(Phrase::PhoneNoNotifs);
            return;
        }

        let wording = self
            .wording(Phrase::PhoneNotifCount)
            .map_or(0, |(number, _)| number);

        tell(self, Step::Count, wording, count, count);
        self.play([Sound::Speech(reading::count(count))]);

        for (index, text) in texts.into_iter().enumerate() {
            let remaining = count - index - 1;

            tell(self, Step::Reading, 0, count, remaining);
            self.play([Sound::Speech(text)]);

            if remaining > 0
                && (index + 1) % reading::ASK_EVERY == 0
                && !self.wants_more(count, remaining)
            {
                break;
            }
        }

        tell(self, Step::Done, 0, count, 0);
        self.say(Phrase::PhoneAllRead);
    }

    /// Asks whether to read the remaining notifications, and returns whether the user
    /// said yes.
    fn wants_more(&mut self, count: usize, remaining: usize) -> bool {
        let Some((number, text)) = self.wording(Phrase::PhoneAskContinue) else {
            return true;
        };

        self.tell(
            Action::Scenario(Scenario::PhoneListNotifs),
            &Step::AskContinue.message(number, count, remaining),
        );
        self.play([Sound::Speech(fill(text, &[&remaining]))]);

        let words = reading::YES_NO.map(|(text, phonemes)| {
            let phrase = FuzzyPhrase {
                phonemes,
                core: Some(phonemes),
                threshold: DEFAULT_THRESHOLD,
            };

            (text, phrase)
        });

        match self.ask_voice(Request::Words(words.into())) {
            Some(Answer::Command(Heard::Command { index: 0, .. })) => true,
            Some(Answer::Command(Heard::Abort)) => {
                self.say(Phrase::ListenAbort);
                false
            }
            _ => false,
        }
    }

    /// Forgets all remote commands.
    fn forget_remotes(&mut self) {
        let empty = self.remotes.names().next().is_none();

        if !empty {
            self.remotes.clear();
        }

        self.tell(Action::Scenario(Scenario::IrForgetAll), &[u8::from(empty)]);
        self.say(if empty {
            Phrase::IRForgetAllEmpty
        } else {
            Phrase::IRForgetAllSuccess
        });
    }

    /// Notes that the new gas module is set up, says so and tells the controller.
    fn gas_set_up(&mut self) {
        self.gas_ready_at = None;
        self.settings
            .update(|settings| settings.gas_configured = true);

        if let Some((number, text)) = self.wording(Phrase::GasCalibrationFinished) {
            self.tell(Action::Idle(Idle::GasConfigureEnd), &[number]);
            self.play([Sound::Speech(text.into())]);
        }

        self.become_idle();
    }

    /// Says how the air is by the gas module, and tells the controller. Without the
    /// module, or if it cannot be read, the robot says that it is missing.
    fn air_quality(&mut self) {
        let reading = (self.plugged == Some(module::Kind::Gas))
            .then(|| self.gas.read())
            .flatten();
        let ok = reading.map(gas::is_ok);

        log::info!("gas module: {reading:?} mV, good air: {ok:?}");

        if let Some((number, text)) = self.wording(gas::phrase(ok)) {
            self.tell(
                Action::Scenario(Scenario::GasModule),
                &gas::message(number, ok),
            );
            self.play([Sound::Speech(text.into())]);
        }
    }

    /// Arms or disarms the alarm module, says so and tells the controller. Without the
    /// module the robot says that it is missing.
    fn arm_alarm(&mut self, scenario: Scenario, arm: bool) {
        let missing = self.plugged != Some(module::Kind::Motion);

        self.alarm.arm(arm && !missing);
        self.intruder = false;

        if let Some((number, text)) = self.wording(alarm::command_phrase(arm, missing)) {
            self.tell(Action::Scenario(scenario), &alarm::message(number, missing));
            self.play([Sound::Speech(text.into())]);
        }
    }

    /// Calls out an intruder, or that the intruder is gone, and tells the controller.
    fn intruder(&mut self, detected: bool) {
        self.intruder = detected;

        if let Some((number, text)) = self.wording(alarm::intruder_phrase(detected)) {
            self.tell(
                Action::Idle(Idle::Intruder),
                &alarm::message(number, detected),
            );
            self.play([Sound::Speech(text.into())]);
        }

        self.become_idle();
    }

    /// Says that a module was plugged in or taken off, and tells the controller.
    fn module_changed(&mut self, event: modules::Event) {
        let before = self.plugged == Some(module::Kind::Infrared);
        let infrared_now = event.inserted && event.kind == Some(module::Kind::Infrared);

        if before != infrared_now {
            infrared::connect(infrared_now);
        }

        let new_gas = event.kind == Some(module::Kind::Gas) && !self.settings.get().gas_configured;
        let phrase = if new_gas && event.inserted {
            Phrase::GasModuleFirstInsert
        } else {
            module::phrase(event.kind, event.inserted)
        };

        log::info!("module: {event:?}");
        self.plugged = event.kind.filter(|_| event.inserted);
        self.module_lights
            .set_plugged(self.plugged == Some(module::Kind::Led));
        self.alarm
            .set_plugged(self.plugged == Some(module::Kind::Motion));
        self.intruder = false;

        if let Some((number, text)) = self.wording(phrase) {
            if new_gas && event.inserted {
                self.tell(Action::Idle(Idle::GasConfigureStart), &[number]);
            } else {
                let message = module::message(number, event.kind, event.inserted);

                self.tell(Action::Idle(Idle::ModuleChange), &message);
            }

            self.play([Sound::Speech(text.into())]);
        }

        if new_gas && event.inserted {
            self.gas_ready_at = Some(Instant::now() + Duration::from_millis(gas::SETUP_MS));
        } else if new_gas {
            // The C++ firmware counts a module that was taken off early as set up. Here
            // the time starts over with the next try: the connector needs some
            // wiggling, and a contact of a second would use the first time up.
            self.gas_ready_at = None;
        }

        self.become_idle();
    }

    /// Tells the controller about the search for a face and says the phrase for it.
    fn face_report(&mut self, state: FaceState, phrase: Phrase) {
        log::info!("face: {state:?}");

        self.tell(Action::Scenario(Scenario::FaceDetect), &[state as u8]);
        self.say(phrase);
    }

    /// Looks for a face for up to [`FACE_SEARCH`], to say who it is or to take it as the
    /// owner's. The models are loaded for the search only.
    fn face(&mut self, search: FaceSearch) {
        let Some(camera) = self.camera.clone() else {
            log::error!("no camera to look with");
            return;
        };

        let (Some(mut detector), Some(mut recognizer)) =
            (faces::Detector::load(), faces::Recognizer::open(FACES_FILE))
        else {
            log::error!("no memory for the face models");
            return;
        };

        if search == FaceSearch::Learn && recognizer.known() > 0 {
            self.face_report(FaceState::AlreadySaved, Phrase::FaceAlreadyOwner);
            return;
        }

        self.face_report(FaceState::Scanning, Phrase::FaceScanStart);

        let start = Instant::now();
        let mut found = None;
        let mut pictures = 0_u32;

        while found.is_none() && start.elapsed() < FACE_SEARCH {
            let mut camera = camera.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(picture) = camera.capture() else {
                continue;
            };

            pictures += 1;

            found = match search {
                FaceSearch::Recognize => {
                    let (faces, alike) = recognizer.look(&mut detector, &picture);

                    if let Some(face) = largest(&faces) {
                        let width = u16::try_from(picture.width()).unwrap_or(u16::MAX);

                        log::info!(
                            "face in picture {pictures}: {:.2} of the width wide, score {:.2}",
                            face.place(width, 1).width,
                            face.score
                        );
                    }

                    (!faces.is_empty()).then_some(if alike.is_some() {
                        (FaceState::Recognized, Phrase::FaceOwnerRecognized)
                    } else {
                        (FaceState::NotRecognized, Phrase::FaceStrangerRecognized)
                    })
                }
                FaceSearch::Learn => {
                    let (_, learned) = recognizer.learn(&mut detector, &picture);

                    learned.then_some((FaceState::NewOwner, Phrase::FaceRegistered))
                }
            };
        }

        // Before the robot speaks: the models take two and a half megabytes.
        drop((detector, recognizer));
        log::info!("looked at {pictures} pictures for a face");

        let (state, phrase) = found.unwrap_or((FaceState::NoFaceFound, Phrase::FaceNotDetected));

        self.face_report(state, phrase);
    }

    /// Forgets the face of the owner, and says whether there was one.
    fn forget_face(&mut self) {
        let Some(mut recognizer) = faces::Recognizer::open(FACES_FILE) else {
            log::error!("no memory for the face model");
            return;
        };

        let had_face = recognizer.known() > 0 && recognizer.forget();

        drop(recognizer);
        log::info!("face forgotten: {had_face}");

        let phrase = if had_face {
            Phrase::FaceForgotten
        } else {
            Phrase::FaceNoOwner
        };

        self.tell(
            Action::Scenario(Scenario::FaceDetectForget),
            &[u8::from(had_face)],
        );
        self.say(phrase);
    }

    /// Says what time it is, or that the clock is not set, and tells the controller.
    fn current_time(&mut self) {
        let read = self.clock.read_datetime();
        let time = read.as_ref().ok().map(|read| clock::Time {
            year: read.year,
            month: read.month,
            day: read.day,
            hour: read.hours,
            minute: read.minutes,
            second: read.seconds,
        });

        log::info!("clock: {read:?}");

        let time = time.filter(|time| time.is_set());
        let phrase = if time.is_some() {
            Phrase::CurrentTimeShow
        } else {
            Phrase::CurrentTimeNotConfigured
        };

        if let Some((_, text)) = self.wording(phrase) {
            let text = time.map_or_else(|| text.to_owned(), |time| fill(text, &[&time.spoken()]));

            self.tell(
                Action::Scenario(Scenario::CurrentTime),
                &clock::message(time),
            );
            self.play([Sound::Speech(text)]);
        }
    }

    /// Rolls dice: asks how many and, unless the command said so, which kind, then rolls
    /// them and says the sum.
    fn dice(&mut self, known: Option<dice::Kind>) {
        let tell = |robot: &Self, phase, kind, count, result| {
            let message = dice::message(phase, kind, count, result);

            robot.tell(Action::Scenario(Scenario::DiceRoll), &message);
        };

        tell(self, dice::Phase::AskCount, None, 0, 0);
        self.say(Phrase::DiceRollAskCount);

        let silence = Phrase::DiceRollCountTimeout;
        let Some(count) = self.hear_one_of(&dice::COUNTS, silence, Phrase::DiceRollCountInvalid)
        else {
            return;
        };

        let kind = if let Some(kind) = known {
            kind
        } else {
            tell(self, dice::Phase::AskKind, None, count, 0);
            self.say(Phrase::DiceRollAskType);

            let silence = Phrase::DiceRollTypeTimeout;
            let Some(kind) = self.hear_one_of(&dice::KINDS, silence, Phrase::DiceRollTypeInvalid)
            else {
                return;
            };

            kind
        };

        let result = dice::roll(count, kind, random);
        let sound = dice::ROLL_SOUNDS[random() as usize % dice::ROLL_SOUNDS.len()];

        log::info!("dice: {count} of {kind:?}: {result}");

        self.play([Sound::Speech(format!("{count}d{} roll", kind.sides()))]);
        tell(self, dice::Phase::Rolling, Some(kind), count, 0);
        self.play([Sound::Clip(sound.into())]);
        tell(self, dice::Phase::Result, Some(kind), count, result);
        self.play([Sound::Speech(result.to_string())]);
    }

    /// Answers a question like a magic eight ball: asks for the question, waits until it
    /// is asked, and answers something. What was asked plays no role.
    fn eight_ball(&mut self) {
        /// The message to the controller: the phase, and the wording of the answer.
        fn message(phase: u8, wording: u8) -> [u8; 2] {
            [phase, wording]
        }

        self.tell(Action::Scenario(Scenario::EightBall), &message(0, 0));
        self.say(Phrase::EightBallListening);
        thread::sleep(QUESTION_PAUSE);

        if !self.hear_speech() {
            log::info!("eight ball: no question");
            self.say(Phrase::EightBallNoQuestion);
            return;
        }

        if let Some((number, text)) = self.wording(Phrase::EightBall) {
            log::info!("eight ball: wording {number}");

            self.tell(Action::Scenario(Scenario::EightBall), &message(2, number));
            self.play([Sound::Speech(text.into())]);
        }
    }

    /// Runs the routine of a scenario, to its end.
    fn scenario(&mut self, scenario: Scenario, detail: u8) {
        let phrase = match scenario {
            Scenario::EightBall => return self.eight_ball(),
            Scenario::CurrentTime => return self.current_time(),
            Scenario::WhatsThis => return self.whats_this(),
            Scenario::FaceDetect if detail == 0 => return self.face(FaceSearch::Recognize),
            Scenario::FaceDetect if detail == 1 => return self.face(FaceSearch::Learn),
            Scenario::FaceDetectForget => return self.forget_face(),
            Scenario::SettingsActivity => {
                return self.set_activity(settings::activity_of_detail(detail));
            }
            Scenario::Shutdown => self.shut_down(ShutdownReason::Command),
            Scenario::GasModule => return self.air_quality(),
            Scenario::VoiceControl => return self.voice_move(detail),
            Scenario::Dance => return self.dance(),
            Scenario::IrTrain => return self.learn_remote(),
            Scenario::IrForget => return self.forget_remote(),
            Scenario::IrForgetAll => return self.forget_remotes(),
            Scenario::IrList => return self.list_remotes(),
            Scenario::PhoneListNotifs
            | Scenario::PhoneWhatsPlaying
            | Scenario::PhoneNextSong
            | Scenario::PhonePrevSong
            | Scenario::PhonePlayMusic
            | Scenario::PhoneStopMusic => return self.phone_routine(scenario),
            Scenario::IntruderDetectionOn => return self.arm_alarm(scenario, true),
            Scenario::IntruderDetectionOff => return self.arm_alarm(scenario, false),
            Scenario::TempHumModule => return self.climate(),
            Scenario::TempHumScaleCelsius => return self.set_scale(scenario, Scale::Celsius),
            Scenario::TempHumScaleFahrenheit => {
                return self.set_scale(scenario, Scale::Fahrenheit);
            }
            Scenario::TempHumScaleKelvin => return self.set_scale(scenario, Scale::Kelvin),
            Scenario::LedTurnOn => return self.lights(scenario, Lights::turn_on),
            Scenario::LedTurnOff => return self.lights(scenario, Lights::turn_off),
            Scenario::LedStrobe => return self.lights(scenario, Lights::strobe),
            Scenario::LedBreathe => return self.lights(scenario, Lights::breathe),
            Scenario::LedFaster => return self.lights(scenario, Lights::faster),
            Scenario::LedSlower => return self.lights(scenario, Lights::slower),
            // As in the C++ firmware: the "missing" phrase, but not marked as missing.
            Scenario::LedModule => {
                return self.say_lights(scenario, Phrase::LEDModuleMissingPhrases, false);
            }
            Scenario::DiceRoll => return self.dice(dice::Kind::from_detail(detail)),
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
