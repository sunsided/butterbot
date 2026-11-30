//! The firmware of the controller: the intro, the pairing screen while the controller
//! looks for the robot, the home screen while the link is ready, and the settings.
//!
//! With a long press of its button the controller drives the robot and shows the
//! pictures of its camera, which arrive over a Wi-Fi network of the controller.

//!
//! As the C++ firmware, it switches the controller off when the battery is empty, and
//! after the time without a button that the settings name.

use butterbot_behaviour::battery::{Charge, Level};
use butterbot_controller::actions::{Choice, Menu};
use butterbot_controller::buttons::{Button, Context, Debounce, Edge, Effect, Home as Buttons};
use butterbot_controller::keys::Keys;
use butterbot_controller::lamps::{self, Lamp, Pattern};
use butterbot_controller::link::Status;
use butterbot_controller::settings::{Edit, Editor, Row, Settings, Theme};
use butterbot_controller::stage::{Change, Stage};
use butterbot_controller::windows::{describe, follows_updates};
use butterbot_controller_firmware::board::Board;
use butterbot_controller_firmware::feed::Feed;
use butterbot_controller_firmware::home::Home;
use butterbot_controller_firmware::lights::{Light, Lights};
use butterbot_controller_firmware::link::{Link, Report};
use butterbot_controller_firmware::movie::Movie;
use butterbot_controller_firmware::network::{AccessPoint, Presence};
use butterbot_controller_firmware::pictures::{Pictures, ROOT};
use butterbot_controller_firmware::power;
use butterbot_controller_firmware::remote::Remote;
use butterbot_controller_firmware::screen::Screen;
use butterbot_controller_firmware::settings::Settings as SettingsScreen;
use butterbot_controller_firmware::store::Store;
use butterbot_controller_firmware::top_bar::TopBar;
use butterbot_controller_firmware::ui::{self, Page};
use butterbot_protocol::{Action, Command, Drive, Idle, Message};
use esp_idf_svc::bt::BtDriver;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::fs::spiffs::Spiffs;
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::io::vfs::MountedSpiffs;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys::{self, lvgl};
use std::error::Error;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Instant;

/// Time between two readings of the battery, in ms.
const BATTERY_EVERY_MS: u32 = 200;

/// Longest time between two looks at the buttons, in ms: their contacts have to hold for
/// 5 ms to count.
const BUTTONS_EVERY_MS: u32 = 5;

/// Where the Wi-Fi light is among the lights with a pattern.
const WIFI: usize = 0;

/// Where the big green light is among the lights with a pattern.
const BIG_GREEN: usize = 1;

/// Where the battery light is among the lights with a pattern.
const BATTERY: usize = 2;

/// The robot gets a new position of the joystick at most this often during remote control,
/// in ms.
const DRIVE_EVERY_MS: u32 = 100;

/// The picture for the settings in the archive of pairing.
const SETTINGS_ICON: &str = "/settings.bin";

/// How far the moving picture of pairing sits above the top of the screen, in pixels.
const PAIRING_LIFT: i32 = 8;

/// Black, the background of the intro and of pairing.
const BLACK: [u8; 3] = [0, 0, 0];

/// A moving picture on a page of its own. The movie stops before the page goes.
struct Cinema {
    /// The moving picture.
    movie: Option<Movie>,
    /// What it is drawn on.
    page: Page,
}

/// What is on the display.
enum Shown {
    /// The intro, once after the start.
    Intro(Cinema),
    /// The moving picture of pairing, while the controller looks for the robot.
    Pairing(#[expect(dead_code, reason = "held only to keep it on the display")] Cinema),
    /// Nothing, for the moment between two screens: the old one has to go before its
    /// pictures do.
    Nothing,
    /// The home screen, while the link is ready.
    Home(Box<AtHome>),
    /// The settings, until the joystick is clicked.
    Settings(Box<AtSettings>),
    /// The picture of the camera of the robot, while the controller drives it.
    Remote(Box<AtRemote>),
}

/// The screen of remote control with what it needs.
struct AtRemote {
    /// The screen.
    screen: Remote,
    /// Receives the pictures. `None` if it could not start; driving works without.
    feed: Option<Feed>,
    /// The position of the joystick the robot last got.
    sent: Drive,
    /// When the robot last got a position, in ms.
    sent_ms: u32,
    /// Whether the button that ends remote control went down on this screen. The
    /// release of the hold that started remote control does not end it.
    leaving: bool,
}

/// The home screen with what decides what it shows.
struct AtHome {
    /// The screen.
    screen: Home,
    /// Which window is shown for what the robot does.
    stage: Stage,
    /// What the buttons do.
    buttons: Buttons,
    /// Where the focus is in the list of actions, while the list is on screen.
    menu: Option<Menu>,
    /// The entry the list of actions had in focus when it last went.
    last_action: usize,
    /// Whether the settings were chosen in the list of actions.
    wants_settings: bool,
}

/// The settings screen with what decides what it shows.
struct AtSettings {
    /// The screen.
    screen: SettingsScreen,
    /// The settings as changed so far, and the line in focus.
    editor: Editor,
    /// The joystick as keys.
    keys: Keys,
}

/// What the robot last told about itself, for a home screen that is built anew.
#[derive(Default)]
struct Seen {
    /// The level of its battery and whether it charges.
    battery: Option<(u8, Charge)>,
    /// Whether it keeps quiet.
    muted: bool,
}

/// The controller between its parts: what is on the display, the link and the settings.
struct App {
    /// What is on the display. Dropped before the pictures it shows.
    shown: Shown,
    /// The pictures of the screen on the display.
    pictures: Pictures,
    /// The display.
    screen: Screen,
    /// The lights and the backlight.
    lights: Lights,
    /// The link to the robot.
    link: Arc<Link>,
    /// Where the settings are kept.
    store: Store,
    /// The settings.
    settings: Settings,
    /// Whether the link to the robot is ready.
    connected: bool,
    /// What the robot last told about itself.
    seen: Seen,
    /// The level of the battery of the controller.
    level: Level,
    /// When a button was last pressed or let go, in ms.
    active_ms: u32,
    /// The Wi-Fi network for the pictures of the camera.
    access_point: AccessPoint,
    /// What the Wi-Fi light, the big green light and the battery light do.
    lamps: [Lamp; 3],
    /// Whether each of them is on right now.
    lit: [bool; 3],
}

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let Board {
        mut lights,
        screen,
        mut battery,
        mut stick,
        buttons,
        modem,
        ..
    } = Board::start(Peripherals::take()?)?;
    // Never erased, whatever its state: it holds the bond with the robot.
    let nvs = EspDefaultNvsPartition::take_with(false)?;
    let store = Store::open(nvs.clone())?;
    let settings = store.load();

    log::info!("{settings:?}");

    let (reports, inbox) = mpsc::channel();
    let (wifi_modem, bluetooth_modem) = modem.split();
    let link = Link::start(
        Arc::new(BtDriver::new(bluetooth_modem, Some(nvs))?),
        reports,
    )?;
    let (access_point, presence) = AccessPoint::start(wifi_modem, &EspSystemEventLoop::take()?)?;

    // SAFETY: nothing else uses the partition. It is the one the stock firmware filled
    // with pictures; this firmware only reads it and never formats it.
    let storage = unsafe { Spiffs::new("storage") }?;
    let _mounted = MountedSpiffs::mount(storage, ROOT, 16)?;
    let pictures = Pictures::new(&screen);
    let started = Instant::now();
    let mut contacts = [Debounce::default(); 5];
    let mut since_battery_ms = 0;

    // Never dark, whatever is stored: the settings screen could not be read to mend it.
    lights.set(Light::Backlight, settings.brightness.max(0.1))?;

    let mut app = App {
        shown: Shown::Intro(cinema(&screen, &pictures, "intro.sz.hs", "/intro", false)?),
        pictures,
        screen,
        lights,
        link,
        store,
        settings,
        connected: false,
        seen: Seen::default(),
        level: battery.level(),
        active_ms: 0,
        access_point,
        lamps: [Lamp::default(); 3],
        lit: [false; 3],
    };

    app.battery(app.level);

    loop {
        let wait_ms = app.screen.update().min(BUTTONS_EVERY_MS);
        // Wraps after 49 days, which the rules for the buttons and windows expect.
        #[expect(clippy::cast_possible_truncation, reason = "see the comment above")]
        let now_ms = started.elapsed().as_millis() as u32;
        let edges: Vec<_> = buttons
            .iter()
            .zip(&mut contacts)
            .zip(Button::ALL)
            .filter_map(|((pin, contact), button)| {
                Some((button, contact.read(pin.is_low(), now_ms)?))
            })
            .collect();
        // Read all the time: the joystick is smoothed over its readings.
        let position = stick.read()?;

        FreeRtos::delay_ms(wait_ms);
        since_battery_ms += wait_ms;

        if since_battery_ms >= BATTERY_EVERY_MS {
            since_battery_ms = 0;
            battery.read()?;
            app.battery(battery.level());
        }

        for presence in presence.try_iter() {
            app.on_presence(presence)?;
        }

        for report in inbox.try_iter() {
            app.on_report(report, now_ms)?;
        }

        app.step(&edges, position, now_ms)?;
    }
}

/// Sends a command during remote control. A command the link does not take is only
/// noted: a robot that drives out of reach is the usual end of remote control, and the
/// link reports that by itself.
fn tell(link: &Link, command: &Command) {
    if let Err(error) = link.send(command) {
        log::warn!("command not sent: {error}");
    }
}

/// Whether the robot charges, by the number in its report.
fn charge(number: u8) -> Charge {
    match number {
        1 => Charge::Charging,
        2 => Charge::Full,
        _ => Charge::Unplugged,
    }
}

impl App {
    /// Takes the level of the battery of the controller. As the C++ firmware, the
    /// controller switches off when the battery is empty.
    fn battery(&mut self, level: Level) {
        self.level = level;

        if level == Level::Critical {
            log::error!("battery empty, switching off");
            power::shutdown(&mut self.lights);
        }

        let low = matches!(level, Level::Critical | Level::VeryLow);
        let pattern = if low {
            Pattern::BATTERY_LOW
        } else {
            Pattern::Off
        };

        // The time does not matter: a pattern that runs is not started anew.
        self.lamps[BATTERY].set(pattern, 0);

        if let Some(bar) = self.bar() {
            bar.set_controller_battery(level);
        }
    }

    /// The bar on top of the screen on the display, if that one has a bar.
    fn bar(&mut self) -> Option<&mut TopBar> {
        match &mut self.shown {
            Shown::Home(at) => Some(&mut at.screen.bar),
            Shown::Settings(at) => Some(&mut at.screen.bar),
            Shown::Remote(at) => Some(&mut at.screen.bar),
            Shown::Intro(_) | Shown::Pairing(_) | Shown::Nothing => None,
        }
    }

    /// Shows in the bar what is known about the robot, or nothing while it is away.
    fn dress(&mut self) {
        let (battery, muted, connected) = (self.seen.battery, self.seen.muted, self.connected);
        let Some(bar) = self.bar() else {
            return;
        };

        if let Some((level, charge)) = battery {
            bar.set_robot_battery(level, charge);
        }

        bar.set_muted(muted);
        bar.set_robot_visible(connected);
    }

    /// Shows on the lights that the controller looks for the robot.
    fn search(&mut self, now_ms: u32) {
        self.lamps[WIFI].set(Pattern::SEARCHING, now_ms);
        self.lamps[BIG_GREEN].set(Pattern::Triple, now_ms);
    }

    /// Switches the lights as their patterns say at the time `now_ms`.
    fn light(&mut self, now_ms: u32) -> Result<(), sys::EspError> {
        let lights = [
            (Light::Wifi, lamps::DIM),
            (Light::BigGreen, lamps::GREEN),
            (Light::BatteryLow, lamps::DIM),
        ];

        for (index, (light, brightness)) in lights.into_iter().enumerate() {
            let on = self.lamps[index].is_on(now_ms);

            if on == self.lit[index] {
                continue;
            }

            self.lit[index] = on;

            // Two calls: a number picked by a condition here breaks the compiler for
            // this chip ("Cannot select ... PCREL_WRAPPER").
            if on {
                self.lights.set(light, brightness)?;
            } else {
                self.lights.set(light, 0.0)?;
            }
        }

        Ok(())
    }

    /// Shows the pairing screen.
    fn open_pairing(&mut self) -> std::io::Result<()> {
        // The old screen goes before its pictures do.
        self.shown = Shown::Nothing;
        self.shown = Shown::Pairing(pairing(&self.screen, &self.pictures)?);

        Ok(())
    }

    /// Shows the home screen, with what the robot told so far.
    fn open_home(&mut self) -> std::io::Result<()> {
        let theme = self.settings.theme;

        self.shown = Shown::Nothing;
        self.pictures.load(theme.archive())?;

        self.shown = Shown::Home(Box::new(AtHome {
            screen: Home::open(&self.screen, theme.colors(), self.level),
            stage: Stage::new(),
            buttons: Buttons::new(),
            menu: None,
            last_action: 0,
            wants_settings: false,
        }));
        self.dress();

        Ok(())
    }

    /// Shows the settings screen as `editor` has it, in the theme chosen there. `keys`
    /// says what the joystick did so far, so a held joystick does not count anew.
    fn open_settings(&mut self, editor: Editor, keys: Keys) -> std::io::Result<()> {
        let theme = editor.settings().theme;

        self.shown = Shown::Nothing;
        self.pictures.load(theme.archive())?;
        self.shown = Shown::Settings(Box::new(AtSettings {
            screen: SettingsScreen::open(&self.screen, theme.colors(), &editor, self.level),
            editor,
            keys,
        }));
        self.dress();

        Ok(())
    }

    /// Shows the screen of remote control and starts to listen for pictures.
    fn open_remote(&mut self) {
        self.shown = Shown::Nothing;

        let feed = Feed::start()
            .inspect_err(|error| log::error!("no pictures of the camera: {error}"))
            .ok();
        let sent = Drive { x: 0, y: 0 };

        // As the C++ firmware: the robot stands until the joystick says otherwise.
        tell(&self.link, &Command::Drive(sent));
        self.shown = Shown::Remote(Box::new(AtRemote {
            screen: Remote::open(&self.screen, self.settings.theme.colors(), self.level),
            feed,
            sent,
            sent_ms: 0,
            leaving: false,
        }));
        self.dress();
    }

    /// Takes the robot joining or leaving the Wi-Fi network: remote control starts when
    /// it joins and is over when it leaves.
    fn on_presence(&mut self, presence: Presence) -> Result<(), Box<dyn Error>> {
        log::info!("network: robot {presence:?}");

        match (presence, &self.shown) {
            (Presence::Joined, Shown::Home(_)) => self.open_remote(),
            (Presence::Left, Shown::Remote(_)) => self.open_home()?,
            _ => {}
        }

        Ok(())
    }

    /// Drives the robot as the joystick says and takes the buttons during remote
    /// control. Returns whether remote control is over.
    fn drive(
        at: &mut AtRemote,
        link: &Link,
        edges: &[(Button, Edge)],
        position: Drive,
        now_ms: u32,
    ) -> bool {
        at.screen.bar.tick(now_ms);

        if let Some(feed) = &at.feed {
            at.screen.show(|pixels| feed.fetch(pixels));
        }

        if position != at.sent && now_ms.wrapping_sub(at.sent_ms) >= DRIVE_EVERY_MS {
            at.sent = position;
            at.sent_ms = now_ms;
            tell(link, &Command::Drive(position));
        }

        for &(button, edge) in edges {
            match (button, edge) {
                (Button::ManualOverride, Edge::Press) => at.leaving = true,
                (Button::ManualOverride, Edge::Release) if at.leaving => {
                    tell(link, &Command::ExitRc);
                    return true;
                }
                (Button::ManualOverride, _) | (_, Edge::Release) => {}
                (_, Edge::Press) => tell(link, &Command::RcSound),
            }
        }

        false
    }

    /// Takes the settings from the screen, stores them, tells the robot and goes back to
    /// where the settings were opened from.
    fn leave_settings(&mut self) -> Result<(), Box<dyn Error>> {
        if let Shown::Settings(at) = &self.shown {
            self.settings = at.editor.settings();
        }

        self.store.save(&self.settings)?;

        if self.connected {
            self.link.send(&Command::Settings(self.settings.robot()))?;
            self.open_home()?;
        } else {
            self.open_pairing()?;
        }

        Ok(())
    }

    /// Takes what the link reports.
    fn on_report(&mut self, report: Report, now_ms: u32) -> Result<(), Box<dyn Error>> {
        match report {
            Report::Status(Status::Ready) => {
                log::info!("link: ready");
                self.connected = true;
                self.lamps[WIFI].set(Pattern::On, now_ms);
                self.lamps[BIG_GREEN].set(Pattern::Off, now_ms);
                // As the C++ firmware: the robot takes the settings the controller has.
                self.link.send(&Command::Settings(self.settings.robot()))?;

                if !matches!(self.shown, Shown::Settings(_)) {
                    self.open_home()?;
                }

                self.dress();
            }
            Report::Status(status) => {
                log::info!("link: {status:?}");
                self.connected = false;
                self.seen = Seen::default();
                self.search(now_ms);

                if matches!(self.shown, Shown::Home(_) | Shown::Remote(_)) {
                    self.open_pairing()?;
                }

                self.dress();

                // The controller looks until it has the robot.
                self.link.connect()?;
            }
            Report::Message(message) => self.on_message(message, now_ms)?,
        }

        Ok(())
    }

    /// Takes a report of the robot.
    fn on_message(&mut self, message: Message, now_ms: u32) -> Result<(), Box<dyn Error>> {
        match (message.action, message.payload.as_slice()) {
            (Action::Idle(Idle::BatteryLevel), &[level, number]) => {
                self.seen.battery = Some((level, charge(number)));
            }
            (Action::Idle(Idle::ShutUp), &[muted, ..]) => self.seen.muted = muted != 0,
            // The robot changed its settings itself, for example on a voice command.
            (Action::Idle(Idle::SettingsSync), bytes) => {
                if let Some(robot) = butterbot_protocol::Settings::decode(bytes) {
                    self.settings.take(robot);
                    self.store.save(&self.settings)?;

                    if let Shown::Settings(at) = &mut self.shown {
                        at.editor.sync(robot);
                        at.screen.show(&at.editor);
                    }
                }
            }
            _ => {}
        }

        self.dress();

        if let Shown::Home(home) = &mut self.shown {
            self.lamps[BIG_GREEN].set(Pattern::data(message.payload.len()), now_ms);
            home.hear(&self.pictures, message, now_ms);
        }

        Ok(())
    }

    /// Lets time pass on the screen on the display and takes the buttons and the
    /// joystick.
    fn step(
        &mut self,
        edges: &[(Button, Edge)],
        position: Drive,
        now_ms: u32,
    ) -> Result<(), Box<dyn Error>> {
        let clicked = edges.contains(&(Button::Joystick, Edge::Release));

        self.light(now_ms)?;
        // On the settings screen the time counts as it is being set there.
        let timeout = match &self.shown {
            Shown::Settings(at) => at.editor.settings().timeout,
            _ => self.settings.timeout,
        };

        // As the C++ firmware: only the buttons count, not the joystick being moved.
        if !edges.is_empty() {
            self.active_ms = now_ms;
        }

        if timeout.is_over(now_ms.wrapping_sub(self.active_ms)) {
            log::info!("no button for a long time, switching off");
            power::shutdown(&mut self.lights);
        }

        match &mut self.shown {
            // The intro ends by itself.
            Shown::Intro(intro) if intro.movie.as_ref().is_none_or(Movie::is_done) => {
                self.search(now_ms);
                self.open_pairing()?;
                self.link.connect()?;
            }
            Shown::Pairing(_) if clicked => {
                self.open_settings(Editor::new(self.settings), Keys::default())?;
            }
            Shown::Settings(_) if clicked => self.leave_settings()?,
            Shown::Settings(at) => {
                at.screen.tick(now_ms);
                at.screen.bar.tick(now_ms);

                let pressed = at.keys.read(position, now_ms);

                match pressed.and_then(|key| at.editor.press(key)) {
                    // Another theme has other pictures and colours: the screen is built
                    // anew.
                    Some(Edit::Value(Row::Theme)) => {
                        let (editor, keys) = (at.editor.clone(), at.keys.clone());

                        self.open_settings(editor, keys)?;
                    }
                    Some(edit) => {
                        if edit == Edit::Value(Row::Brightness) {
                            let brightness = at.editor.settings().brightness;

                            self.lights.set(Light::Backlight, brightness)?;
                        }

                        at.screen.show(&at.editor);
                    }
                    None => {}
                }
            }
            Shown::Home(home) => {
                for effect in home.act(&self.pictures, edges, position, now_ms) {
                    match effect {
                        Effect::Send(command) => {
                            log::info!("sending {command:?}");
                            self.link.send(&command)?;
                        }
                        // The robot joins the network; remote control starts when it
                        // did. The command is not logged: it holds the password.
                        Effect::StartRemote => {
                            let network = self.access_point.network();

                            self.link.send(&Command::EnterRc(network))?;
                        }
                        other => log::info!("not ported yet: {other:?}"),
                    }
                }

                if home.wants_settings {
                    self.open_settings(Editor::new(self.settings), Keys::default())?;
                }
            }
            Shown::Remote(at) => {
                if Self::drive(at, &self.link, edges, position, now_ms) {
                    self.open_home()?;
                }
            }
            Shown::Intro(_) | Shown::Pairing(_) | Shown::Nothing => {}
        }

        Ok(())
    }
}

impl AtHome {
    /// Takes a report of the robot.
    fn hear(&mut self, pictures: &Pictures, message: Message, now_ms: u32) {
        // Never the details: they can hold the title of a song.
        log::info!(
            "robot: {:?}, {} bytes",
            message.action,
            message.payload.len()
        );

        if message.action == Action::Idle(Idle::None) {
            self.buttons.listening_over();
        }

        let change = self.stage.report(message, now_ms);

        self.apply(pictures, change, now_ms);
    }

    /// Does to the screen what the stage asks for.
    fn apply(&mut self, pictures: &Pictures, change: Option<Change>, now_ms: u32) {
        match change {
            Some(Change::Show(message)) => {
                // SAFETY: only reads the random number generator of the chip.
                let random = unsafe { esp_idf_svc::sys::esp_random() };

                // The window on screen stays for a report that has none of its own.
                if let Some(content) = describe(&message, random) {
                    self.buttons.listening_over();
                    self.screen.show(pictures, &content, now_ms);
                    self.stage.shown(now_ms);
                }
            }
            // The same window with new content; it is not a new one for the stage.
            Some(Change::Update(message)) if follows_updates(message.action) => {
                if let Some(content) = describe(&message, 0) {
                    self.screen.update(pictures, &content, now_ms);
                }
            }
            Some(Change::Clear) => {
                self.buttons.listening_over();
                self.screen.clear(now_ms);
            }
            Some(Change::Update(_)) | None => {}
        }
    }

    /// Lets time pass and takes the presses and releases of the buttons. Returns what is
    /// left to do outside the screen.
    fn act(
        &mut self,
        pictures: &Pictures,
        edges: &[(Button, Edge)],
        position: Drive,
        now_ms: u32,
    ) -> Vec<Effect> {
        // The next window waits until the one that goes has faded.
        if !self.screen.is_fading() {
            let change = self.stage.tick(now_ms);

            self.apply(pictures, change, now_ms);
        }

        // The C++ firmware never clears its note that the robot is idle, so remote control
        // may always be asked for.
        let context = Context {
            window: self.stage.has_window(),
            robot_idle: true,
        };
        let mut effects = self.buttons.tick(now_ms);

        for &(button, edge) in edges {
            effects.extend(self.buttons.on(button, edge, now_ms, context));
        }

        if let Some(index) = self
            .menu
            .as_mut()
            .and_then(|menu| menu.steer(position, now_ms))
        {
            self.screen.focus_action(index);
        }

        let mut rest = Vec::new();

        for effect in effects {
            match effect {
                Effect::Hold { title, fill_ms } => self.screen.hold(title, fill_ms, now_ms),
                Effect::Hint(text) => self.screen.hint(text),
                Effect::ClearPopup => self.screen.clear_popup(),
                Effect::OpenActions => {
                    self.menu = Some(Menu::new(self.last_action));
                    self.screen.open_actions(self.last_action);
                }
                Effect::CloseActions => self.close_actions(),
                Effect::ChooseAction => {
                    match self.menu.as_ref().map(Menu::choice) {
                        Some(Choice::Entry(entry)) => rest.push(Effect::Send(entry.command())),
                        Some(Choice::Settings) => self.wants_settings = true,
                        None => {}
                    }

                    self.close_actions();
                    self.buttons.actions_closed();
                }
                other => rest.push(other),
            }
        }

        self.screen.tick(
            now_ms,
            !self.stage.is_busy() && !self.buttons.covers_screen(),
            self.buttons.awaits_remote(),
        );

        rest
    }

    /// Removes the list of actions and remembers where it was.
    fn close_actions(&mut self) {
        if let Some(menu) = self.menu.take() {
            self.last_action = menu.index();
        }

        self.screen.close_actions();
    }
}

/// Loads an archive and plays the moving picture in one of its folders on a black page.
fn cinema(
    screen: &Screen,
    pictures: &Pictures,
    archive: &str,
    folder: &str,
    looping: bool,
) -> std::io::Result<Cinema> {
    pictures.load(archive)?;

    let page = Page::new(screen, BLACK);
    // SAFETY: the page outlives the movie: the fields of `Cinema` drop in their order.
    let movie = unsafe { Movie::start(pictures, page.object(), folder, looping) };

    Ok(Cinema { movie, page })
}

/// Builds the pairing screen: its moving picture and the line that points to the settings.
fn pairing(screen: &Screen, pictures: &Pictures) -> std::io::Result<Cinema> {
    let cinema = cinema(screen, pictures, "pairing.sz.hs", "/pairing", true)?;

    // SAFETY: the page and the image of the running movie are alive, and the pictures of
    // pairing are loaded.
    unsafe {
        if let Some(movie) = &cinema.movie {
            lvgl::lv_obj_set_y(movie.image(), -PAIRING_LIFT);
        }

        settings_hint(cinema.page.object(), pictures.file(SETTINGS_ICON).is_some());
    }

    Ok(cinema)
}

/// Puts the line "Click joystick for" with the picture for the settings at the bottom of
/// the pairing screen, in the colours of the first theme: the pictures of pairing are the
/// same for every theme. A controller that came with stock firmware 1.0 has no such
/// picture; say so with `with_icon`, and the line names the settings in words.
///
/// # Safety
///
/// Call this on the thread of LVGL with a living `parent`, and with the pictures of
/// pairing loaded.
unsafe fn settings_hint(parent: *mut lvgl::lv_obj_t, with_icon: bool) {
    let colors = Theme::Main.colors();

    // SAFETY: by the contract of this function.
    unsafe {
        let row = ui::plain_box(parent);

        lvgl::lv_obj_set_size(row, ui::SIZE_CONTENT, ui::SIZE_CONTENT);
        ui::set_flow(row, false, lvgl::lv_flex_align_t_LV_FLEX_ALIGN_CENTER);
        ui::set_padding(row, 2, 1);
        lvgl::lv_obj_set_style_bg_color(row, ui::color(colors.tertiary), 0);
        lvgl::lv_obj_set_style_bg_opa(row, ui::OPAQUE, 0);
        lvgl::lv_obj_align(row, lvgl::lv_align_t_LV_ALIGN_BOTTOM_MID, 0, 0);

        if with_icon {
            let label = ui::label(row, "Click joystick for", colors.primary);

            ui::set_padding(label, 2, 0);
            ui::set_margin(ui::image(row, c"S:/settings.bin"), 1);
        } else {
            let label = ui::label(row, "Click joystick for settings", colors.primary);

            ui::set_padding(label, 2, 0);
        }
    }
}
