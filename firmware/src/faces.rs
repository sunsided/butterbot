//! Face detection: finds faces in the pictures of the camera.
//!
//! The model is Espressif's, a C++ library behind the small C interface in `vendor/faces`.
//! The models are read from the partitions `human_face_det` and `human_face_feat`, which the
//! stock firmware wrote.

use crate::camera::Frame;
use butterbot_vision::face::Face;
use core::ffi::CStr;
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
        let mut search = Search::of(picture);

        let Some((pixels, width, height)) = search.picture else {
            return Vec::new();
        };

        // SAFETY: the detector is valid; `Search` vouches for the pixels and has room for
        // `MAX_FACES` boxes.
        let found = unsafe {
            model::faces_detect(
                self.detector.as_ptr(),
                pixels.as_ptr(),
                width,
                height,
                search.boxes.as_mut_ptr(),
                MAX_FACES,
            )
        };

        search.faces(found)
    }
}

/// The two ends of a call to the models: the picture going in and room for the boxes coming
/// out.
struct Search<'a> {
    /// The pixels with the width and height of the picture. `None` if the picture is not
    /// one the models can take; then no call is made.
    picture: Option<(&'a [u8], u16, u16)>,
    /// Room for the boxes.
    boxes: [model::faces_box; MAX_FACES],
}

impl<'a> Search<'a> {
    /// Prepares a call for a picture. Checks that the picture holds two bytes for each of
    /// its pixels, which the models rely on.
    fn of(picture: &'a Frame<'_>) -> Self {
        let unset = model::faces_box {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
            score: 0.0,
        };
        let pixels = picture.pixels();
        let size = u16::try_from(picture.width())
            .ok()
            .zip(u16::try_from(picture.height()).ok());

        let picture = size
            .filter(|&(width, height)| pixels.len() >= usize::from(width) * usize::from(height) * 2)
            .map(|(width, height)| (pixels, width, height));

        Self {
            picture,
            boxes: [unset; MAX_FACES],
        }
    }

    /// The faces after a call that found `found` of them.
    fn faces(&self, found: usize) -> Vec<Face> {
        self.boxes[..found.min(MAX_FACES)]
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

/// The faces the robot knows, kept in a file, with the model that tells faces apart.
/// Dropping it unloads the model; the file stays.
pub struct Recognizer {
    /// The recognizer on the C++ side; valid until dropped.
    recognizer: NonNull<model::faces_recognizer>,
}

impl Recognizer {
    /// Loads the model and the known faces from the file at `path`. **Creates the file,
    /// without faces, if it does not exist.** `None` if there is no memory.
    #[must_use]
    pub fn open(path: &CStr) -> Option<Self> {
        // SAFETY: `path` is a valid string, which the C++ side copies. The call returns null
        // or a recognizer that stays valid until it is freed.
        let recognizer = NonNull::new(unsafe { model::faces_recognizer_new(path.as_ptr()) })?;

        Some(Self { recognizer })
    }

    /// The number of known faces.
    #[must_use]
    pub fn known(&self) -> usize {
        // SAFETY: the recognizer is valid.
        let known = unsafe { model::faces_known(self.recognizer.as_ptr()) };

        usize::try_from(known).unwrap_or(0)
    }

    /// Forgets all known faces, in the file too. Returns whether that worked.
    pub fn forget(&mut self) -> bool {
        // SAFETY: the recognizer is valid.
        unsafe { model::faces_forget(self.recognizer.as_ptr()) }
    }

    /// Searches a picture for faces and compares the largest with the known ones. Returns
    /// the faces, and how alike the largest and the best known face are (0 to 1) if it is
    /// a known one.
    pub fn look(
        &mut self,
        detector: &mut Detector,
        picture: &Frame<'_>,
    ) -> (Vec<Face>, Option<f32>) {
        let mut search = Search::of(picture);

        let Some((pixels, width, height)) = search.picture else {
            return (Vec::new(), None);
        };

        // SAFETY: detector and recognizer are valid; `Search` vouches for the pixels and has
        // room for `MAX_FACES` boxes.
        let outcome = unsafe {
            model::faces_look(
                detector.detector.as_ptr(),
                self.recognizer.as_ptr(),
                pixels.as_ptr(),
                width,
                height,
                search.boxes.as_mut_ptr(),
                MAX_FACES,
            )
        };

        (
            search.faces(outcome.found),
            outcome.matched.then_some(outcome.similarity),
        )
    }

    /// Searches a picture for faces and stores the largest as a known face, in the file
    /// too. Returns the faces and whether one was stored.
    pub fn learn(&mut self, detector: &mut Detector, picture: &Frame<'_>) -> (Vec<Face>, bool) {
        let mut search = Search::of(picture);

        let Some((pixels, width, height)) = search.picture else {
            return (Vec::new(), false);
        };

        // SAFETY: as in `look`.
        let outcome = unsafe {
            model::faces_learn(
                detector.detector.as_ptr(),
                self.recognizer.as_ptr(),
                pixels.as_ptr(),
                width,
                height,
                search.boxes.as_mut_ptr(),
                MAX_FACES,
            )
        };

        (search.faces(outcome.found), outcome.matched)
    }
}

impl Drop for Recognizer {
    fn drop(&mut self) {
        // SAFETY: the recognizer came from `faces_recognizer_new` and is freed once.
        unsafe { model::faces_recognizer_free(self.recognizer.as_ptr()) };
    }
}

// SAFETY: as for `Detector`; the methods that change it take `&mut self`.
unsafe impl Send for Recognizer {}
