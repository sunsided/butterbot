//! The home screen: the bar with the two batteries on top, below it a window for what the
//! robot does, or the guide to the buttons while it does nothing. `HomeScreen`, `TopBar`,
//! `GuideElement`, `HomeWindow` and `HoldPopupWindow` of the C++ firmware.
//!
//! What a window shows comes from [`butterbot_controller::windows`]. The C++ firmware gives each window its own spacing and text
//! width; here all windows share one layout.

use crate::actions::List;
use crate::movie::Movie;
use crate::pictures::Pictures;
use crate::screen::Screen;
use crate::top_bar::{BAR_HEIGHT, TopBar};
use crate::ui::{self, Page};
use butterbot_behaviour::battery::Level;
use butterbot_controller::settings::Colors;
use butterbot_controller::windows::{self, Part};
use esp_idf_svc::sys::lvgl;
use std::ffi::CString;

/// The space between the windows and the edge, in pixels.
const EDGE: i32 = 4;

/// The width of a line of text in a window, in pixels.
const TEXT_WIDTH: i32 = 80;

/// The width of a sentence in the window for what the robot does, in pixels.
const SENTENCE_WIDTH: i32 = 90;

/// The space around a picture in a window, in pixels.
const PICTURE_PADDING: i32 = 4;

/// The width of a text that moves past, such as the title of a song, in pixels.
const MARQUEE_WIDTH: i32 = 70;

/// The space between two windows, in pixels.
const WINDOW_GAP: i32 = 6;

/// How long a window takes to fade away, in ms.
const FADE_MS: u32 = 500;

/// How long a window takes to slide in, in ms. The C++ firmware leaves the time to LVGL,
/// which takes it from the distance.
const SLIDE_MS: u32 = 300;

/// What the guide says about the buttons.
const GUIDE: [&str; 5] = [
    "Override: Hold for RC",
    "Poke: Existential dread",
    "Shut up: (Un)Mute",
    "Summon: Press to listen, hold to summon",
    "Joystick press: Actions",
];

/// A window: a title bar and a framed box below it.
pub(crate) struct Window {
    /// The whole window.
    pub(crate) object: *mut lvgl::lv_obj_t,
    /// The framed box, for the content.
    pub(crate) content: *mut lvgl::lv_obj_t,
    /// The bar with the title.
    pub(crate) title_bar: *mut lvgl::lv_obj_t,
    /// The title.
    title_label: *mut lvgl::lv_obj_t,
    /// The picture that cuts the top right corner.
    pub(crate) corner: *mut lvgl::lv_obj_t,
    /// The moving pictures in the content.
    movies: Vec<Movie>,
    /// The bar that fills while a button is held, in a pop-up.
    bar: Option<*mut lvgl::lv_obj_t>,
    /// When the window appeared, in ms.
    since_ms: u32,
    /// The time the bar takes, in ms.
    fill_ms: u32,
}

impl Window {
    /// A window without content. Call [`Window::fit`] once the content is in.
    pub(crate) unsafe fn new(
        parent: *mut lvgl::lv_obj_t,
        title: &str,
        colors: Colors,
        now_ms: u32,
    ) -> Self {
        // SAFETY: the caller hands in a living parent on the thread of LVGL.
        unsafe {
            let object = ui::plain_box(parent);
            let title_bar = ui::plain_box(object);
            let title_label = ui::label(title_bar, title, colors.tertiary);
            let corner = ui::image(object, c"S:/corner.bin");
            let content = ui::plain_box(object);

            lvgl::lv_obj_set_size(object, ui::SIZE_CONTENT, ui::SIZE_CONTENT);
            ui::set_flow(object, true, lvgl::lv_flex_align_t_LV_FLEX_ALIGN_CENTER);
            lvgl::lv_obj_set_style_bg_color(object, ui::color(colors.tertiary), 0);
            lvgl::lv_obj_set_style_bg_image_src(object, c"S:/grid.bin".as_ptr().cast(), 0);
            lvgl::lv_obj_set_style_pad_row(object, 0, 0);

            lvgl::lv_obj_set_size(title_bar, ui::SIZE_CONTENT, 6);
            ui::set_flow(title_bar, false, lvgl::lv_flex_align_t_LV_FLEX_ALIGN_START);
            ui::set_padding(title_bar, 1, 0);
            lvgl::lv_obj_set_style_bg_color(title_bar, ui::color(colors.primary), 0);
            lvgl::lv_obj_set_style_bg_opa(title_bar, ui::OPAQUE, 0);
            lvgl::lv_obj_set_style_pad_right(title_label, 6, 0);
            lvgl::lv_obj_set_style_pad_left(title_label, 1, 0);

            ui::set_flow(content, true, lvgl::lv_flex_align_t_LV_FLEX_ALIGN_CENTER);
            lvgl::lv_obj_set_size(content, ui::SIZE_CONTENT, ui::SIZE_CONTENT);
            lvgl::lv_obj_set_style_border_width(content, 1, 0);
            lvgl::lv_obj_set_style_border_color(content, ui::color(colors.primary), 0);
            ui::set_padding(content, 1, 1);
            lvgl::lv_obj_set_style_bg_opa(content, ui::TRANSPARENT, 0);

            ui::set_floating(corner);
            lvgl::lv_obj_set_size(corner, 6, 6);
            lvgl::lv_obj_set_style_bg_color(corner, ui::color(colors.tertiary), 0);
            lvgl::lv_obj_set_style_bg_opa(corner, ui::OPAQUE, 0);

            Self {
                object,
                content,
                title_bar,
                title_label,
                corner,
                movies: Vec::new(),
                bar: None,
                since_ms: now_ms,
                fill_ms: 0,
            }
        }
    }

    /// Makes title bar and content equally wide, and puts the corner in its place. Call it
    /// whenever the content changed.
    unsafe fn fit(&self) {
        let Self {
            title_bar,
            title_label,
            corner,
            ..
        } = *self;

        // SAFETY: all objects belong to this living window.
        unsafe {
            // Forget the widths of the fit before.
            lvgl::lv_obj_set_width(self.object, ui::SIZE_CONTENT);
            lvgl::lv_obj_set_width(self.content, ui::SIZE_CONTENT);
            lvgl::lv_obj_set_width(title_bar, ui::SIZE_CONTENT);
            lvgl::lv_obj_update_layout(self.content);
            lvgl::lv_obj_update_layout(title_bar);

            let content_width = lvgl::lv_obj_get_width(self.content);
            let title_width = lvgl::lv_obj_get_width(title_label);

            if content_width > title_width {
                lvgl::lv_obj_set_size(title_bar, content_width, 6);
                lvgl::lv_obj_set_width(self.object, content_width);
            } else {
                lvgl::lv_obj_set_width(self.content, title_width + 2);
            }

            lvgl::lv_obj_align_to(
                corner,
                self.object,
                lvgl::lv_align_t_LV_ALIGN_TOP_RIGHT,
                0,
                0,
            );
        }
    }

    /// Adds a text of this width to the content; it wraps.
    unsafe fn add_text(&self, text: &str, width: i32, colors: Colors) -> *mut lvgl::lv_obj_t {
        // SAFETY: the content lives as long as the window.
        unsafe { sentence(self.content, text, width, colors) }
    }

    /// Adds a part of what the robot does to `parent`, which is the content or a row in
    /// it. `in_row` says which; `centred` centres a sentence.
    unsafe fn add_part(
        &mut self,
        pictures: &Pictures,
        parent: *mut lvgl::lv_obj_t,
        part: &Part,
        colors: Colors,
        (in_row, centred): (bool, bool),
    ) {
        // SAFETY: the parent belongs to this living window, which outlives its movies.
        unsafe {
            match part {
                Part::Picture(name) => {
                    if let Ok(path) = CString::new(format!("S:/{name}")) {
                        let image = ui::image(parent, &path);

                        ui::set_padding(image, if in_row { 2 } else { PICTURE_PADDING }, 2);
                    }
                }
                Part::Movie(folder) => {
                    if let Some(movie) = Movie::start(pictures, parent, &format!("/{folder}"), true)
                    {
                        ui::set_padding(movie.image(), PICTURE_PADDING, PICTURE_PADDING);
                        self.movies.push(movie);
                    }
                }
                Part::Text(text) => {
                    let width = if in_row {
                        ui::SIZE_CONTENT
                    } else {
                        SENTENCE_WIDTH
                    };
                    let label = sentence(parent, text, width, colors);

                    if centred {
                        lvgl::lv_obj_set_style_text_align(
                            label,
                            lvgl::lv_text_align_t_LV_TEXT_ALIGN_CENTER,
                            0,
                        );
                    }
                }
                Part::Marquee(text) => {
                    let label = ui::label(parent, text, colors.primary);

                    lvgl::lv_label_set_long_mode(
                        label,
                        lvgl::lv_label_long_mode_t_LV_LABEL_LONG_SCROLL_CIRCULAR,
                    );
                    lvgl::lv_obj_set_width(label, MARQUEE_WIDTH);
                }
                Part::Clock(text) => {
                    let label = ui::label(parent, text, colors.primary);

                    lvgl::lv_obj_set_style_text_font(label, ui::clock_font(), 0);
                    lvgl::lv_obj_set_style_text_letter_space(label, 2, 0);
                    ui::set_padding(label, 4, 12);
                }
                Part::Row(parts) => {
                    let row = ui::plain_box(parent);

                    lvgl::lv_obj_set_size(row, ui::SIZE_CONTENT, ui::SIZE_CONTENT);
                    ui::set_flow(row, false, lvgl::lv_flex_align_t_LV_FLEX_ALIGN_CENTER);
                    lvgl::lv_obj_set_style_bg_opa(row, ui::TRANSPARENT, 0);
                    ui::set_padding(row, 2, 2);

                    for part in parts {
                        self.add_part(pictures, row, part, colors, (true, false));
                    }
                }
            }
        }
    }
}

/// Makes a text of this width in `parent`; it wraps.
unsafe fn sentence(
    parent: *mut lvgl::lv_obj_t,
    text: &str,
    width: i32,
    colors: Colors,
) -> *mut lvgl::lv_obj_t {
    // SAFETY: the caller hands in a living parent on the thread of LVGL.
    unsafe {
        let label = ui::label(parent, text, colors.primary);

        lvgl::lv_obj_set_style_text_line_space(label, 3, 0);
        lvgl::lv_obj_set_size(label, width, ui::SIZE_CONTENT);
        ui::set_padding(label, 2, 2);

        label
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // The timers go before the pictures they change.
        self.movies.clear();

        // SAFETY: the window was made on the thread of LVGL and cannot leave it; its
        // parent outlives it, because the home screen drops its windows first.
        unsafe { lvgl::lv_obj_delete(self.object) };
    }
}

/// The home screen.
pub struct Home {
    /// The colours of the theme.
    colors: Colors,
    /// The bar on top.
    pub bar: TopBar,
    /// The box the windows are in.
    container: *mut lvgl::lv_obj_t,
    /// The guide to the buttons.
    guide: *mut lvgl::lv_obj_t,
    /// The text shown while the robot enters remote control.
    loading: *mut lvgl::lv_obj_t,
    /// The window for what the robot does.
    window: Option<Window>,
    /// The window that was there before, while it fades, and since when it does, in ms.
    leaving: Option<(Window, u32)>,
    /// Since when the window slides in, in ms, and from how far above, in pixels.
    slide: Option<(u32, i32)>,
    /// The pop-up of a held button.
    popup: Option<Window>,
    /// The list of actions, over everything but the bar.
    actions: Option<List>,
    /// What the screen is drawn on. Dropped last: it takes everything else with it.
    page: Page,
}

impl Home {
    /// Builds the home screen. The pictures of the theme have to be loaded.
    #[must_use]
    pub fn open(screen: &Screen, colors: Colors, controller: Level) -> Self {
        let page = Page::new(screen, colors.tertiary);

        // SAFETY: the page is alive and this is the thread of LVGL, as the screen proves.
        unsafe {
            let bar = TopBar::new(page.object(), colors, controller);
            let container = ui::plain_box(page.object());

            lvgl::lv_obj_set_pos(container, 0, BAR_HEIGHT);
            lvgl::lv_obj_set_size(container, ui::DISPLAY, ui::DISPLAY - BAR_HEIGHT);
            ui::set_padding(container, EDGE, EDGE);
            ui::set_flow(container, true, lvgl::lv_flex_align_t_LV_FLEX_ALIGN_START);
            lvgl::lv_obj_set_style_pad_row(container, WINDOW_GAP, 0);
            lvgl::lv_obj_set_style_bg_color(container, ui::color(colors.tertiary), 0);
            lvgl::lv_obj_set_style_bg_opa(container, ui::OPAQUE, 0);

            let loading = ui::label(container, "Loading RC...", colors.primary);

            ui::set_floating(loading);
            ui::set_hidden(loading, true);
            lvgl::lv_obj_align(loading, lvgl::lv_align_t_LV_ALIGN_CENTER, 0, 0);

            Self {
                colors,
                bar,
                container,
                guide: guide(container, colors),
                loading,
                window: None,
                leaving: None,
                slide: None,
                popup: None,
                actions: None,
                page,
            }
        }
    }

    /// Shows a window for what the robot does. It slides in from above, and the window
    /// that was there fades below it. The pictures of the theme must be loaded.
    pub fn show(&mut self, pictures: &Pictures, content: &windows::Window, now_ms: u32) {
        self.leaving = self.window.take().map(|window| (window, now_ms));
        self.update(pictures, content, now_ms);

        if let Some(window) = &self.window {
            // SAFETY: the window was just made and lives in the container.
            let height = unsafe {
                lvgl::lv_obj_update_layout(self.container);
                lvgl::lv_obj_get_height(window.object)
            };

            self.slide = Some((now_ms, height + WINDOW_GAP));
        }

        self.animate(now_ms);
    }

    /// Whether a window is fading; the next one waits for that.
    #[must_use]
    pub fn is_fading(&self) -> bool {
        self.leaving.is_some()
    }

    /// Moves the window that slides in and dims the one that fades, as far as both are
    /// at the time `now_ms`.
    fn animate(&mut self, now_ms: u32) {
        let mut offset = 0;

        if let Some((since_ms, distance)) = self.slide {
            let passed = now_ms.wrapping_sub(since_ms);

            if passed >= SLIDE_MS {
                self.slide = None;
            } else {
                let left = i32::try_from(SLIDE_MS - passed).unwrap_or(0);

                offset = -distance * left / i32::try_from(SLIDE_MS).unwrap_or(1);
            }
        }

        if let Some((_, since_ms)) = self.leaving
            && now_ms.wrapping_sub(since_ms) >= FADE_MS
        {
            self.leaving = None;
        }

        // SAFETY: the windows live as long as this holds them.
        unsafe {
            if let Some(window) = &self.window {
                lvgl::lv_obj_set_style_translate_y(window.object, offset, 0);
            }

            if let Some((window, since_ms)) = &self.leaving {
                let left = FADE_MS - now_ms.wrapping_sub(*since_ms);
                let opacity = u8::try_from(left * 255 / FADE_MS).unwrap_or(u8::MAX);

                lvgl::lv_obj_set_style_translate_y(window.object, offset, 0);
                lvgl::lv_obj_set_style_opa(window.object, opacity, 0);
            }
        }
    }

    /// Puts a window for what the robot does in the place of the one on screen, at once.
    /// The pictures of the theme must be loaded.
    pub fn update(&mut self, pictures: &Pictures, content: &windows::Window, now_ms: u32) {
        self.window = None;

        // SAFETY: the container lives as long as the page.
        unsafe {
            let mut window = Window::new(self.container, content.title, self.colors, now_ms);
            // A sentence below a picture is centred, one on its own is not.
            let centred = content.parts.len() > 1;
            let parent = window.content;

            for part in &content.parts {
                window.add_part(pictures, parent, part, self.colors, (false, centred));
            }

            window.fit();
            // On top of a window that fades.
            lvgl::lv_obj_move_to_index(window.object, 0);
            self.window = Some(window);
        }
    }

    /// Shows the list of actions with this entry in focus. The pictures of the theme must
    /// be loaded.
    pub fn open_actions(&mut self, focus: usize) {
        self.actions = None;
        // SAFETY: the page is alive, and outlives the list: it is dropped last.
        self.actions = Some(unsafe { List::open(self.page.object(), self.colors, focus) });
    }

    /// Moves the focus in the list of actions.
    pub fn focus_action(&mut self, index: usize) {
        if let Some(actions) = &mut self.actions {
            actions.focus(index);
        }
    }

    /// Removes the list of actions.
    pub fn close_actions(&mut self) {
        self.actions = None;
    }

    /// Lets the window for what the robot does fade away.
    pub fn clear(&mut self, now_ms: u32) {
        self.slide = None;
        self.leaving = self.window.take().map(|window| (window, now_ms));
    }

    /// Shows the pop-up of a held button, with a bar that fills in `fill_ms`.
    pub fn hold(&mut self, title: &str, fill_ms: u32, now_ms: u32) {
        self.popup = None;

        // SAFETY: the page is alive.
        unsafe {
            let mut popup = Window::new(self.page.object(), title, self.colors, now_ms);
            let bar = lvgl::lv_bar_create(popup.content);

            lvgl::lv_bar_set_range(bar, 0, 100);
            lvgl::lv_obj_set_size(bar, TEXT_WIDTH, 8);
            lvgl::lv_obj_set_style_radius(bar, 0, 0);
            lvgl::lv_obj_set_style_radius(bar, 0, lvgl::LV_PART_INDICATOR);
            ui::set_padding(bar, 1, 1);
            lvgl::lv_obj_set_style_border_width(bar, 1, 0);
            lvgl::lv_obj_set_style_border_color(bar, ui::color(self.colors.primary), 0);
            lvgl::lv_obj_set_style_bg_color(bar, ui::color(self.colors.tertiary), 0);
            lvgl::lv_obj_set_style_bg_opa(bar, ui::OPAQUE, 0);
            lvgl::lv_obj_set_style_bg_color(
                bar,
                ui::color(self.colors.primary),
                lvgl::LV_PART_INDICATOR,
            );
            lvgl::lv_obj_set_style_bg_opa(bar, ui::OPAQUE, lvgl::LV_PART_INDICATOR);
            popup.fit();
            lvgl::lv_obj_update_layout(popup.object);
            lvgl::lv_obj_align(popup.object, lvgl::lv_align_t_LV_ALIGN_CENTER, 0, 0);

            popup.bar = Some(bar);
            popup.fill_ms = fill_ms.max(1);
            self.popup = Some(popup);
        }
    }

    /// Replaces the bar of the pop-up with a text.
    pub fn hint(&mut self, text: &str) {
        let Some(popup) = &mut self.popup else {
            return;
        };

        // SAFETY: the pop-up and its bar are alive.
        unsafe {
            if let Some(bar) = popup.bar.take() {
                lvgl::lv_obj_delete(bar);
            }

            ui::set_hidden(popup.object, false);
            popup.add_text(text, TEXT_WIDTH, self.colors);
            popup.fit();
            lvgl::lv_obj_update_layout(popup.object);
            lvgl::lv_obj_align(popup.object, lvgl::lv_align_t_LV_ALIGN_CENTER, 0, 0);
        }
    }

    /// Removes the pop-up.
    pub fn clear_popup(&mut self) {
        self.popup = None;
    }

    /// Lets time pass: the bar of the pop-up fills, batteries move, and the guide shows
    /// only while nothing else is on screen. `quiet` says that no window waits either.
    pub fn tick(&mut self, now_ms: u32, quiet: bool, loading: bool) {
        self.bar.tick(now_ms);
        self.animate(now_ms);

        let empty = self.window.is_none() && self.leaving.is_none();
        let free = quiet && empty && self.popup.is_none() && !loading;

        // SAFETY: guide, text and pop-up live as long as the page.
        unsafe {
            ui::set_hidden(self.guide, !free);
            ui::set_hidden(self.loading, !loading);

            if let Some(Window {
                object,
                bar: Some(bar),
                since_ms,
                fill_ms,
                ..
            }) = self.popup
            {
                let passed = now_ms.wrapping_sub(since_ms).min(fill_ms);
                let value = i32::try_from(passed * 100 / fill_ms).unwrap_or(100);

                lvgl::lv_bar_set_value(bar, value, lvgl::lv_anim_enable_t_LV_ANIM_OFF);
                // A full bar has done its work.
                ui::set_hidden(object, passed >= fill_ms);
            }
        }
    }
}

/// Builds the guide to the buttons in the middle of the box for the windows.
unsafe fn guide(container: *mut lvgl::lv_obj_t, colors: Colors) -> *mut lvgl::lv_obj_t {
    // SAFETY: the caller hands in a living container on the thread of LVGL.
    unsafe {
        let guide = ui::plain_box(container);

        ui::set_floating(guide);
        lvgl::lv_obj_set_size(guide, ui::percent(100), ui::SIZE_CONTENT);
        ui::set_flow(guide, true, lvgl::lv_flex_align_t_LV_FLEX_ALIGN_CENTER);
        lvgl::lv_obj_set_style_pad_row(guide, 8, 0);
        lvgl::lv_obj_set_style_bg_opa(guide, ui::TRANSPARENT, 0);

        for line in GUIDE {
            let label = ui::label(guide, line, colors.primary);

            lvgl::lv_label_set_long_mode(label, lvgl::lv_label_long_mode_t_LV_LABEL_LONG_WRAP);
            lvgl::lv_obj_set_width(label, ui::percent(100));
            lvgl::lv_obj_set_style_text_line_space(label, 3, 0);
            lvgl::lv_obj_set_style_text_align(label, lvgl::lv_text_align_t_LV_TEXT_ALIGN_CENTER, 0);
        }

        lvgl::lv_obj_align(guide, lvgl::lv_align_t_LV_ALIGN_CENTER, 0, 0);

        guide
    }
}
