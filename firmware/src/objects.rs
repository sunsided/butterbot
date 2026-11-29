//! Object detection: names the object in front of the camera.
//!
//! The model is a TensorFlow Lite flatbuffer in the partition `objdet`, which the stock
//! firmware wrote. It runs in TensorFlow Lite Micro, a C++ library behind the small C
//! interface in `vendor/objects`. What goes into the model and what the robot makes of its
//! scores is in [`butterbot_vision::object`].

use crate::camera::Frame;
use butterbot_vision::object::{Class, fill_input, named};
use core::ptr::NonNull;
use esp_idf_svc::sys::objects as runtime;
use esp_idf_svc::sys::{self, EspError};

/// Name of the partition with the model.
const PARTITION: &core::ffi::CStr = c"objdet";

/// Working memory of the model in bytes, as in the C++ firmware. It lands in external RAM.
const POOL_LEN: usize = 1024 * 1024;

/// Why the model did not load.
#[derive(Debug)]
pub enum Error {
    /// The robot has no partition for the model.
    NoPartition,
    /// The partition cannot be mapped into memory.
    Map(EspError),
    /// The partition does not hold a model this runtime can run, or memory ran out.
    Model,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NoPartition => f.write_str("no partition with the object model"),
            Self::Map(error) => write!(f, "cannot map the object model: {error}"),
            Self::Model => f.write_str("the object model cannot be prepared"),
        }
    }
}

impl std::error::Error for Error {}

/// The model partition, mapped into memory. Dropping it removes the mapping.
struct Mapping {
    /// Start of the mapped partition.
    data: *const core::ffi::c_void,
    /// The handle of the mapping.
    handle: sys::esp_partition_mmap_handle_t,
}

impl Mapping {
    /// Maps the whole model partition.
    fn new() -> Result<Self, Error> {
        // SAFETY: the label is a valid string; the call returns null or a partition entry
        // that lives as long as the program.
        let partition = unsafe {
            sys::esp_partition_find_first(
                sys::esp_partition_type_t_ESP_PARTITION_TYPE_ANY,
                sys::esp_partition_subtype_t_ESP_PARTITION_SUBTYPE_ANY,
                PARTITION.as_ptr(),
            )
            .as_ref()
        }
        .ok_or(Error::NoPartition)?;

        let mut data = core::ptr::null();
        let mut handle = 0;
        let size = usize::try_from(partition.size).map_err(|_| Error::NoPartition)?;

        // SAFETY: the partition entry is valid, the range is the whole partition, and the two
        // out parameters are valid for the call.
        sys::esp!(unsafe {
            sys::esp_partition_mmap(
                partition,
                0,
                size,
                sys::esp_partition_mmap_memory_t_ESP_PARTITION_MMAP_DATA,
                &raw mut data,
                &raw mut handle,
            )
        })
        .map_err(Error::Map)?;

        Ok(Self { data, handle })
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: the handle came from `esp_partition_mmap` and is released once.
        unsafe { sys::esp_partition_munmap(self.handle) };
    }
}

/// The object model, ready to run. Dropping it unloads it.
pub struct Detector {
    /// The model on the C++ side; valid until dropped. Declared first, so that it goes
    /// before the memory it points into.
    model: NonNull<runtime::objects_model>,
    /// The working memory of the model. Never resized, so it stays in place.
    _pool: Vec<u8>,
    /// The mapped flatbuffer the model reads its weights from.
    _mapping: Mapping,
}

impl Detector {
    /// Loads the model from its partition.
    ///
    /// # Errors
    ///
    /// See [`Error`].
    pub fn load() -> Result<Self, Error> {
        let mapping = Mapping::new()?;
        let mut pool = vec![0_u8; POOL_LEN];

        // SAFETY: the mapping and the pool are valid and stay in place until the model is
        // freed: the detector owns both and drops the model first.
        let model = unsafe { runtime::objects_new(mapping.data, pool.as_mut_ptr(), pool.len()) };
        let model = NonNull::new(model).ok_or(Error::Model)?;

        Ok(Self {
            model,
            _pool: pool,
            _mapping: mapping,
        })
    }

    /// How many bytes of its working memory the model uses.
    #[must_use]
    pub fn pool_used(&self) -> usize {
        // SAFETY: the model is valid.
        unsafe { runtime::objects_pool_used(self.model.as_ptr()) }
    }

    /// Runs the model on a picture and returns its raw scores, one per [`Class`] in the
    /// order of [`Class::ALL`]; 255 is certain. `None` if the picture or the model has
    /// another size than expected, or the run fails.
    pub fn scores(&mut self, picture: &Frame<'_>) -> Option<Vec<u8>> {
        // SAFETY: the model is valid.
        let input = unsafe { runtime::objects_input(self.model.as_ptr()) };

        // SAFETY: the runtime owns `len` bytes at `data` for as long as the model lives, and
        // nothing else uses them while `self` is borrowed exclusively.
        let input = unsafe {
            core::slice::from_raw_parts_mut(NonNull::new(input.data)?.as_ptr(), input.len)
        };

        if !fill_input(picture.pixels(), input) {
            return None;
        }

        // SAFETY: the model is valid and its input is filled.
        if !unsafe { runtime::objects_run(self.model.as_ptr()) } {
            return None;
        }

        // SAFETY: the model is valid.
        let output = unsafe { runtime::objects_output(self.model.as_ptr()) };

        // SAFETY: as for the input; the run above filled it.
        let scores =
            unsafe { core::slice::from_raw_parts(NonNull::new(output.data)?.as_ptr(), output.len) };

        (scores.len() == Class::ALL.len()).then(|| scores.to_vec())
    }

    /// The objects the robot names in a picture: none, one, or the two most likely. Empty
    /// too if the model could not run.
    pub fn detect(&mut self, picture: &Frame<'_>) -> Vec<Class> {
        self.scores(picture)
            .map(|scores| named(&scores))
            .unwrap_or_default()
    }
}

impl Drop for Detector {
    fn drop(&mut self) {
        // SAFETY: the model came from `objects_new` and is freed once, before the pool and
        // the mapping it points into.
        unsafe { runtime::objects_free(self.model.as_ptr()) };
    }
}

// SAFETY: the model is used by one thread at a time (`scores` takes `&mut self`), and the
// runtime keeps no thread-local state.
unsafe impl Send for Detector {}
