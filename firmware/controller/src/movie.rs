//! A moving picture: a folder of pictures that are shown one after the other, each for its
//! own time. `LVGIF` of the C++ firmware.

use crate::pictures::Pictures;
use butterbot_controller::assets::Animation;
use esp_idf_svc::sys::lvgl;
use std::ffi::CString;

/// What the timer of a movie works on.
struct Reel {
    /// The object that shows the picture.
    image: *mut lvgl::lv_obj_t,
    /// The folder of the pictures on the drive of LVGL, for example `S:/intro`.
    folder: String,
    /// How long each picture is shown, in ms. Never empty.
    durations_ms: Vec<u32>,
    /// The picture on screen.
    index: usize,
    /// Whether the movie starts over at its end.
    looping: bool,
    /// Whether a movie that does not loop has shown its last picture for its time.
    done: bool,
}

impl Reel {
    /// Puts the picture with the number `index` on screen.
    fn show(&mut self, index: usize) {
        self.index = index;

        let Ok(path) = CString::new(format!("{}/{index}.bin", self.folder)) else {
            return;
        };

        // SAFETY: the image lives as long as the reel, this is the thread of LVGL, and
        // LVGL copies the path.
        unsafe { lvgl::lv_image_set_src(self.image, path.as_ptr().cast()) };
    }
}

/// A moving picture on screen. It stops when this is dropped; the picture stays until its
/// parent goes.
pub struct Movie {
    /// What the timer works on; freed on drop, after the timer.
    reel: *mut Reel,
    /// Calls [`advance`] when the time of a picture is over.
    timer: *mut lvgl::lv_timer_t,
}

impl Movie {
    /// Starts the movie in `folder` of the archive in memory, for example `/intro`, as a
    /// child of `parent` and in its top left corner. Returns `None` if the folder has no
    /// valid description.
    ///
    /// # Safety
    ///
    /// `parent` must be a living LVGL object, and must outlive the movie.
    #[must_use]
    pub unsafe fn start(
        pictures: &Pictures,
        parent: *mut lvgl::lv_obj_t,
        folder: &str,
        looping: bool,
    ) -> Option<Self> {
        let description = pictures.file(&format!("{folder}/desc.bin"))?;
        let Animation { durations_ms, .. } = Animation::parse(&description)?;
        let first_ms = *durations_ms.first()?;

        // SAFETY: the pictures prove that LVGL runs on this thread; the parent is alive
        // by the contract of this function. The reel is freed only after its timer.
        unsafe {
            let reel = Box::into_raw(Box::new(Reel {
                image: lvgl::lv_image_create(parent),
                folder: format!("S:{folder}"),
                durations_ms,
                index: 0,
                looping,
                done: false,
            }));

            (*reel).show(0);

            Some(Self {
                reel,
                timer: lvgl::lv_timer_create(Some(advance), first_ms, reel.cast()),
            })
        }
    }

    /// The object that shows the pictures, for placing it.
    #[must_use]
    pub fn image(&self) -> *mut lvgl::lv_obj_t {
        // SAFETY: the reel lives as long as the movie.
        unsafe { (*self.reel).image }
    }

    /// Whether a movie that does not loop is over.
    #[must_use]
    pub fn is_done(&self) -> bool {
        // SAFETY: the reel lives as long as the movie.
        unsafe { (*self.reel).done }
    }
}

impl Drop for Movie {
    fn drop(&mut self) {
        // SAFETY: timer and reel were made in `start` and are not used after this.
        unsafe {
            lvgl::lv_timer_delete(self.timer);
            drop(Box::from_raw(self.reel));
        }
    }
}

/// Shows the next picture of a movie; its timer calls this.
unsafe extern "C" fn advance(timer: *mut lvgl::lv_timer_t) {
    // SAFETY: the user data of the timer is the reel, which outlives the timer.
    unsafe {
        let reel = &mut *lvgl::lv_timer_get_user_data(timer).cast::<Reel>();
        let next = reel.index + 1;

        if next < reel.durations_ms.len() {
            reel.show(next);
        } else if reel.looping {
            reel.show(0);
        } else {
            reel.done = true;
            lvgl::lv_timer_pause(timer);
            return;
        }

        lvgl::lv_timer_set_period(timer, reel.durations_ms[reel.index]);
    }
}
