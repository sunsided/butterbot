//! The firmware of the controller. So far: the intro, then the moving picture of pairing
//! while the controller looks for the robot. The big green light is on while the link is
//! ready, and the messages of the robot go to the log. The buttons work as on the home
//! screen of the C++ firmware, without its pop-ups: poke, shut up, a short summon press to
//! make the robot listen and a long one to make it come.
//!
//! As the C++ firmware, it switches the controller off when the battery is empty.

use butterbot_behaviour::battery::Level;
use butterbot_controller::buttons::{Button, Context, Debounce, Effect, Home};
use butterbot_controller::link::Status;
use butterbot_controller::settings::Theme;
use butterbot_controller_firmware::board::Board;
use butterbot_controller_firmware::lights::Light;
use butterbot_controller_firmware::link::{Link, Report};
use butterbot_controller_firmware::movie::Movie;
use butterbot_controller_firmware::pictures::{Pictures, ROOT};
use butterbot_controller_firmware::power;
use butterbot_controller_firmware::ui;
use butterbot_protocol::{Action, Idle};
use esp_idf_svc::bt::BtDriver;
use esp_idf_svc::fs::spiffs::Spiffs;
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::io::vfs::MountedSpiffs;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys::{self, fonts, lvgl};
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

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let Board {
        mut lights,
        mut screen,
        mut battery,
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

    // SAFETY: LVGL runs on this thread, as the screen of the board proves.
    let active = unsafe {
        let active = lvgl::lv_screen_active();
        lvgl::lv_obj_set_style_bg_color(active, lvgl::lv_color_black(), 0);
        lvgl::lv_obj_remove_flag(active, lvgl::lv_obj_flag_t_LV_OBJ_FLAG_SCROLLABLE);
        active
    };

    pictures.load("intro.sz.hs")?;
    // SAFETY: the active screen lives for the rest of the program.
    let mut movie = unsafe { Movie::start(&pictures, active, "/intro", false) };
    let mut pairing = false;
    let mut since_battery_ms = 0;
    let started = Instant::now();
    let mut contacts = [Debounce::default(); 5];
    let mut home = Home::new();
    // The C++ firmware never clears its note that the robot is idle, so remote control may
    // always be asked for. No windows yet.
    let context = Context {
        window: false,
        robot_idle: true,
    };

    loop {
        let wait_ms = screen.update().min(BUTTONS_EVERY_MS);
        // Wraps after 49 days, which the rules for the buttons expect.
        #[expect(clippy::cast_possible_truncation, reason = "see the comment above")]
        let now_ms = started.elapsed().as_millis() as u32;
        let mut effects = home.tick(now_ms);

        for ((pin, contact), button) in buttons.iter().zip(&mut contacts).zip(Button::ALL) {
            if let Some(edge) = contact.read(pin.is_low(), now_ms) {
                effects.extend(home.on(button, edge, now_ms, context));
            }
        }

        for effect in effects {
            match effect {
                Effect::Send(command) => {
                    log::info!("sending {command:?}");
                    link.send(&command)?;
                }
                // The pop-ups, the list of actions and remote control come later.
                other => log::info!("not ported yet: {other:?}"),
            }
        }

        FreeRtos::delay_ms(wait_ms);
        since_battery_ms += wait_ms;

        if since_battery_ms >= BATTERY_EVERY_MS {
            since_battery_ms = 0;
            battery.read()?;

            if battery.level() == Level::Critical {
                log::error!("battery empty, switching off");
                power::shutdown(&mut lights);
            }
        }

        for report in inbox.try_iter() {
            match report {
                Report::Status(status) => {
                    log::info!("link: {status:?}");

                    // Two calls: a number picked by a condition here breaks the compiler
                    // for this chip ("Cannot select ... PCREL_WRAPPER").
                    if status == Status::Ready {
                        lights.set(Light::BigGreen, 1.0)?;
                    } else {
                        lights.set(Light::BigGreen, 0.0)?;
                        // The controller looks until it has the robot.
                        link.connect()?;
                    }
                }
                Report::Message(message) => {
                    log::info!("robot: {message:?}");

                    if message.action == Action::Idle(Idle::None) {
                        home.listening_over();
                    }
                }
            }
        }

        if !pairing && movie.as_ref().is_none_or(Movie::is_done) {
            pairing = true;

            // The picture of the intro goes before its archive does.
            if let Some(intro) = movie.take() {
                let image = intro.image();
                drop(intro);
                // SAFETY: the image is a living child of the active screen.
                unsafe { lvgl::lv_obj_delete(image) };
            }

            pictures.load("pairing.sz.hs")?;
            // SAFETY: the active screen lives for the rest of the program.
            movie = unsafe { Movie::start(&pictures, active, "/pairing", true) };

            if let Some(movie) = &movie {
                // SAFETY: the image of a running movie is alive.
                unsafe { lvgl::lv_obj_set_y(movie.image(), -PAIRING_LIFT) };
            }

            // SAFETY: the active screen lives for the rest of the program, and the
            // pictures of pairing are loaded.
            unsafe { settings_hint(active, pictures.file(SETTINGS_ICON).is_some()) };
            link.connect()?;
        }
    }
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

    // SAFETY: by the contract of this function. The fonts are constants of the firmware;
    // LVGL keeps pointers to the text and the path, which are static.
    unsafe {
        let row = lvgl::lv_obj_create(parent);

        lvgl::lv_obj_set_size(row, ui::SIZE_CONTENT, ui::SIZE_CONTENT);
        lvgl::lv_obj_set_layout(row, lvgl::lv_layout_t_LV_LAYOUT_FLEX);
        lvgl::lv_obj_set_flex_flow(row, lvgl::lv_flex_flow_t_LV_FLEX_FLOW_ROW);
        lvgl::lv_obj_set_flex_align(
            row,
            lvgl::lv_flex_align_t_LV_FLEX_ALIGN_START,
            lvgl::lv_flex_align_t_LV_FLEX_ALIGN_CENTER,
            lvgl::lv_flex_align_t_LV_FLEX_ALIGN_CENTER,
        );
        lvgl::lv_obj_remove_flag(row, lvgl::lv_obj_flag_t_LV_OBJ_FLAG_SCROLLABLE);
        ui::set_padding(row, 2, 1);
        lvgl::lv_obj_set_style_radius(row, 0, 0);
        lvgl::lv_obj_set_style_border_width(row, 0, 0);
        lvgl::lv_obj_set_style_bg_color(row, ui::color(colors.tertiary), 0);
        lvgl::lv_obj_set_style_bg_opa(row, ui::OPAQUE, 0);
        lvgl::lv_obj_align(row, lvgl::lv_align_t_LV_ALIGN_BOTTOM_MID, 0, 0);

        let label = lvgl::lv_label_create(row);

        lvgl::lv_obj_set_style_text_font(label, (&raw const fonts::lv_font_butter).cast(), 0);
        lvgl::lv_obj_set_style_text_color(label, ui::color(colors.primary), 0);
        ui::set_padding(label, 2, 0);

        if with_icon {
            lvgl::lv_label_set_text_static(label, c"Click joystick for".as_ptr());

            let icon = lvgl::lv_image_create(row);

            lvgl::lv_image_set_src(icon, c"S:/settings.bin".as_ptr().cast());
            ui::set_margin(icon, 1);
        } else {
            lvgl::lv_label_set_text_static(label, c"Click joystick for settings".as_ptr());
        }
    }
}
