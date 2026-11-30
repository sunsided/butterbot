//! The screen of remote control: the picture of the camera of the robot, over the whole
//! display. `RCScreen` of the C++ firmware.

use crate::feed::{PICTURE_LEN, SIDE};
use crate::screen::Screen;
use crate::top_bar::TopBar;
use crate::ui::Page;
use butterbot_behaviour::battery::Level;
use butterbot_controller::settings::Colors;
use esp_idf_svc::sys::lvgl;

/// The screen of remote control.
pub struct Remote {
    /// What the screen is drawn on. Dropped first: it takes the image with it, before
    /// what the image shows goes.
    _page: Page,
    /// The bar on top, over the picture.
    pub bar: TopBar,
    /// Shows the picture.
    image: *mut lvgl::lv_obj_t,
    /// The picture on screen: [`PICTURE_LEN`] bytes, black until the first one arrives.
    /// LVGL reads it through `description`, so it is never resized.
    pixels: Vec<u8>,
    /// What LVGL knows about the picture. Boxed: LVGL keeps its address.
    _description: Box<lvgl::lv_image_dsc_t>,
}

impl Remote {
    /// Builds the screen, black until the first picture. The pictures of the theme must
    /// be loaded, for the bar.
    #[must_use]
    pub fn open(screen: &Screen, colors: Colors, controller: Level) -> Self {
        let page = Page::new(screen, [0, 0, 0]);
        let pixels = vec![0; PICTURE_LEN];
        let mut description = Box::new(lvgl::lv_image_dsc_t {
            data_size: SIDE * SIDE * 2,
            data: pixels.as_ptr(),
            ..Default::default()
        });

        description.header.set_magic(lvgl::LV_IMAGE_HEADER_MAGIC);
        description
            .header
            .set_cf(lvgl::lv_color_format_t_LV_COLOR_FORMAT_RGB565);
        description.header.set_w(SIDE);
        description.header.set_h(SIDE);
        description.header.set_stride(2 * SIDE);

        // SAFETY: the page is alive and this is the thread of LVGL, as the screen proves.
        // Description and pixels live at fixed addresses for as long as the image: the
        // page, and with it the image, is dropped first.
        let image = unsafe {
            let image = lvgl::lv_image_create(page.object());

            lvgl::lv_obj_set_pos(image, 0, 0);
            lvgl::lv_image_set_src(image, (&raw const *description).cast());
            image
        };
        // SAFETY: as above. Made after the image, so it is drawn over it.
        let bar = unsafe { TopBar::new(page.object(), colors, controller) };

        Self {
            bar,
            _page: page,
            image,
            pixels,
            _description: description,
        }
    }

    /// Lets `fill` write a new picture and shows it if `fill` says it did.
    pub fn show(&mut self, fill: impl FnOnce(&mut [u8]) -> bool) {
        if fill(&mut self.pixels) {
            // SAFETY: the image lives as long as the screen, on the thread of LVGL.
            unsafe { lvgl::lv_obj_invalidate(self.image) };
        }
    }
}
