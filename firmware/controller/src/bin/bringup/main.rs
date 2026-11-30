//! Board bring-up of the controller: shows on the display what the joystick, the buttons
//! and the battery say, and lets the buttons switch the lights.
//!
//! - Poke: big green light. Summon: connection light. Shut up: battery light.
//! - Manual override: power light.
//! - Joystick pressed: the display is dimmed.
//!
//! The lines `x y` are what the robot would get, `h v` the readings of the two axes: move
//! the stick to its four ends and put the readings into `butterbot.nova`, see
//! `butterbot.novs`.
//!
//! As the C++ firmware, it switches the controller off when the battery is empty.

use butterbot_behaviour::battery::Level;
use butterbot_controller::buttons::Button;
use butterbot_controller::joystick::SAMPLE_MS;
use butterbot_controller_firmware::board::Board;
use butterbot_controller_firmware::lights::{Light, Lights};
use butterbot_controller_firmware::power;
use butterbot_controller_firmware::screen::Screen;
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::{Input, PinDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::sys::{self, EspError, lvgl};
use std::error::Error;
use std::ffi::CString;

/// Every how many readings of the joystick the battery is read: every 200 ms.
const BATTERY_EVERY: u32 = 10;

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let Board {
        mut lights,
        mut screen,
        mut battery,
        mut stick,
        buttons,
        modem: _,
    } = Board::start(Peripherals::take()?)?;
    let label = yellow_label(&screen);
    let mut percent = 0.0;
    let mut shown = String::new();
    let mut round = 0_u32;

    loop {
        let position = stick.read()?;

        if round.is_multiple_of(BATTERY_EVERY) {
            percent = battery.read()?;

            if battery.level() == Level::Critical {
                log::error!("battery empty, switching off");
                power::shutdown(&mut lights);
            }
        }

        let pressed = switch_lights(&buttons, &mut lights)?;
        // The smoothed readings, for the travel of the stick in the build settings.
        let (h, v) = stick.smoothed();
        let text = format!(
            "x {:4}  y {:4}\nh {h:4.0}  v {v:4.0}\nbattery {percent:.0} %\n{:?}\n{}",
            position.x,
            position.y,
            battery.level(),
            pressed.join("\n")
        );

        if text != shown {
            log::info!("{}", text.replace('\n', ", "));

            let c_text = CString::new(text.as_str())?;
            // SAFETY: the label lives for the rest of the program, this is the thread of
            // LVGL, and LVGL copies the text.
            unsafe { lvgl::lv_label_set_text(label, c_text.as_ptr()) };
            shown = text;
        }

        let _ = screen.update();
        FreeRtos::delay_ms(SAMPLE_MS);
        round = round.wrapping_add(1);
    }
}

/// Makes the screen dark blue and puts an empty yellow label in its top left corner. The
/// colours show whether red and blue are the right way round.
fn yellow_label(_screen: &Screen) -> *mut lvgl::lv_obj_t {
    // SAFETY: the screen proves that LVGL is started and that this is its thread.
    unsafe {
        let active = lvgl::lv_screen_active();
        let label = lvgl::lv_label_create(active);

        lvgl::lv_obj_set_style_bg_color(active, lvgl::lv_color_hex(0x00_00_40), 0);
        lvgl::lv_obj_set_style_text_color(label, lvgl::lv_color_hex(0xFF_FF_00), 0);
        lvgl::lv_obj_align(label, lvgl::lv_align_t_LV_ALIGN_TOP_LEFT, 2, 2);

        label
    }
}

/// The light a button switches.
fn light_of(button: Button) -> Light {
    match button {
        Button::ManualOverride => Light::Power,
        Button::Poke => Light::BigGreen,
        Button::ShutUp => Light::BatteryLow,
        Button::Summon => Light::Wifi,
        Button::Joystick => Light::Backlight,
    }
}

/// Sets every light as its button says and returns the names of the buttons that are down.
/// The power light and the backlight are on unless their button is down; the backlight is
/// only dimmed then.
fn switch_lights(
    buttons: &[PinDriver<'static, Input>; 5],
    lights: &mut Lights,
) -> Result<Vec<String>, EspError> {
    let mut pressed = Vec::new();

    for (pin, button) in buttons.iter().zip(Button::ALL) {
        let light = light_of(button);
        let down = pin.is_low();
        let on = down != matches!(light, Light::Power | Light::Backlight);
        let dimmed = if light == Light::Backlight { 0.2 } else { 0.0 };

        lights.set(light, if on { 1.0 } else { dimmed })?;

        if down {
            pressed.push(format!("{button:?}"));
        }
    }

    Ok(pressed)
}
