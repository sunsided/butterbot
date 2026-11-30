//! The settings screen: a window with a line for each setting, the hint how to leave, and
//! the approval marks of the device. `SettingsScreen`, `SettingsWindow` and its selectors
//! of the C++ firmware.
//!
//! The screen only draws; [`Editor`] decides what is in focus and what the values are.
//! The C++ firmware places every line by hand; here they share one layout.

use crate::home::Window;
use crate::screen::Screen;
use crate::top_bar::TopBar;
use crate::ui::{self, Page};
use butterbot_behaviour::battery::Level;
use butterbot_controller::settings::{Colors, Editor, Row};
use esp_idf_svc::sys::lvgl;

/// The width of the window, in pixels.
const WIDTH: i32 = 120;

/// The height of the part of the window that shows the lines, in pixels.
const HEIGHT: i32 = 60;

/// Half the time of a blink of the name in focus, in ms.
const BLINK_MS: u32 = 300;

/// A line on screen.
struct Line {
    /// The whole line, for scrolling it into view.
    object: *mut lvgl::lv_obj_t,
    /// The name of the setting; it blinks while in focus.
    name: *mut lvgl::lv_obj_t,
    /// The value as text; the brightness has none.
    value: Option<*mut lvgl::lv_obj_t>,
    /// The value as a bar; only the brightness has one.
    bar: Option<*mut lvgl::lv_obj_t>,
}

/// The settings screen.
pub struct Settings {
    /// The bar on top.
    pub bar: TopBar,
    /// The lines, in the order of [`Row::ALL`].
    lines: Vec<Line>,
    /// The line in focus.
    focus: usize,
    /// When the name in focus last changed between shown and hidden, in ms.
    blinked_ms: u32,
    /// Whether the name in focus is hidden right now.
    hidden: bool,
    /// The window. It goes before the page.
    _window: Window,
    /// What the screen is drawn on. Dropped last: it takes everything else with it.
    _page: Page,
}

impl Settings {
    /// Builds the screen for the settings in `editor`. The pictures of the theme have to
    /// be loaded.
    #[must_use]
    pub fn open(screen: &Screen, colors: Colors, editor: &Editor, controller: Level) -> Self {
        let page = Page::new(screen, colors.tertiary);

        // SAFETY: the page is alive and this is the thread of LVGL, as the screen proves.
        unsafe {
            let window = Window::new(page.object(), "Settings", colors, 0);

            lvgl::lv_obj_set_pos(window.object, 4, 14);
            lvgl::lv_obj_set_size(window.content, WIDTH, HEIGHT);
            lvgl::lv_obj_set_width(window.title_bar, WIDTH);
            lvgl::lv_obj_set_width(window.object, WIDTH);
            lvgl::lv_obj_set_style_bg_color(window.content, ui::color(colors.tertiary), 0);
            lvgl::lv_obj_set_style_bg_opa(window.content, ui::OPAQUE, 0);
            lvgl::lv_obj_add_flag(window.content, lvgl::lv_obj_flag_t_LV_OBJ_FLAG_SCROLLABLE);
            lvgl::lv_obj_set_scroll_dir(window.content, lvgl::lv_dir_t_LV_DIR_VER);
            lvgl::lv_obj_set_scrollbar_mode(
                window.content,
                lvgl::lv_scrollbar_mode_t_LV_SCROLLBAR_MODE_OFF,
            );
            ui::set_flow(
                window.content,
                true,
                lvgl::lv_flex_align_t_LV_FLEX_ALIGN_START,
            );
            ui::set_padding(window.content, 2, 4);
            lvgl::lv_obj_set_style_pad_row(window.content, 6, 0);
            lvgl::lv_obj_update_layout(window.object);
            lvgl::lv_obj_align_to(
                window.corner,
                window.object,
                lvgl::lv_align_t_LV_ALIGN_TOP_RIGHT,
                0,
                0,
            );

            let lines = Row::ALL
                .iter()
                .map(|&row| line(window.content, row, colors))
                .collect();

            footer(page.object(), colors);

            let mut settings = Self {
                bar: TopBar::new(page.object(), colors, controller),
                lines,
                focus: 0,
                blinked_ms: 0,
                hidden: false,
                _window: window,
                _page: page,
            };

            settings.show(editor);
            settings
        }
    }

    /// Draws the values and the focus as they are in `editor`.
    pub fn show(&mut self, editor: &Editor) {
        let focus = Row::ALL
            .iter()
            .position(|&row| row == editor.focus())
            .unwrap_or_default();

        // SAFETY: the lines live as long as the screen, which stays on the thread of LVGL.
        unsafe {
            for (line, row) in self.lines.iter().zip(Row::ALL) {
                if let Some(value) = line.value {
                    ui::set_text(value, editor.value(row));
                }

                if let Some(bar) = line.bar {
                    lvgl::lv_bar_set_value(
                        bar,
                        i32::from(editor.brightness_step()),
                        lvgl::lv_anim_enable_t_LV_ANIM_OFF,
                    );
                }
            }

            if focus != self.focus {
                lvgl::lv_obj_set_style_opa(self.lines[self.focus].name, ui::OPAQUE, 0);
                self.hidden = false;
                self.focus = focus;
            }

            lvgl::lv_obj_scroll_to_view(
                self.lines[focus].object,
                lvgl::lv_anim_enable_t_LV_ANIM_OFF,
            );
        }
    }

    /// Lets time pass: the name in focus blinks.
    pub fn tick(&mut self, now_ms: u32) {
        if now_ms.wrapping_sub(self.blinked_ms) < BLINK_MS {
            return;
        }

        self.blinked_ms = now_ms;
        self.hidden = !self.hidden;

        // Two calls: a number picked by a condition here breaks the compiler for this
        // chip ("Cannot select ... PCREL_WRAPPER").
        // SAFETY: the lines live as long as the screen.
        unsafe {
            if self.hidden {
                lvgl::lv_obj_set_style_opa(self.lines[self.focus].name, ui::TRANSPARENT, 0);
            } else {
                lvgl::lv_obj_set_style_opa(self.lines[self.focus].name, ui::OPAQUE, 0);
            }
        }
    }
}

/// Makes the line of a setting: its name, and its value between two arrows or as a bar.
unsafe fn line(content: *mut lvgl::lv_obj_t, row: Row, colors: Colors) -> Line {
    // SAFETY: the caller hands in the living content on the thread of LVGL.
    unsafe {
        let object = ui::plain_box(content);

        lvgl::lv_obj_set_size(object, ui::percent(100), ui::SIZE_CONTENT);
        ui::set_flow(object, false, lvgl::lv_flex_align_t_LV_FLEX_ALIGN_START);
        lvgl::lv_obj_set_flex_align(
            object,
            lvgl::lv_flex_align_t_LV_FLEX_ALIGN_START,
            lvgl::lv_flex_align_t_LV_FLEX_ALIGN_CENTER,
            lvgl::lv_flex_align_t_LV_FLEX_ALIGN_CENTER,
        );
        lvgl::lv_obj_set_style_bg_opa(object, ui::TRANSPARENT, 0);
        lvgl::lv_obj_set_style_pad_column(object, 3, 0);

        let name = ui::label(object, row.label(), colors.primary);

        if row == Row::Brightness {
            let bar = lvgl::lv_bar_create(object);

            // One step of room at either end, as the slider of the C++ firmware has.
            lvgl::lv_bar_set_range(bar, 1, 21);
            lvgl::lv_obj_set_height(bar, 5);
            lvgl::lv_obj_set_flex_grow(bar, 1);
            lvgl::lv_obj_set_style_radius(bar, 0, 0);
            lvgl::lv_obj_set_style_radius(bar, 0, lvgl::LV_PART_INDICATOR);
            lvgl::lv_obj_set_style_border_width(bar, 1, 0);
            lvgl::lv_obj_set_style_border_color(bar, ui::color(colors.primary), 0);
            lvgl::lv_obj_set_style_bg_color(bar, ui::color(colors.tertiary), 0);
            lvgl::lv_obj_set_style_bg_opa(bar, ui::OPAQUE, 0);
            lvgl::lv_obj_set_style_bg_color(
                bar,
                ui::color(colors.primary),
                lvgl::LV_PART_INDICATOR,
            );
            lvgl::lv_obj_set_style_bg_opa(bar, ui::OPAQUE, lvgl::LV_PART_INDICATOR);

            return Line {
                object,
                name,
                value: None,
                bar: Some(bar),
            };
        }

        let _left = ui::image(object, c"S:/settings-left.bin");
        let value = ui::label(object, "", colors.primary);
        let _right = ui::image(object, c"S:/settings-right.bin");

        lvgl::lv_obj_set_flex_grow(value, 1);
        lvgl::lv_obj_set_style_text_align(value, lvgl::lv_text_align_t_LV_TEXT_ALIGN_CENTER, 0);

        Line {
            object,
            name,
            value: Some(value),
            bar: None,
        }
    }
}

/// Puts the hint how to leave and the approval marks of the device at the bottom.
unsafe fn footer(page: *mut lvgl::lv_obj_t, colors: Colors) {
    // SAFETY: the caller hands in the living page on the thread of LVGL, with the
    // pictures of the theme loaded.
    unsafe {
        let hint = ui::label(page, "Press joystick to return", colors.primary);

        lvgl::lv_obj_set_pos(hint, 8, 86);

        let rule = ui::plain_box(page);

        lvgl::lv_obj_set_size(rule, ui::DISPLAY, 1);
        lvgl::lv_obj_set_pos(rule, 0, 98);
        lvgl::lv_obj_set_style_bg_color(rule, ui::color(colors.primary), 0);
        lvgl::lv_obj_set_style_bg_opa(rule, ui::OPAQUE, 0);
        lvgl::lv_obj_set_pos(ui::image(page, c"S:/TELEC.bin"), 17, 101);

        let approval = ui::label(page, "FCC ID: 2AVZ4-BUTTER-BOT", colors.primary);

        lvgl::lv_obj_set_pos(approval, 10, 118);
    }
}
