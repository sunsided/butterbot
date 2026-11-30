//! The firmware of the controller: the intro, the pairing screen while the controller
//! looks for the robot, and the home screen while the link is ready.
//!
//! Not ported yet: the list of actions, the settings, remote control, the patterns of the
//! lights, and switching off after a time without a button.
//!
//! As the C++ firmware, it switches the controller off when the battery is empty.

use butterbot_behaviour::battery::{Charge, Level};
use butterbot_controller::actions::{Choice, Menu};
use butterbot_controller::buttons::{Button, Context, Debounce, Edge, Effect, Home as Buttons};
use butterbot_controller::link::Status;
use butterbot_controller::settings::Theme;
use butterbot_controller::stage::{Change, Stage};
use butterbot_controller::windows::{describe, follows_updates};
use butterbot_controller_firmware::board::Board;
use butterbot_controller_firmware::home::Home;
use butterbot_controller_firmware::lights::{Light, Lights};
use butterbot_controller_firmware::link::{Link, Report};
use butterbot_controller_firmware::movie::Movie;
use butterbot_controller_firmware::pictures::{Pictures, ROOT};
use butterbot_controller_firmware::power;
use butterbot_controller_firmware::screen::Screen;
use butterbot_controller_firmware::ui::{self, Page};
use butterbot_protocol::{Action, Drive, Idle, Message};
use esp_idf_svc::bt::BtDriver;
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
}

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let Board {
        mut lights,
        mut screen,
        mut battery,
        mut stick,
        buttons,
        modem,
        ..
    } = Board::start(Peripherals::take()?)?;
    // Never erased, whatever its state: it holds the bond with the robot.
    let nvs = EspDefaultNvsPartition::take_with(false)?;
    let (reports, inbox) = mpsc::channel();
    let link = Link::start(Arc::new(BtDriver::new(modem, Some(nvs))?), reports)?;
    // SAFETY: nothing else uses the partition. It is the one the stock firmware filled
    // with pictures; this firmware only reads it and never formats it.
    let storage = unsafe { Spiffs::new("storage") }?;
    let _mounted = MountedSpiffs::mount(storage, ROOT, 16)?;
    let pictures = Pictures::new(&screen);
    // The settings are not stored yet: the first theme it is.
    let theme = Theme::default();
    let started = Instant::now();
    let mut contacts = [Debounce::default(); 5];
    let mut since_battery_ms = 0;
    let mut shown = Shown::Intro(cinema(&screen, &pictures, "intro.sz.hs", "/intro", false)?);

    loop {
        let wait_ms = screen.update().min(BUTTONS_EVERY_MS);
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

            if battery.level() == Level::Critical {
                log::error!("battery empty, switching off");
                power::shutdown(&mut lights);
            }

            if let Shown::Home(home) = &mut shown {
                home.screen.set_controller_battery(battery.level());
            }
        }

        // The intro ends by itself.
        if matches!(&shown, Shown::Intro(intro) if intro.movie.as_ref().is_none_or(Movie::is_done))
        {
            drop(std::mem::replace(&mut shown, Shown::Nothing));
            shown = Shown::Pairing(pairing(&screen, &pictures)?);
            link.connect()?;
        }

        for report in inbox.try_iter() {
            match (report, &mut shown) {
                (Report::Status(Status::Ready), _) => {
                    log::info!("link: ready");
                    connection_lights(&mut lights, true)?;
                    drop(std::mem::replace(&mut shown, Shown::Nothing));
                    pictures.load(theme.archive())?;
                    shown = Shown::Home(Box::new(AtHome {
                        screen: Home::open(&screen, theme.colors(), battery.level()),
                        stage: Stage::new(),
                        buttons: Buttons::new(),
                        menu: None,
                        last_action: 0,
                    }));
                }
                (Report::Status(status), current) => {
                    log::info!("link: {status:?}");
                    connection_lights(&mut lights, false)?;

                    if matches!(current, Shown::Home(_)) {
                        drop(std::mem::replace(current, Shown::Nothing));
                        *current = Shown::Pairing(pairing(&screen, &pictures)?);
                    }

                    // The controller looks until it has the robot.
                    link.connect()?;
                }
                (Report::Message(message), Shown::Home(home)) => {
                    home.hear(&pictures, message, now_ms);
                }
                (Report::Message(_), _) => {}
            }
        }

        if let Shown::Home(home) = &mut shown {
            for effect in home.act(&pictures, &edges, position, now_ms) {
                match effect {
                    Effect::Send(command) => {
                        log::info!("sending {command:?}");
                        link.send(&command)?;
                    }
                    other => log::info!("not ported yet: {other:?}"),
                }
            }
        }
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

        match (message.action, message.payload.as_slice()) {
            (Action::Idle(Idle::BatteryLevel), &[level, charge]) => {
                let charge = match charge {
                    1 => Charge::Charging,
                    2 => Charge::Full,
                    _ => Charge::Unplugged,
                };

                self.screen.set_robot_battery(level, charge);
            }
            // The C++ firmware never notes this, so its picture never shows.
            (Action::Idle(Idle::ShutUp), &[muted, ..]) => self.screen.set_muted(muted != 0),
            (Action::Idle(Idle::None), _) => self.buttons.listening_over(),
            _ => {}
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
                    self.screen.show(pictures, &content, now_ms);
                }
            }
            Some(Change::Clear) => {
                self.buttons.listening_over();
                self.screen.clear();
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
        let change = self.stage.tick(now_ms);

        self.apply(pictures, change, now_ms);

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
                        Some(Choice::Settings) => log::info!("not ported yet: settings"),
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

/// Shows on the lights whether the robot is connected.
fn connection_lights(lights: &mut Lights, connected: bool) -> Result<(), sys::EspError> {
    // Two calls: a number picked by a condition here breaks the compiler for this chip
    // ("Cannot select ... PCREL_WRAPPER").
    if connected {
        lights.set(Light::Wifi, 1.0)
    } else {
        lights.set(Light::Wifi, 0.0)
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
