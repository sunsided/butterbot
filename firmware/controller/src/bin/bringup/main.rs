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
use butterbot_controller::joystick::{Joystick, SAMPLE_MS};
use butterbot_controller_firmware::battery;
use butterbot_controller_firmware::config;
use butterbot_controller_firmware::display::Panel;
use butterbot_controller_firmware::lights::{Light, Lights, Pins};
use butterbot_controller_firmware::power;
use butterbot_controller_firmware::screen::Screen;
use esp_idf_svc::hal::adc::attenuation::{DB_2_5, DB_12};
use esp_idf_svc::hal::adc::oneshot::config::{AdcChannelConfig, Calibration};
use esp_idf_svc::hal::adc::oneshot::{AdcChannelDriver, AdcDriver};
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::{Input, PinDriver, Pull};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::sys::{self, EspError, lvgl};
use std::error::Error;
use std::ffi::CString;

/// The light each button switches, in the order of the buttons.
const LIT: [Light; 5] = [
    Light::BigGreen,
    Light::Wifi,
    Light::Power,
    Light::BatteryLow,
    Light::Backlight,
];

/// Every how many readings of the joystick the battery is read: every 200 ms.
const BATTERY_EVERY: u32 = 10;

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;

    // The battery first: an empty one must not start the display.
    let adc = AdcDriver::new(peripherals.adc1)?;
    let calibrated = AdcChannelConfig {
        attenuation: DB_2_5,
        calibration: Calibration::Curve,
        ..AdcChannelConfig::default()
    };
    let mut battery_input = AdcChannelDriver::new(&adc, pins.gpio6, &calibrated)?;
    let mut reference = PinDriver::output(pins.gpio19)?;
    let mut gauge = battery::start(&mut || battery_input.read(), &mut reference)?;

    let mut lights = Lights::new(Pins {
        timer: peripherals.ledc.timer0,
        channels: (
            peripherals.ledc.channel0,
            peripherals.ledc.channel1,
            peripherals.ledc.channel2,
            peripherals.ledc.channel3,
            peripherals.ledc.channel4,
        ),
        big_green: pins.gpio46,
        wifi: pins.gpio7,
        power: pins.gpio8,
        battery_low: pins.gpio9,
        backlight: pins.gpio45,
    })?;

    if gauge.level() == Level::Critical {
        log::error!("battery empty, switching off");
        power::shutdown(&mut lights);
    }

    lights.set(Light::Power, 1.0)?;

    let panel = Panel::open(
        peripherals.spi2,
        pins.gpio14,
        pins.gpio15,
        PinDriver::output(pins.gpio16)?,
        PinDriver::output(pins.gpio17)?,
    )?;
    let mut screen = Screen::start(panel);

    lights.set(Light::Backlight, 1.0)?;

    let label = yellow_label(&screen);

    let raw = AdcChannelConfig {
        attenuation: DB_12,
        ..AdcChannelConfig::default()
    };
    let mut horizontal = AdcChannelDriver::new(&adc, pins.gpio5, &raw)?;
    let mut vertical = AdcChannelDriver::new(&adc, pins.gpio4, &raw)?;
    let mut joystick = Joystick::new(config::JOYSTICK_HORIZONTAL, config::JOYSTICK_VERTICAL);

    // Pressed is low. In the order of `LIT`.
    let buttons = [
        ("poke", PinDriver::input(pins.gpio11, Pull::Up)?),
        ("summon", PinDriver::input(pins.gpio13, Pull::Up)?),
        ("override", PinDriver::input(pins.gpio10, Pull::Up)?),
        ("shut up", PinDriver::input(pins.gpio18, Pull::Up)?),
        ("joystick", PinDriver::input(pins.gpio21, Pull::Up)?),
    ];
    let mut percent = 0.0;
    let mut shown = String::new();
    let mut round = 0_u32;

    loop {
        let position = joystick.read(adc.read_raw(&mut horizontal)?, adc.read_raw(&mut vertical)?);

        if round.is_multiple_of(BATTERY_EVERY) {
            percent = gauge.read(f32::from(battery_input.read()?), false);

            if gauge.level() == Level::Critical {
                log::error!("battery empty, switching off");
                power::shutdown(&mut lights);
            }
        }

        let pressed = switch_lights(&buttons, &mut lights)?;

        // The smoothed readings, for the travel of the stick in the build settings.
        let (h, v) = joystick.smoothed().unwrap_or_default();
        let text = format!(
            "x {:4}  y {:4}\nh {h:4.0}  v {v:4.0}\nbattery {percent:.0} %\n{:?}\n{}",
            position.x,
            position.y,
            gauge.level(),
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

/// Sets every light as its button says and returns the names of the buttons that are down.
/// The power light and the backlight are on unless their button is down; the backlight is
/// only dimmed then.
fn switch_lights(
    buttons: &[(&'static str, PinDriver<'static, Input>); 5],
    lights: &mut Lights,
) -> Result<Vec<&'static str>, EspError> {
    let mut pressed = Vec::new();

    for ((name, button), light) in buttons.iter().zip(LIT) {
        let down = button.is_low();
        let on = down != matches!(light, Light::Power | Light::Backlight);
        let dimmed = if light == Light::Backlight { 0.2 } else { 0.0 };

        lights.set(light, if on { 1.0 } else { dimmed })?;

        if down {
            pressed.push(*name);
        }
    }

    Ok(pressed)
}
