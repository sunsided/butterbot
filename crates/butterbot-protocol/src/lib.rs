//! Wire format of the Bluetooth link between the `CircuitMess` `ButterBot` and its controller.
//!
//! The C++ firmware sends its structs as they lie in memory, so this crate reproduces the
//! layout the compiler of the robot gives them: little-endian, 32-bit `int` and `size_t`,
//! enums without a fixed type as `int`. A test checks the numbers against that compiler.
//!
//! - Robot to controller: a [`Message`], sent as a notification.
//! - Controller to robot: a [`Command`], written to a characteristic.
//!
//! Ported from the firmware of `CircuitMess` (MIT, Copyright (c) 2026 `CircuitMess` d.o.o.); the
//! notice is in `LICENSE-CircuitMess.md` at the root of the repository.

#![forbid(unsafe_code)]

pub mod feed;
mod steering;

/// UUID of the service that carries the link, in the byte order of the Bluetooth stack
/// (least significant byte first).
pub const SERVICE_UUID: [u8; 16] = [
    0x19, 0x08, 0x79, 0xbc, 0x80, 0xbd, 0x40, 0x44, 0x91, 0x98, 0x51, 0x82, 0xe7, 0xca, 0x85, 0x36,
];

/// UUID of the characteristic the controller writes [`Command`]s to, least significant byte
/// first.
pub const COMMAND_UUID: [u8; 16] = [
    0x9e, 0xca, 0xdc, 0x24, 0x0e, 0xe5, 0xa9, 0xe0, 0x93, 0xf3, 0xa3, 0xb5, 0x02, 0x00, 0x40, 0x6e,
];

/// UUID of the characteristic that notifies [`Message`]s, least significant byte first.
pub const MESSAGE_UUID: [u8; 16] = [
    0x9e, 0xca, 0xdc, 0x24, 0x0e, 0xe5, 0xa9, 0xe0, 0x93, 0xf3, 0xa3, 0xb5, 0x03, 0x00, 0x40, 0x6e,
];

/// Defines an enum whose values are numbered from zero on the wire.
macro_rules! wire_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$variant_meta:meta])* $variant:ident,)+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[repr(u8)]
        pub enum $name {
            $($(#[$variant_meta])* $variant,)+
        }

        impl $name {
            /// All values, in the order of their numbers.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];

            /// The value with the given number, if there is one.
            #[must_use]
            pub fn from_wire(number: u32) -> Option<Self> {
                Self::ALL.get(usize::try_from(number).ok()?).copied()
            }

            /// The number of the value.
            #[must_use]
            pub fn to_wire(self) -> u32 {
                u32::from(self as u8)
            }
        }
    };
}

wire_enum! {
    /// What the robot is doing in general.
    State {
        /// On its own: wandering, rambling, reacting to its surroundings.
        Idle,
        /// Listening for a voice command.
        Listen,
        /// Carrying out a [`Scenario`].
        Scenario,
        /// Driven from the controller.
        Rc,
    }
}

wire_enum! {
    /// What happens while the robot is on its own.
    Idle {
        /// Nothing in particular.
        None,
        /// Driving around.
        Wander,
        /// Talking to itself.
        Ramble,
        /// Saw a person.
        Person,
        /// Was poked from the controller.
        Poke,
        /// Was called to the controller.
        Summon,
        /// Fell over.
        Fall,
        /// Lies upside down.
        UpsideDown,
        /// Was picked up.
        PickUp,
        /// Was shaken.
        Shake,
        /// A module was plugged in or removed.
        ModuleChange,
        /// The air quality changed.
        Gas,
        /// The intruder detection saw movement.
        Intruder,
        /// The battery is low.
        BatteryLow,
        /// Charging started.
        Charging,
        /// The battery is full.
        ChargingFull,
        /// The phone got a notification.
        PhoneNotif,
        /// The phone connected or disconnected.
        PhoneConnect,
        /// Saw an object.
        Observe,
        /// The gas sensor starts its calibration.
        GasConfigureStart,
        /// The gas sensor finished its calibration.
        GasConfigureEnd,
        /// Report of the battery level.
        BatteryLevel,
        /// Was muted or unmuted.
        ShutUp,
        /// Cannot drive right now.
        CantMove,
        /// A setting was changed.
        SettingsChange,
        /// Report of all settings.
        SettingsSync,
    }
}

wire_enum! {
    /// What the robot does on request: by voice command or from the controller.
    Scenario {
        /// Read the phone notifications aloud.
        ReadNotifs,
        /// Answer a yes-or-no question like a magic eight ball.
        EightBall,
        /// Tell a fact.
        Fact,
        /// Tell a joke.
        Joke,
        /// Asked to pass the butter.
        PassTheButter,
        /// React to being sworn at.
        Profanity,
        /// Told what its purpose is.
        YouPassButter,
        /// Roll dice; the data is the kind of dice.
        DiceRoll,
        /// Tell the time.
        CurrentTime,
        /// Drive; the data is the direction.
        VoiceControl,
        /// Dance.
        Dance,
        /// Look for a face; the data is the phase (detect or remember).
        FaceDetect,
        /// Forget the remembered face.
        FaceDetectForget,
        /// Learn an infrared command.
        IrTrain,
        /// Forget one infrared command.
        IrForget,
        /// Forget all infrared commands.
        IrForgetAll,
        /// List the learned infrared commands.
        IrList,
        /// Send a learned infrared command.
        IrAction,
        /// Something about the LED module.
        LedModule,
        /// Switch the LED module on.
        LedTurnOn,
        /// Switch the LED module off.
        LedTurnOff,
        /// Make the LED module strobe.
        LedStrobe,
        /// Make the LED module breathe.
        LedBreathe,
        /// Speed the LED effect up.
        LedFaster,
        /// Slow the LED effect down.
        LedSlower,
        /// Report the air quality.
        GasModule,
        /// Report temperature and humidity.
        TempHumModule,
        /// Report temperatures in degrees Celsius.
        TempHumScaleCelsius,
        /// Report temperatures in degrees Fahrenheit.
        TempHumScaleFahrenheit,
        /// Report temperatures in kelvin.
        TempHumScaleKelvin,
        /// Start watching for intruders.
        IntruderDetectionOn,
        /// Stop watching for intruders.
        IntruderDetectionOff,
        /// Switch off.
        Shutdown,
        /// A phone feature was asked for without a phone.
        PhoneNotConnected,
        /// List the phone notifications.
        PhoneListNotifs,
        /// Tell what the phone is playing.
        PhoneWhatsPlaying,
        /// Skip to the next song on the phone.
        PhoneNextSong,
        /// Go back to the previous song on the phone.
        PhonePrevSong,
        /// Start the music on the phone.
        PhonePlayMusic,
        /// Stop the music on the phone.
        PhoneStopMusic,
        /// Name the object in front of the camera.
        WhatsThis,
        /// Set how active the robot is; the data is the level.
        SettingsActivity,
    }
}

wire_enum! {
    /// What happens while the robot is driven from the controller.
    Rc {
        /// Report of whether the camera feed runs.
        FeedStatus,
    }
}

wire_enum! {
    /// How the front distance sensor is used.
    FrontSensorMode {
        /// Ignored.
        Off,
        /// Stops the robot before obstacles.
        On,
    }
}

wire_enum! {
    /// How the bottom distance sensor is used.
    BottomSensorMode {
        /// Ignored.
        Off,
        /// Less sensitive, for dark or uneven surfaces.
        Reduced,
        /// Stops the robot at edges.
        On,
    }
}

wire_enum! {
    /// How much the robot does on its own.
    ActivityMode {
        /// Nothing.
        Off,
        /// Little.
        Chill,
        /// The usual amount.
        Active,
        /// A lot.
        Hyper,
    }
}

/// Length of the header of a [`Message`]: state, action and payload length, four bytes each.
pub const HEADER_LEN: usize = 12;

/// A message has to be shorter than this, header included; the C++ firmware drops longer
/// ones.
pub const MAX_MESSAGE_LEN: usize = 256;

/// What the robot is doing, in detail. Each kind belongs to one [`State`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    /// On its own.
    Idle(Idle),
    /// Listening for a voice command.
    Listen,
    /// Carrying out a scenario.
    Scenario(Scenario),
    /// Driven from the controller.
    Rc(Rc),
}

impl Action {
    /// The state the action belongs to.
    #[must_use]
    pub fn state(self) -> State {
        match self {
            Self::Idle(_) => State::Idle,
            Self::Listen => State::Listen,
            Self::Scenario(_) => State::Scenario,
            Self::Rc(_) => State::Rc,
        }
    }

    /// The number of the action within its state.
    fn to_wire(self) -> u32 {
        match self {
            Self::Idle(idle) => idle.to_wire(),
            Self::Listen => 0,
            Self::Scenario(scenario) => scenario.to_wire(),
            Self::Rc(rc) => rc.to_wire(),
        }
    }

    /// The action with the given number in the given state.
    fn from_wire(state: State, number: u32) -> Option<Self> {
        Some(match state {
            State::Idle => Self::Idle(Idle::from_wire(number)?),
            State::Listen => Self::Listen,
            State::Scenario => Self::Scenario(Scenario::from_wire(number)?),
            State::Rc => Self::Rc(Rc::from_wire(number)?),
        })
    }
}

/// The message would not be shorter than [`MAX_MESSAGE_LEN`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLong;

impl core::fmt::Display for TooLong {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("message is too long for the controller link")
    }
}

impl std::error::Error for TooLong {}

/// What the robot tells its controller: what it is doing, with details that depend on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// What the robot is doing.
    pub action: Action,
    /// Details of the action; their format depends on it. May be empty.
    pub payload: Vec<u8>,
}

impl Message {
    /// A message without details.
    #[must_use]
    pub fn new(action: Action) -> Self {
        Self {
            action,
            payload: Vec::new(),
        }
    }

    /// The bytes of the message.
    ///
    /// # Errors
    ///
    /// Fails if the message is too long to be sent.
    pub fn encode(&self) -> Result<Vec<u8>, TooLong> {
        let payload_len = u32::try_from(self.payload.len()).map_err(|_| TooLong)?;

        if HEADER_LEN + self.payload.len() >= MAX_MESSAGE_LEN {
            return Err(TooLong);
        }

        let mut bytes = Vec::with_capacity(HEADER_LEN + self.payload.len());
        bytes.extend_from_slice(&self.action.state().to_wire().to_le_bytes());
        bytes.extend_from_slice(&self.action.to_wire().to_le_bytes());
        bytes.extend_from_slice(&payload_len.to_le_bytes());
        bytes.extend_from_slice(&self.payload);

        Ok(bytes)
    }

    /// Reads a message, as the controller does. `None` if the bytes are not a message.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let state = State::from_wire(read_u32(bytes, 0)?)?;
        let action = Action::from_wire(state, read_u32(bytes, 4)?)?;
        let payload_len = usize::try_from(read_u32(bytes, 8)?).ok()?;
        let payload = bytes.get(HEADER_LEN..)?.get(..payload_len)?.to_vec();

        Some(Self { action, payload })
    }
}

/// The position of the joystick of the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drive {
    /// Left (-100) to right (100).
    pub x: i8,
    /// Backward (-100) to forward (100).
    pub y: i8,
}

/// The settings of the robot that the controller can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// Use of the front distance sensor.
    pub front_sensor: FrontSensorMode,
    /// Use of the bottom distance sensor.
    pub bottom_sensor: BottomSensorMode,
    /// How much the robot does on its own.
    pub activity: ActivityMode,
}

impl Settings {
    /// Length of the settings on the wire.
    pub const LEN: usize = 3;

    /// The bytes of the settings, as used in commands and in the settings report.
    #[must_use]
    pub fn encode(self) -> [u8; Self::LEN] {
        [
            self.front_sensor as u8,
            self.bottom_sensor as u8,
            self.activity as u8,
        ]
    }

    /// Reads settings. `None` if there are too few bytes or a value is unknown.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        Some(Self {
            front_sensor: FrontSensorMode::from_wire(u32::from(*bytes.first()?))?,
            bottom_sensor: BottomSensorMode::from_wire(u32::from(*bytes.get(1)?))?,
            activity: ActivityMode::from_wire(u32::from(*bytes.get(2)?))?,
        })
    }
}

/// The Wi-Fi network of the controller, over which the camera feed is sent.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Network {
    /// The name of the network, padded with zeros.
    pub ssid: [u8; Self::FIELD_LEN],
    /// The password of the network, padded with zeros.
    pub password: [u8; Self::FIELD_LEN],
}

impl core::fmt::Debug for Network {
    /// Shows the name of the network, but not its password: this ends up in logs.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Network")
            .field("ssid", &String::from_utf8_lossy(self.ssid()))
            .finish_non_exhaustive()
    }
}

impl Network {
    /// Length of the name and of the password on the wire.
    pub const FIELD_LEN: usize = 16;

    /// The name of the network.
    #[must_use]
    pub fn ssid(&self) -> &[u8] {
        until_zero(&self.ssid)
    }

    /// The password of the network.
    #[must_use]
    pub fn password(&self) -> &[u8] {
        until_zero(&self.password)
    }
}

/// The part of a padded field before the first zero.
fn until_zero(field: &[u8]) -> &[u8] {
    field.split(|&byte| byte == 0).next().unwrap_or(field)
}

/// What the controller tells the robot to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Hand control to the controller, with the network for the camera feed.
    EnterRc(Network),
    /// End control from the controller.
    ExitRc,
    /// Listen for a voice command.
    Listen,
    /// Come to the controller.
    Summon,
    /// Stop or resume talking.
    ShutUp,
    /// React to a poke.
    Poke,
    /// Drive as the joystick says.
    Drive(Drive),
    /// Play a sound while driven from the controller.
    RcSound,
    /// Carry out a scenario, with its detail (0 if it has none).
    Scenario(Scenario, u8),
    /// Change the settings.
    Settings(Settings),
}

impl Command {
    /// The number of the command on the wire.
    fn number(&self) -> u32 {
        match self {
            Self::EnterRc(_) => 0,
            Self::ExitRc => 1,
            Self::Listen => 2,
            Self::Summon => 3,
            Self::ShutUp => 4,
            Self::Poke => 5,
            Self::Drive(_) => 6,
            Self::RcSound => 7,
            Self::Scenario(..) => 8,
            Self::Settings(_) => 9,
        }
    }

    /// Reads a command. `None` if the bytes are not a complete command the robot knows.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let details = bytes.get(4..)?;

        Some(match read_u32(bytes, 0)? {
            0 => Self::EnterRc(Network {
                ssid: details.get(..Network::FIELD_LEN)?.try_into().ok()?,
                password: details
                    .get(Network::FIELD_LEN..2 * Network::FIELD_LEN)?
                    .try_into()
                    .ok()?,
            }),
            1 => Self::ExitRc,
            2 => Self::Listen,
            3 => Self::Summon,
            4 => Self::ShutUp,
            5 => Self::Poke,
            6 => Self::Drive(Drive {
                x: i8::from_le_bytes([*details.first()?]),
                y: i8::from_le_bytes([*details.get(1)?]),
            }),
            7 => Self::RcSound,
            8 => Self::Scenario(
                Scenario::from_wire(read_u32(details, 0)?)?,
                *details.get(4)?,
            ),
            9 => Self::Settings(Settings::decode(details)?),
            _ => return None,
        })
    }

    /// The bytes of the command, as the controller sends them.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = self.number().to_le_bytes().to_vec();

        match self {
            Self::EnterRc(network) => {
                bytes.extend_from_slice(&network.ssid);
                bytes.extend_from_slice(&network.password);
            }
            Self::Drive(drive) => {
                bytes.extend_from_slice(&drive.x.to_le_bytes());
                bytes.extend_from_slice(&drive.y.to_le_bytes());
            }
            Self::Scenario(scenario, data) => {
                bytes.extend_from_slice(&scenario.to_wire().to_le_bytes());
                bytes.push(*data);
            }
            Self::Settings(settings) => bytes.extend_from_slice(&settings.encode()),
            Self::ExitRc
            | Self::Listen
            | Self::Summon
            | Self::ShutUp
            | Self::Poke
            | Self::RcSound => {}
        }

        bytes
    }
}

/// Reads a little-endian 32-bit number at an offset. `None` if the bytes end before it.
fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let field = bytes.get(offset..)?.get(..4)?;

    Some(u32::from_le_bytes(field.try_into().ok()?))
}
