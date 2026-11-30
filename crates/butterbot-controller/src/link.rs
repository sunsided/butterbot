//! How the controller finds the robot and builds the link to it: the order of the steps of
//! `BLE::GAP`, `BLE::Client` and `Com` of the C++ firmware, without the radio.
//!
//! ```mermaid
//! stateDiagram-v2
//!     Idle --> Scanning: Connect
//!     Scanning --> Stopping: Found
//!     Scanning --> Idle: ScanEnded (Failed)
//!     Stopping --> Connecting: ScanEnded
//!     Connecting --> Connected: Secured
//!     Connecting --> Idle: Closed (Failed)
//!     Connected --> Idle: Closed (Lost)
//! ```
//!
//! While the link comes up, the controller also asks for a larger MTU, looks for the
//! service of the robot and subscribes to its messages. The link is ready once it is both
//! encrypted and subscribed; the two can finish in either order.

/// The name the robot advertises.
pub const ROBOT_NAME: &str = "CircuitMess Butter Bot";

/// How long one scan for the robot takes, in seconds.
pub const SCAN_SECONDS: u32 = 10;

/// The MTU the controller offers.
pub const MTU: u16 = 500;

/// The passkey both devices are set to. With no input or output on either side it is not
/// asked for; it is here because the C++ firmware sets it.
pub const PASSKEY: u32 = 123_456;

/// Whether a complete advertised name is the one of the robot.
///
/// The C++ firmware compares only as many bytes as the shorter of the two has, so a device
/// called `C` would pass; this asks for the whole name.
#[must_use]
pub fn is_robot(advertised_name: &[u8]) -> bool {
    advertised_name.starts_with(ROBOT_NAME.as_bytes())
}

/// Something the radio reported, or the wish to connect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The controller shall look for the robot.
    Connect,
    /// The radio took the settings of the scan.
    ScanReady,
    /// The scan saw the robot.
    Found,
    /// The scan is over: stopped or timed out.
    ScanEnded,
    /// A device is connected.
    LinkUp,
    /// The link is open for requests.
    Opened,
    /// The MTU is agreed on.
    MtuSet,
    /// The search for the service of the robot is over.
    Searched,
    /// The radio hands on the messages of the robot.
    Registered,
    /// The link is encrypted.
    Secured,
    /// The link is gone, or could not be opened.
    Closed,
}

/// What the radio has to do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Set up the scan.
    SetScan,
    /// Scan for [`SCAN_SECONDS`].
    StartScan,
    /// Stop the scan.
    StopScan,
    /// Connect to the robot the scan saw.
    Open,
    /// Disconnect the device that just connected: nobody asked for it.
    Drop,
    /// Encrypt the link, which pairs the devices if they are not bonded.
    Encrypt,
    /// Ask for the larger MTU.
    AskMtu,
    /// Look for the service of the robot.
    Search,
    /// Find the two characteristics and register for the messages of the robot.
    Register,
    /// Tell the robot to send its messages, and tell the firmware that the link is ready.
    Subscribe,
    /// Tell the firmware what became of the link.
    Tell(Status),
}

/// What became of the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// No robot was found, or the link to it did not come up.
    Failed,
    /// The link is encrypted and the robot sends its messages.
    Ready,
    /// A link that was ready is gone.
    Lost,
}

/// Where the controller is on its way to the robot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum State {
    /// Not looking.
    #[default]
    Idle,
    /// Scanning for the robot.
    Scanning,
    /// The robot was seen; the scan is being stopped.
    Stopping,
    /// Connecting to the robot and securing the link.
    Connecting,
    /// The link is encrypted.
    Connected,
}

/// The way to the robot, step by step.
#[derive(Debug, Clone, Default)]
pub struct Link {
    /// Where the controller is.
    state: State,
    /// Whether the radio hands on the messages of the robot.
    registered: bool,
    /// Whether the firmware was told that the link is ready.
    ready: bool,
}

impl Link {
    /// A controller that is not looking for the robot.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the link is encrypted and the robot sends its messages.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.ready
    }

    /// Takes what happened and returns what the radio has to do, if anything.
    pub fn on(&mut self, event: Event) -> Option<Action> {
        match (self.state, event) {
            (State::Idle, Event::Connect) => {
                self.state = State::Scanning;
                Some(Action::SetScan)
            }
            (State::Scanning, Event::ScanReady) => Some(Action::StartScan),
            (State::Scanning, Event::Found) => {
                self.state = State::Stopping;
                Some(Action::StopScan)
            }
            (State::Scanning, Event::ScanEnded) => {
                self.state = State::Idle;
                Some(Action::Tell(Status::Failed))
            }
            (State::Stopping, Event::ScanEnded) => {
                self.state = State::Connecting;
                Some(Action::Open)
            }
            (State::Connecting, Event::LinkUp) => Some(Action::Encrypt),
            (_, Event::LinkUp) => Some(Action::Drop),
            (State::Connecting | State::Connected, Event::Opened) => Some(Action::AskMtu),
            (State::Connecting | State::Connected, Event::MtuSet) => Some(Action::Search),
            (State::Connecting | State::Connected, Event::Searched) => Some(Action::Register),
            (State::Connecting | State::Connected, Event::Registered) => {
                self.registered = true;
                self.subscribe()
            }
            (State::Connecting, Event::Secured) => {
                self.state = State::Connected;
                self.subscribe()
            }
            (State::Connecting | State::Connected, Event::Closed) => Some(self.close()),
            _ => None,
        }
    }

    /// Subscribes once the link is both encrypted and registered.
    fn subscribe(&mut self) -> Option<Action> {
        let now = self.state == State::Connected && self.registered && !self.ready;

        self.ready |= now;
        now.then_some(Action::Subscribe)
    }

    /// Forgets the link and says whether one was lost or never came up.
    fn close(&mut self) -> Action {
        let status = if self.ready {
            Status::Lost
        } else {
            Status::Failed
        };

        *self = Self::new();

        Action::Tell(status)
    }
}
