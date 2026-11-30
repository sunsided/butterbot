//! The bar on top of the screens: the battery of the robot and whether it keeps quiet on
//! the left, the signal in the middle, the battery of the controller on the right.
//! `TopBar`, `BatteryElement`, `SignalElement` and `ShutUpElement` of the C++ firmware.
//!
//! The signal always shows all its bars, as in the C++ firmware, which never changes it.

use crate::ui;
use butterbot_behaviour::battery::{Charge, Level};
use butterbot_controller::settings::Colors;
use esp_idf_svc::sys::lvgl;
use std::ffi::CString;

/// The height of the bar, in pixels.
pub const BAR_HEIGHT: i32 = 8;

/// How long a picture of a charging battery stays, in ms.
const CHARGE_FRAME_MS: u32 = 200;

/// How long a nearly empty battery is shown and hidden in turn, in ms.
const BLINK_MS: u32 = 500;

/// The picture for a battery level from 0 to 6; the three lowest share one.
fn battery_picture(level: u8) -> CString {
    let number = level.clamp(2, 6) - 1;

    CString::new(format!("S:/battery-{number}.bin")).unwrap_or_default()
}

/// A battery in the bar.
struct Battery {
    /// The picture of the battery.
    image: *mut lvgl::lv_obj_t,
    /// How full the battery is, 0 to 6.
    level: u8,
    /// Whether it is on the charger.
    charge: Charge,
    /// The picture of the charging animation on screen.
    frame: u8,
    /// Whether the picture is hidden, for blinking.
    hidden: bool,
}

impl Battery {
    /// A battery at this place in the bar.
    unsafe fn new(bar: *mut lvgl::lv_obj_t, x: i32, level: u8) -> Self {
        // SAFETY: the caller hands in a living bar on the thread of LVGL.
        let image = unsafe {
            let image = ui::image(bar, &battery_picture(level));

            lvgl::lv_obj_set_pos(image, x, 1);
            image
        };

        Self {
            image,
            level,
            charge: Charge::Unplugged,
            frame: 0,
            hidden: false,
        }
    }

    /// Shows a picture and ends a blink.
    fn show(&mut self, level: u8) {
        self.hidden = false;

        // SAFETY: the image lives as long as the bar, which owns this.
        unsafe {
            lvgl::lv_image_set_src(self.image, battery_picture(level).as_ptr().cast());
            ui::set_hidden(self.image, false);
        }
    }

    /// Takes a new level and state of the charger.
    fn set(&mut self, level: u8, charge: Charge) {
        self.level = level.min(6);

        if charge == Charge::Charging && self.charge != Charge::Charging {
            self.frame = 0;
        }

        self.charge = charge;

        match charge {
            Charge::Unplugged => self.show(self.level),
            Charge::Full => self.show(6),
            // The animation owns the picture.
            Charge::Charging => {}
        }
    }

    /// Shows the next picture of a charging battery.
    fn animate(&mut self) {
        if self.charge == Charge::Charging {
            self.frame = (self.frame + 1) % 5;
            self.show(self.frame + 2);
        }
    }

    /// Shows and hides a nearly empty battery in turn.
    fn blink(&mut self) {
        if self.level <= 1 && self.charge == Charge::Unplugged {
            self.hidden = !self.hidden;
            // SAFETY: the image lives as long as the bar, which owns this.
            unsafe { ui::set_hidden(self.image, self.hidden) };
        }
    }
}

/// The bar on top of a screen.
pub struct TopBar {
    /// The battery of the robot.
    robot: Battery,
    /// The battery of the controller.
    controller: Battery,
    /// The picture of the robot next to its battery.
    robot_icon: *mut lvgl::lv_obj_t,
    /// The picture that shows that the robot does not talk.
    muted: *mut lvgl::lv_obj_t,
    /// When the charging batteries last changed their picture, in ms.
    animated_ms: u32,
    /// When the nearly empty batteries last blinked, in ms.
    blinked_ms: u32,
}

impl TopBar {
    /// Puts the bar on top of `parent`. The pictures of the theme must be loaded.
    ///
    /// # Safety
    ///
    /// Call this on the thread of LVGL with a living parent that outlives the bar.
    #[must_use]
    pub unsafe fn new(parent: *mut lvgl::lv_obj_t, colors: Colors, controller: Level) -> Self {
        // SAFETY: by the contract of this function.
        unsafe {
            let bar = ui::plain_box(parent);

            lvgl::lv_obj_set_size(bar, ui::percent(100), BAR_HEIGHT);
            lvgl::lv_obj_set_style_bg_color(bar, ui::color(colors.primary), 0);
            lvgl::lv_obj_set_style_bg_opa(bar, ui::OPAQUE, 0);

            let robot = Battery::new(bar, 2, 0);
            let controller = Battery::new(bar, 109, controller as u8);
            let robot_icon = ui::image(bar, c"S:/battery-butter.bin");

            lvgl::lv_obj_set_pos(robot_icon, 15, 1);
            lvgl::lv_obj_set_pos(ui::image(bar, c"S:/battery-controller.bin"), 122, 1);
            lvgl::lv_obj_set_pos(ui::image(bar, c"S:/signal3.bin"), 59, 1);

            let muted = ui::image(bar, c"S:/shutup-mute.bin");

            lvgl::lv_obj_set_pos(muted, 24, 1);
            ui::set_hidden(muted, true);

            Self {
                robot,
                controller,
                robot_icon,
                muted,
                animated_ms: 0,
                blinked_ms: 0,
            }
        }
    }

    /// Shows the battery of the robot.
    pub fn set_robot_battery(&mut self, level: u8, charge: Charge) {
        self.robot.set(level, charge);
    }

    /// Shows the battery of the controller.
    pub fn set_controller_battery(&mut self, level: Level) {
        self.controller.set(level as u8, Charge::Unplugged);
    }

    /// Shows whether the robot keeps quiet.
    pub fn set_muted(&mut self, muted: bool) {
        // SAFETY: the picture lives as long as the bar.
        unsafe { ui::set_hidden(self.muted, !muted) };
    }

    /// Shows or hides what the bar tells about the robot; hidden while there is none.
    pub fn set_robot_visible(&mut self, visible: bool) {
        // Two branches: a number picked by a condition here breaks the compiler for this
        // chip ("Cannot select ... PCREL_WRAPPER").
        // SAFETY: the pictures live as long as the bar.
        unsafe {
            for object in [self.robot.image, self.robot_icon, self.muted] {
                if visible {
                    lvgl::lv_obj_set_style_opa(object, ui::OPAQUE, 0);
                } else {
                    lvgl::lv_obj_set_style_opa(object, ui::TRANSPARENT, 0);
                }
            }
        }
    }

    /// Lets time pass: charging batteries move, nearly empty ones blink.
    pub fn tick(&mut self, now_ms: u32) {
        if now_ms.wrapping_sub(self.animated_ms) >= CHARGE_FRAME_MS {
            self.animated_ms = now_ms;
            self.robot.animate();
            self.controller.animate();
        }

        if now_ms.wrapping_sub(self.blinked_ms) >= BLINK_MS {
            self.blinked_ms = now_ms;
            self.robot.blink();
            self.controller.blink();
        }
    }
}
