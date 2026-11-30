//! Small pieces of LVGL that the screens share, among them what LVGL offers only as C
//! macros or inline functions, which the bindings lack.

use esp_idf_svc::sys::lvgl;

/// A width or height that follows the content: `LV_SIZE_CONTENT` of LVGL 9, which is the
/// largest coordinate with the bit for special values. (LVGL 8 used 2001, which LVGL 9 reads
/// as 2001 % of the parent.)
pub const SIZE_CONTENT: i32 = 0x3FFF_FFFF;

/// Fully opaque: `LV_OPA_COVER` of LVGL.
pub const OPAQUE: u8 = 255;

/// An LVGL colour from red, green and blue.
#[must_use]
pub fn color([red, green, blue]: [u8; 3]) -> lvgl::lv_color_t {
    lvgl::lv_color_t { blue, green, red }
}

/// Sets the space between the border of an object and its content, to the sides and to
/// top and bottom.
///
/// # Safety
///
/// Call this on the thread of LVGL with a living object.
pub unsafe fn set_padding(object: *mut lvgl::lv_obj_t, sides: i32, top_and_bottom: i32) {
    // SAFETY: by the contract of this function.
    unsafe {
        lvgl::lv_obj_set_style_pad_left(object, sides, 0);
        lvgl::lv_obj_set_style_pad_right(object, sides, 0);
        lvgl::lv_obj_set_style_pad_top(object, top_and_bottom, 0);
        lvgl::lv_obj_set_style_pad_bottom(object, top_and_bottom, 0);
    }
}

/// Sets the space around an object, the same on all four sides.
///
/// # Safety
///
/// Call this on the thread of LVGL with a living object.
pub unsafe fn set_margin(object: *mut lvgl::lv_obj_t, margin: i32) {
    // SAFETY: by the contract of this function.
    unsafe {
        lvgl::lv_obj_set_style_margin_left(object, margin, 0);
        lvgl::lv_obj_set_style_margin_right(object, margin, 0);
        lvgl::lv_obj_set_style_margin_top(object, margin, 0);
        lvgl::lv_obj_set_style_margin_bottom(object, margin, 0);
    }
}

/// Fully transparent: `LV_OPA_TRANSP` of LVGL.
pub const TRANSPARENT: u8 = 0;

/// The width and height of the display, in pixels.
pub const DISPLAY: i32 = 128;

/// A width or height in percent of the parent: `lv_pct` of LVGL.
#[must_use]
pub const fn percent(value: i32) -> i32 {
    value + (1 << 29)
}

/// The text font of the controller.
#[must_use]
pub fn font() -> *const lvgl::lv_font_t {
    (&raw const esp_idf_svc::sys::fonts::lv_font_butter).cast()
}

/// The font of the large digits of the time: digits and the colon only.
#[must_use]
pub fn clock_font() -> *const lvgl::lv_font_t {
    (&raw const esp_idf_svc::sys::fonts::lv_font_butter_clock).cast()
}

/// Makes a plain box: no border, no padding, no rounded corners, no scrolling.
///
/// # Safety
///
/// Call this on the thread of LVGL with a living parent.
#[must_use]
pub unsafe fn plain_box(parent: *mut lvgl::lv_obj_t) -> *mut lvgl::lv_obj_t {
    // SAFETY: by the contract of this function.
    unsafe {
        let object = lvgl::lv_obj_create(parent);

        lvgl::lv_obj_remove_flag(object, lvgl::lv_obj_flag_t_LV_OBJ_FLAG_SCROLLABLE);
        lvgl::lv_obj_set_style_border_width(object, 0, 0);
        lvgl::lv_obj_set_style_radius(object, 0, 0);
        set_padding(object, 0, 0);

        object
    }
}

/// Makes an image that shows a file of the archive in memory, for example `S:/grid.bin`.
///
/// # Safety
///
/// Call this on the thread of LVGL with a living parent.
#[must_use]
pub unsafe fn image(parent: *mut lvgl::lv_obj_t, path: &core::ffi::CStr) -> *mut lvgl::lv_obj_t {
    // SAFETY: by the contract of this function; LVGL copies the path.
    unsafe {
        let image = lvgl::lv_image_create(parent);

        lvgl::lv_image_set_src(image, path.as_ptr().cast());

        image
    }
}

/// Makes a label in the font of the controller. LVGL copies the text; a zero byte ends it.
///
/// # Safety
///
/// Call this on the thread of LVGL with a living parent.
#[must_use]
pub unsafe fn label(
    parent: *mut lvgl::lv_obj_t,
    text: &str,
    text_color: [u8; 3],
) -> *mut lvgl::lv_obj_t {
    // SAFETY: by the contract of this function.
    unsafe {
        let label = lvgl::lv_label_create(parent);

        lvgl::lv_obj_set_style_text_font(label, font(), 0);
        lvgl::lv_obj_set_style_text_color(label, color(text_color), 0);
        set_text(label, text);

        label
    }
}

/// Changes the text of a label. LVGL copies the text; a zero byte ends it.
///
/// # Safety
///
/// Call this on the thread of LVGL with a living label.
pub unsafe fn set_text(label: *mut lvgl::lv_obj_t, text: &str) {
    let text =
        std::ffi::CString::new(text.split('\0').next().unwrap_or_default()).unwrap_or_default();

    // SAFETY: by the contract of this function; LVGL copies the text.
    unsafe { lvgl::lv_label_set_text(label, text.as_ptr()) };
}

/// Shows or hides an object.
///
/// # Safety
///
/// Call this on the thread of LVGL with a living object.
pub unsafe fn set_hidden(object: *mut lvgl::lv_obj_t, hidden: bool) {
    // SAFETY: by the contract of this function.
    unsafe {
        if hidden {
            lvgl::lv_obj_add_flag(object, lvgl::lv_obj_flag_t_LV_OBJ_FLAG_HIDDEN);
        } else {
            lvgl::lv_obj_remove_flag(object, lvgl::lv_obj_flag_t_LV_OBJ_FLAG_HIDDEN);
        }
    }
}

/// Lays the children of an object out in a row or a column, centred.
///
/// # Safety
///
/// Call this on the thread of LVGL with a living object.
pub unsafe fn set_flow(object: *mut lvgl::lv_obj_t, column: bool, main: lvgl::lv_flex_align_t) {
    let flow = if column {
        lvgl::lv_flex_flow_t_LV_FLEX_FLOW_COLUMN
    } else {
        lvgl::lv_flex_flow_t_LV_FLEX_FLOW_ROW
    };

    // SAFETY: by the contract of this function.
    unsafe {
        lvgl::lv_obj_set_layout(object, lvgl::lv_layout_t_LV_LAYOUT_FLEX);
        lvgl::lv_obj_set_flex_flow(object, flow);
        lvgl::lv_obj_set_flex_align(object, main, main, main);
    }
}

/// Takes an object out of the layout and the scrolling of its parent.
///
/// # Safety
///
/// Call this on the thread of LVGL with a living object.
pub unsafe fn set_floating(object: *mut lvgl::lv_obj_t) {
    // SAFETY: by the contract of this function.
    unsafe {
        lvgl::lv_obj_add_flag(object, lvgl::lv_obj_flag_t_LV_OBJ_FLAG_IGNORE_LAYOUT);
        lvgl::lv_obj_add_flag(object, lvgl::lv_obj_flag_t_LV_OBJ_FLAG_FLOATING);
    }
}

/// What a screen draws on: a box over the whole display that takes its children with it
/// when it is dropped.
pub struct Page(*mut lvgl::lv_obj_t);

impl Page {
    /// A page with this background, on top of what is on the display.
    #[must_use]
    pub fn new(_screen: &crate::screen::Screen, background: [u8; 3]) -> Self {
        // SAFETY: the screen proves that LVGL is started and that this is its thread; the
        // active screen always exists.
        unsafe {
            let page = plain_box(lvgl::lv_screen_active());

            lvgl::lv_obj_set_size(page, DISPLAY, DISPLAY);
            lvgl::lv_obj_set_style_bg_color(page, color(background), 0);
            lvgl::lv_obj_set_style_bg_opa(page, OPAQUE, 0);

            Self(page)
        }
    }

    /// The box, as parent for what the screen shows.
    #[must_use]
    pub fn object(&self) -> *mut lvgl::lv_obj_t {
        self.0
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        // SAFETY: the page was made on the thread of LVGL and cannot leave it.
        unsafe { lvgl::lv_obj_delete(self.0) };
    }
}
