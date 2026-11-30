//! The firmware of the controller. So far: the intro, then the moving picture of pairing
//! while the controller looks for the robot. The big green light is on while the link is
//! ready, and the messages of the robot go to the log.
//!
//! As the C++ firmware, it switches the controller off when the battery is empty.

use butterbot_behaviour::battery::Level;
use butterbot_controller::link::Status;
use butterbot_controller_firmware::board::Board;
use butterbot_controller_firmware::lights::Light;
use butterbot_controller_firmware::link::{Link, Report};
use butterbot_controller_firmware::movie::Movie;
use butterbot_controller_firmware::pictures::{Pictures, ROOT};
use butterbot_controller_firmware::power;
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

/// Time between two readings of the battery, in ms.
const BATTERY_EVERY_MS: u32 = 200;

/// How far the moving picture of pairing sits above the top of the screen, in pixels.
const PAIRING_LIFT: i32 = 8;

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let Board {
        mut lights,
        mut screen,
        mut battery,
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

    loop {
        let wait_ms = screen.update();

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
                Report::Message(message) => log::info!("robot: {message:?}"),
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

            link.connect()?;
        }
    }
}
