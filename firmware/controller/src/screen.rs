//! LVGL, the user interface library of the C++ firmware, drawing on the display.
//!
//! LVGL is not made for several threads: everything that touches it has to run on the
//! thread that called [`Screen::start`].

use crate::display::{Panel, SIZE};
use esp_idf_svc::sys::{self, lvgl};
use std::ffi::c_void;
use std::marker::PhantomData;

/// Bytes of the picture LVGL draws into: two for each pixel.
const BUFFER_BYTES: u32 = SIZE as u32 * SIZE as u32 * 2;

/// The user interface library, set up for the display.
pub struct Screen {
    /// LVGL belongs to the thread that started it.
    _one_thread: PhantomData<*mut ()>,
}

impl Screen {
    /// Starts LVGL and hands it the display. Call this once.
    #[must_use]
    pub fn start(panel: Panel) -> Self {
        let buffer = Box::leak(vec![0_u8; BUFFER_BYTES as usize].into_boxed_slice());
        let panel = Box::into_raw(Box::new(panel));

        // SAFETY: `lv_init` comes first and once. The buffer and the panel live for the
        // rest of the program, and LVGL uses them from this thread only.
        unsafe {
            lvgl::lv_init();
            lvgl::lv_tick_set_cb(Some(now_ms));

            let display = lvgl::lv_display_create(i32::from(SIZE), i32::from(SIZE));

            lvgl::lv_display_set_color_format(
                display,
                lvgl::lv_color_format_t_LV_COLOR_FORMAT_RGB565,
            );
            lvgl::lv_display_set_user_data(display, panel.cast());
            lvgl::lv_display_set_flush_cb(display, Some(flush));
            lvgl::lv_display_set_buffers(
                display,
                buffer.as_mut_ptr().cast(),
                core::ptr::null_mut(),
                BUFFER_BYTES,
                lvgl::lv_display_render_mode_t_LV_DISPLAY_RENDER_MODE_PARTIAL,
            );
        }

        Self {
            _one_thread: PhantomData,
        }
    }

    /// Lets LVGL draw and run its timers. Returns after how many ms it wants to be called
    /// again, at most the time between two pictures.
    #[must_use]
    pub fn update(&mut self) -> u32 {
        // SAFETY: LVGL is started, and `self` cannot leave the thread that started it.
        let wait = unsafe { lvgl::lv_timer_handler() };

        wait.clamp(1, lvgl::LV_DEF_REFR_PERIOD)
    }
}

/// The time since start in ms, for LVGL. Wraps after 49 days, which LVGL expects.
extern "C" fn now_ms() -> u32 {
    // SAFETY: plain call into ESP-IDF.
    let micros = unsafe { sys::esp_timer_get_time() };

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "wraps on purpose, see above"
    )]
    let millis = (micros / 1_000) as u32;

    millis
}

/// Sends a part of the picture to the display; LVGL calls this.
unsafe extern "C" fn flush(
    display: *mut lvgl::lv_display_t,
    area: *const lvgl::lv_area_t,
    pixels: *mut u8,
) {
    // SAFETY: LVGL passes the display this function was registered for, a valid area and
    // the pixels of that area. The user data is the panel that `Screen::start` leaked.
    unsafe {
        let area = &*area;
        let panel = &mut *lvgl::lv_display_get_user_data(display).cast::<Panel>();
        let corner = |x: i32, y: i32| (u16::try_from(x).ok(), u16::try_from(y).ok());

        if let ((Some(left), Some(top)), (Some(right), Some(bottom))) =
            (corner(area.x1, area.y1), corner(area.x2, area.y2))
        {
            let count = u32::from(right - left + 1) * u32::from(bottom - top + 1);

            // The display wants the high byte of a pixel first.
            lvgl::lv_draw_sw_rgb565_swap(pixels.cast::<c_void>(), count);

            let bytes = core::slice::from_raw_parts(pixels, count as usize * 2);

            if let Err(error) = panel.draw((left, top), (right, bottom), bytes) {
                log::warn!("display not written: {error}");
            }
        }

        lvgl::lv_display_flush_ready(display);
    }
}
