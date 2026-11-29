//! Face detection: finds faces in the pictures of the camera.
//!
//! The model is Espressif's, a C++ library behind the small C interface in `vendor/faces`.
//! It is read from the partition `human_face_det`, which the stock firmware wrote.

use crate::camera::Frame;
use butterbot_vision::face::Face;
use core::ptr::NonNull;
use esp_idf_svc::sys::faces as model;

/// Most faces taken from one picture. The robot reacts to one of them.
const MAX_FACES: usize = 8;

/// A face detector with its model loaded. Dropping it unloads the model.
pub struct Detector {
    /// The detector on the C++ side; valid until dropped.
    detector: NonNull<model::faces_detector>,
}

impl Detector {
    /// Loads the model. `None` if there is no memory for the detector.
    #[must_use]
    pub fn load() -> Option<Self> {
        // SAFETY: the call has no preconditions; it returns null or a detector that stays
        // valid until it is freed.
        let detector = NonNull::new(unsafe { model::faces_detector_new() })?;

        Some(Self { detector })
    }

    /// Searches a picture for faces. Returns at most [`MAX_FACES`] of them, boxes in pixels
    /// of the picture.
    pub fn detect(&mut self, picture: &Frame<'_>) -> Vec<Face> {
        let unset = model::faces_box {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
            score: 0.0,
        };
        let mut boxes = [unset; MAX_FACES];
        let pixels = picture.pixels();

        // Pictures of the camera are far smaller than 65535 pixels a side; the fallback of
        // zero would make the detector see an empty picture, not read out of bounds.
        let width = u16::try_from(picture.width()).unwrap_or(0);
        let height = u16::try_from(picture.height()).unwrap_or(0);

        if pixels.len() < usize::from(width) * usize::from(height) * 2 {
            return Vec::new();
        }

        // SAFETY: the detector is valid; `pixels` holds two bytes for each of the `width` x
        // `height` pixels, as checked above; `boxes` has room for `MAX_FACES` entries.
        let found = unsafe {
            model::faces_detect(
                self.detector.as_ptr(),
                pixels.as_ptr(),
                width,
                height,
                boxes.as_mut_ptr(),
                MAX_FACES,
            )
        };

        boxes[..found.min(MAX_FACES)]
            .iter()
            .map(|face| Face {
                left: face.left,
                top: face.top,
                right: face.right,
                bottom: face.bottom,
                score: face.score,
            })
            .collect()
    }
}

impl Drop for Detector {
    fn drop(&mut self) {
        // SAFETY: the detector came from `faces_detector_new` and is freed once.
        unsafe { model::faces_detector_free(self.detector.as_ptr()) };
    }
}

// SAFETY: the detector is used by one thread at a time (`detect` takes `&mut self`), and
// the C++ side keeps no thread-local state.
unsafe impl Send for Detector {}
