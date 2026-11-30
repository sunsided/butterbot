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
