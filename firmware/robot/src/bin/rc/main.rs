//! Phase 4, third step: remote control.
//!
//! When the controller starts remote control, the robot joins its Wi-Fi network, starts the
//! camera feed and reports whether it runs. The controller then opens its remote-control
//! screen and sends the joystick position, which the robot turns into motor speeds.
//!
//! ```mermaid
//! stateDiagram-v2
//!     [*] --> Idle
//!     Idle --> Driving: EnterRc, network joined
//!     Driving --> Idle: ExitRc
//!     Driving --> Idle: controller or network lost
//! ```
//!
//! The motors only run while driving, and stop on every way out of it. Their speed is
//! scaled down to [`SPEED_LIMIT`], because this build is for checks on a desk.

use butterbot_base_board::{BaseBoard, Event as BaseEvent, MAX_EVENTS, MOTOR_KEEP_ALIVE_MS};
use butterbot_firmware::camera::Camera;
use butterbot_firmware::diagnostics::free_internal_ram;
use butterbot_firmware::feed::{Feed, SharedCamera};
use butterbot_firmware::link::{Channel, Event, Link};
use butterbot_firmware::station::Station;
use butterbot_protocol::{Action, Command, Drive, Idle, Message, Network, Rc};
use esp_idf_svc::bt::BtDriver;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::PinDriver;
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys;
use std::error::Error;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Speed of the main I²C bus.
const I2C_KILOHERTZ: u32 = 400;

/// Motor speed this build commands at full speed, of 100. The C++ firmware drives at 100.
const SPEED_LIMIT: i8 = 60;

/// Interval of the repeated motor command. The base board stops the motors by itself when
/// the command stays away for twice as long.
const KEEP_ALIVE: Duration = Duration::from_millis(MOTOR_KEEP_ALIVE_MS as u64);

/// The base board on the main I²C bus.
type Base = BaseBoard<I2cDriver<'static>>;

/// The robot under remote control.
struct Remote {
    /// The link to the controller.
    link: Arc<Link>,
    /// The Wi-Fi station.
    station: Station,
    /// The base board with the motors.
    base: Base,
    /// The camera; `None` if it did not start.
    camera: Option<SharedCamera>,
    /// The camera feed to the controller, while it runs.
    feed: Option<Feed>,
    /// Whether the controller drives the robot right now.
    driving: bool,
    /// The speeds the motors are commanded to, left and right.
    speeds: (i8, i8),
}

impl Remote {
    /// Reacts to an event of the link.
    fn handle(&mut self, event: &Event) {
        match event {
            Event::Command(Command::EnterRc(network)) => self.enter(network),
            Event::Command(Command::ExitRc) | Event::Disconnected(Channel::Controller) => {
                log::info!("{event:?}");
                self.exit();
            }
            Event::Command(Command::Drive(drive)) if self.driving => self.drive(*drive),
            // What the phone sends is private and none of this binary's business.
            Event::PhoneData(_) => {}
            _ => log::info!("{event:?}"),
        }
    }

    /// Joins the network of the controller and tells it that no camera feed will come.
    fn enter(&mut self, network: &Network) {
        log::info!("joining \"{}\"", String::from_utf8_lossy(network.ssid()));

        match self.station.join(network) {
            Ok(address) => log::info!("joined as {address}"),
            Err(error) => {
                log::error!("cannot join: {error}");
                return;
            }
        }

        self.driving = true;

        self.feed = self.camera.as_ref().and_then(|camera| {
            Feed::start(Arc::clone(camera))
                .inspect_err(|error| log::error!("cannot start the camera feed: {error}"))
                .ok()
        });

        let feed_status = Message {
            action: Action::Rc(Rc::FeedStatus),
            payload: vec![u8::from(self.feed.is_some())],
        };

        if let Err(error) = self.link.send(&feed_status) {
            log::error!("cannot report the feed status: {error}");
        }
    }

    /// Ends remote control: stops the motors, leaves the network and tells the controller
    /// that the robot is idle again. The controller waits for that before it takes input.
    fn exit(&mut self) {
        self.driving = false;
        self.set_speeds((0, 0));
        self.feed = None;
        self.station.leave();

        // Fails when the controller is the reason for the exit, because it is gone.
        if let Err(error) = self.link.send(&Message::new(Action::Idle(Idle::None))) {
            log::info!("controller not told about the end of remote control: {error}");
        }
    }

    /// Takes a new joystick position.
    fn drive(&mut self, drive: Drive) {
        let (left, right) = drive.motor_speeds();
        let speeds = (scale(left), scale(right));

        if speeds != self.speeds {
            log::info!("{drive:?}: motors {speeds:?}");
        }

        self.set_speeds(speeds);
    }

    /// Commands the motors.
    fn set_speeds(&mut self, speeds: (i8, i8)) {
        self.speeds = speeds;

        if let Err(error) = self.base.set_motors(speeds.0, speeds.1) {
            log::error!("cannot command the motors: {error:?}");
        }
    }

    /// Runs between events: repeats the motor command, and ends remote control when the
    /// network is gone.
    fn tick(&mut self) {
        if self.driving && !self.station.is_joined() {
            log::warn!("network lost");
            self.exit();
        }

        if self.speeds != (0, 0) {
            self.set_speeds(self.speeds);
        }

        self.log_base_events();
    }

    /// Logs what the base board reports, such as a change at a proximity sensor.
    fn log_base_events(&mut self) {
        let mut events = [BaseEvent::Unknown([0; BaseEvent::WIRE_LEN]); MAX_EVENTS];

        match self.base.read_events(&mut events) {
            Ok(count) => {
                for event in &events[..count] {
                    log::info!("base board: {event:?}");
                }
            }
            Err(error) => log::error!("cannot read the base board events: {error:?}"),
        }
    }
}

/// Scales a motor speed of the C++ firmware down so that its full speed becomes
/// [`SPEED_LIMIT`]. Both motors keep their ratio, and with it the curve the robot drives.
fn scale(speed: i8) -> i8 {
    let scaled = i16::from(speed) * i16::from(SPEED_LIMIT) / 100;

    i8::try_from(scaled).unwrap_or(0)
}

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;
    let (wifi_modem, bluetooth_modem) = peripherals.modem.split();

    let config = I2cConfig::new().baudrate(I2C_KILOHERTZ.kHz().into());
    let bus = I2cDriver::new(peripherals.i2c0, pins.gpio47, pins.gpio48, &config)?;
    let mut base = BaseBoard::new(bus);

    // The camera driver configures the sensor over the bus above. Remote control works
    // without a camera; the controller then shows no picture.
    let camera = Camera::start(PinDriver::output(pins.gpio18)?)
        .inspect_err(|error| log::error!("no camera: {error}"))
        .ok()
        .map(|camera| Arc::new(Mutex::new(camera)));

    // The reset stops the motors, whatever ran before.
    base.reset(&mut FreeRtos)
        .map_err(|error| format!("base board: {error:?}"))?;

    // Never `take()`: it erases the partition when it is full or has a newer format, and
    // the partition holds the bonds and settings of the stock firmware.
    let nvs = EspDefaultNvsPartition::take_with(false)?;
    let driver = Arc::new(BtDriver::new(bluetooth_modem, Some(nvs))?);
    let (link, events) = Link::start(driver)?;
    let station = Station::new(wifi_modem, EspSystemEventLoop::take()?)?;

    let mut remote = Remote {
        link,
        station,
        base,
        camera,
        feed: None,
        driving: false,
        speeds: (0, 0),
    };

    log::info!(
        "remote control ready, motors limited to {SPEED_LIMIT} of 100; {} bytes of internal RAM free",
        free_internal_ram()
    );

    loop {
        match events.recv_timeout(KEEP_ALIVE) {
            Ok(event) => remote.handle(&event),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        remote.tick();
    }

    remote.exit();

    Ok(())
}
