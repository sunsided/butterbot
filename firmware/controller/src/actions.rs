//! The list of actions on the home screen: the settings and everything the robot can be
//! asked to do, each with the words to say for it. `ActionElement` of the C++ firmware.
//!
//! The list only draws. Which entry is in focus decides
//! [`Menu`](butterbot_controller::actions::Menu).

use crate::ui;
use butterbot_controller::actions::ENTRIES;
use butterbot_controller::settings::Colors;
use esp_idf_svc::sys::lvgl;

/// The width of the list, in pixels: the display.
const WIDTH: i32 = 128;

/// The height of the list, in pixels: the display without the bar on top.
const HEIGHT: i32 = 120;

/// Where the list starts, in pixels from the top: right below the bar.
const TOP: i32 = 8;

/// How fast the words of the entry in focus move, in pixels per second.
const WORDS_SPEED: i32 = 40;

/// How many blanks LVGL leaves between the end and the start of moving words
/// (`LV_LABEL_WAIT_CHAR_COUNT`).
const WORDS_GAP: i32 = 3;

/// An entry on screen.
struct Row {
    /// The box of the entry; it has a frame while in focus.
    object: *mut lvgl::lv_obj_t,
    /// The words to say, cut off unless the entry is in focus. The settings have none.
    words: Option<*mut lvgl::lv_obj_t>,
}

/// The list on screen. It goes when this is dropped.
pub struct List {
    /// The box that scrolls.
    object: *mut lvgl::lv_obj_t,
    /// The entries: the settings, then [`ENTRIES`].
    rows: Vec<Row>,
    /// The entry in focus.
    focus: usize,
}

impl List {
    /// Shows the list over everything else in `parent`, with the entry `focus` in focus.
    ///
    /// # Safety
    ///
    /// Call this on the thread of LVGL with a living parent that outlives the list, and
    /// with the pictures of the theme loaded.
    #[must_use]
    pub unsafe fn open(parent: *mut lvgl::lv_obj_t, colors: Colors, focus: usize) -> Self {
        // SAFETY: by the contract of this function.
        unsafe {
            let object = ui::plain_box(parent);

            ui::set_floating(object);
            lvgl::lv_obj_set_size(object, WIDTH, HEIGHT);
            lvgl::lv_obj_set_pos(object, 0, TOP);
            ui::set_flow(object, true, lvgl::lv_flex_align_t_LV_FLEX_ALIGN_START);
            ui::set_padding(object, 2, 2);
            lvgl::lv_obj_set_style_pad_row(object, 2, 0);
            lvgl::lv_obj_set_style_bg_color(object, ui::color(colors.tertiary), 0);
            lvgl::lv_obj_set_style_bg_opa(object, ui::OPAQUE, 0);
            lvgl::lv_obj_add_flag(object, lvgl::lv_obj_flag_t_LV_OBJ_FLAG_SCROLLABLE);
            lvgl::lv_obj_set_scroll_dir(object, lvgl::lv_dir_t_LV_DIR_VER);
            lvgl::lv_obj_set_scrollbar_mode(
                object,
                lvgl::lv_scrollbar_mode_t_LV_SCROLLBAR_MODE_OFF,
            );
            // On top of the windows.
            lvgl::lv_obj_move_to_index(object, -1);

            let mut rows = vec![settings_row(object, colors)];

            rows.extend(
                ENTRIES
                    .iter()
                    .map(|entry| row(object, entry.name, &entry.phrases(), colors)),
            );
            lvgl::lv_obj_update_layout(object);

            let mut list = Self {
                object,
                rows,
                focus: 0,
            };

            list.mark(focus.min(ENTRIES.len()), true);
            list.focus = focus.min(ENTRIES.len());
            lvgl::lv_obj_scroll_to_view(
                list.rows[list.focus].object,
                lvgl::lv_anim_enable_t_LV_ANIM_OFF,
            );

            list
        }
    }

    /// Moves the focus to an entry and scrolls it into view.
    pub fn focus(&mut self, index: usize) {
        if index >= self.rows.len() || index == self.focus {
            return;
        }

        // SAFETY: the rows live as long as the list, which stays on the thread of LVGL.
        unsafe {
            self.mark(self.focus, false);
            self.mark(index, true);
            lvgl::lv_obj_scroll_to_view(self.rows[index].object, lvgl::lv_anim_enable_t_LV_ANIM_ON);
        }

        self.focus = index;
    }

    /// Draws an entry as in focus or not: with a frame and moving words, or without.
    unsafe fn mark(&self, index: usize, focused: bool) {
        let Row { object, words } = self.rows[index];

        // SAFETY: the rows live as long as the list.
        unsafe {
            lvgl::lv_obj_set_style_border_width(object, i32::from(focused), 0);

            let Some(words) = words else {
                return;
            };
            let (mode, padding) = if focused {
                (lvgl::lv_label_long_mode_t_LV_LABEL_LONG_SCROLL_CIRCULAR, 0)
            } else {
                (lvgl::lv_label_long_mode_t_LV_LABEL_LONG_CLIP, 2)
            };

            ui::set_padding(words, padding, 0);
            lvgl::lv_label_set_long_mode(words, mode);
        }
    }
}

impl Drop for List {
    fn drop(&mut self) {
        // SAFETY: the list was made on the thread of LVGL and cannot leave it; its parent
        // outlives it by the contract of `open`.
        unsafe { lvgl::lv_obj_delete(self.object) };
    }
}

/// Makes the box of an entry, without content.
unsafe fn row_box(list: *mut lvgl::lv_obj_t, colors: Colors) -> *mut lvgl::lv_obj_t {
    // SAFETY: the caller hands in the living list on the thread of LVGL.
    unsafe {
        let object = ui::plain_box(list);

        lvgl::lv_obj_set_size(object, ui::percent(100), ui::SIZE_CONTENT);
        ui::set_flow(object, true, lvgl::lv_flex_align_t_LV_FLEX_ALIGN_START);
        ui::set_padding(object, 0, 2);
        lvgl::lv_obj_set_style_pad_row(object, 1, 0);
        lvgl::lv_obj_set_style_bg_opa(object, ui::TRANSPARENT, 0);
        lvgl::lv_obj_set_style_border_color(object, ui::color(colors.primary), 0);

        object
    }
}

/// Makes a line of text in an entry that is cut off at the end of the entry.
unsafe fn line(row: *mut lvgl::lv_obj_t, text: &str, color: [u8; 3]) -> *mut lvgl::lv_obj_t {
    // SAFETY: the caller hands in a living entry on the thread of LVGL.
    unsafe {
        let label = ui::label(row, text, color);

        lvgl::lv_obj_set_width(label, ui::percent(100));
        lvgl::lv_label_set_long_mode(label, lvgl::lv_label_long_mode_t_LV_LABEL_LONG_CLIP);
        ui::set_padding(label, 2, 0);

        label
    }
}

/// Makes the entry of something the robot can do: its name, and below it the words to say.
unsafe fn row(list: *mut lvgl::lv_obj_t, name: &str, phrases: &str, colors: Colors) -> Row {
    // SAFETY: the caller hands in the living list on the thread of LVGL.
    unsafe {
        let object = row_box(list, colors);
        let _name = line(object, name, colors.primary);
        let words = line(object, phrases, colors.secondary);
        // One speed for all entries, however long their words are.
        let blank = i32::from(lvgl::lv_font_get_glyph_width(
            ui::font(),
            u32::from(' '),
            u32::from(' '),
        ));
        let distance = lvgl::lv_obj_get_self_width(words) + blank * WORDS_GAP;
        let duration_ms = u32::try_from(distance * 1_000 / WORDS_SPEED).unwrap_or_default();

        lvgl::lv_obj_set_style_anim_duration(words, duration_ms, 0);

        Row {
            object,
            words: Some(words),
        }
    }
}

/// Makes the entry of the settings: their picture and their name in a row.
unsafe fn settings_row(list: *mut lvgl::lv_obj_t, colors: Colors) -> Row {
    // SAFETY: the caller hands in the living list on the thread of LVGL.
    unsafe {
        let object = row_box(list, colors);

        ui::set_flow(object, false, lvgl::lv_flex_align_t_LV_FLEX_ALIGN_START);
        lvgl::lv_obj_set_flex_align(
            object,
            lvgl::lv_flex_align_t_LV_FLEX_ALIGN_START,
            lvgl::lv_flex_align_t_LV_FLEX_ALIGN_CENTER,
            lvgl::lv_flex_align_t_LV_FLEX_ALIGN_CENTER,
        );
        ui::set_padding(object, 2, 2);

        let icon = ui::image(object, c"S:/settings.bin");
        let name = ui::label(object, "SETTINGS", colors.primary);

        ui::set_margin(icon, 2);
        lvgl::lv_obj_set_style_pad_right(icon, 2, 0);
        ui::set_padding(name, 2, 0);

        Row {
            object,
            words: None,
        }
    }
}
