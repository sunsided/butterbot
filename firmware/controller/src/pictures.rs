//! The pictures of the user interface: LVGL reads them as files of its drive `S`, and they
//! come out of the archive that is loaded from the file system of the controller.
//!
//! One archive is in memory at a time, as in the C++ firmware: the one of the intro, of
//! pairing, or of the theme in use.

use crate::screen::Screen;
use butterbot_controller::assets::{Archive, unpack};
use esp_idf_svc::sys::lvgl;
use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_void};
use std::io;
use std::marker::PhantomData;
use std::rc::Rc;

/// Where the file system of the controller is mounted.
pub const ROOT: &str = "/spiffs";

/// The archive in memory. LVGL holds a pointer to this for as long as it runs.
struct Shelf {
    /// The files LVGL can open. Open files keep the archive they came from alive.
    archive: RefCell<Rc<Archive>>,
}

/// A file LVGL has open.
struct Open {
    /// The archive the file is in.
    archive: Rc<Archive>,
    /// The name of the file in the archive.
    name: String,
    /// Where the next read starts.
    position: usize,
}

impl Open {
    /// The contents of the file.
    fn bytes(&self) -> &[u8] {
        self.archive.file(&self.name).unwrap_or_default()
    }
}

/// The pictures LVGL can show.
pub struct Pictures {
    /// The archive in memory; lives for the rest of the program.
    shelf: &'static Shelf,
    /// The pictures belong to the thread of LVGL.
    _one_thread: PhantomData<*mut ()>,
}

impl Pictures {
    /// Gives LVGL the drive `S`, empty at first. Call this once.
    #[must_use]
    pub fn new(_screen: &Screen) -> Self {
        let shelf: &'static Shelf = Box::leak(Box::new(Shelf {
            archive: RefCell::default(),
        }));
        let driver = Box::leak(Box::new(lvgl::lv_fs_drv_t::default()));

        // SAFETY: the screen proves that LVGL is started and that this is its thread. The
        // driver and the shelf live for the rest of the program.
        unsafe {
            lvgl::lv_fs_drv_init(driver);
            driver.letter = b'S' as c_char;
            driver.open_cb = Some(open);
            driver.close_cb = Some(close);
            driver.read_cb = Some(read);
            driver.seek_cb = Some(seek);
            driver.tell_cb = Some(tell);
            driver.user_data = core::ptr::from_ref(shelf).cast_mut().cast();
            lvgl::lv_fs_drv_register(driver);
        }

        Self {
            shelf,
            _one_thread: PhantomData,
        }
    }

    /// Replaces the archive in memory with the one in a file of the controller, for
    /// example `intro.sz.hs`.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read or is not an archive.
    pub fn load(&self, file: &str) -> io::Result<()> {
        // The old archive goes first: both together may not fit the memory.
        self.shelf.archive.take();

        let packed = std::fs::read(format!("{ROOT}/{file}"))?;
        let archive = Archive::parse(unpack(&packed))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not a picture archive"))?;

        log::info!("pictures: {file} holds {} files", archive.len());
        self.shelf.archive.replace(Rc::new(archive));

        Ok(())
    }

    /// The contents of a file of the archive in memory, for example `/intro/desc.bin`.
    #[must_use]
    pub fn file(&self, name: &str) -> Option<Vec<u8>> {
        self.shelf.archive.borrow().file(name).map(<[u8]>::to_vec)
    }
}

/// Opens a file of the archive in memory; LVGL calls this with the path after `S:`.
unsafe extern "C" fn open(
    driver: *mut lvgl::lv_fs_drv_t,
    path: *const c_char,
    _mode: lvgl::lv_fs_mode_t,
) -> *mut c_void {
    // SAFETY: LVGL passes the driver registered in `Pictures::new`, whose user data is the
    // shelf, and a path that ends with a zero byte.
    let (shelf, path) = unsafe { (&*(*driver).user_data.cast::<Shelf>(), CStr::from_ptr(path)) };
    let archive = shelf.archive.borrow().clone();

    match path.to_str() {
        Ok(name) if archive.file(name).is_some() => Box::into_raw(Box::new(Open {
            archive,
            name: name.to_owned(),
            position: 0,
        }))
        .cast(),
        _ => {
            log::warn!("pictures: no file {path:?}");
            core::ptr::null_mut()
        }
    }
}

/// Closes a file; LVGL calls this once for every file it opened.
unsafe extern "C" fn close(
    _driver: *mut lvgl::lv_fs_drv_t,
    file: *mut c_void,
) -> lvgl::lv_fs_res_t {
    // SAFETY: `file` is a box that `open` handed out, and LVGL does not use it again.
    drop(unsafe { Box::from_raw(file.cast::<Open>()) });

    lvgl::lv_fs_res_t_LV_FS_RES_OK
}

/// Reads from a file; LVGL calls this.
unsafe extern "C" fn read(
    _driver: *mut lvgl::lv_fs_drv_t,
    file: *mut c_void,
    buffer: *mut c_void,
    wanted: u32,
    got: *mut u32,
) -> lvgl::lv_fs_res_t {
    // SAFETY: `file` is a box that `open` handed out; `buffer` has room for `wanted`
    // bytes and `got` points to a number, as LVGL promises.
    unsafe {
        let file = &mut *file.cast::<Open>();
        let rest = file.bytes().get(file.position..).unwrap_or_default();
        let count = rest.len().min(wanted as usize);

        core::ptr::copy_nonoverlapping(rest.as_ptr(), buffer.cast::<u8>(), count);
        file.position += count;
        // At most `wanted`, which is a u32.
        *got = u32::try_from(count).unwrap_or(wanted);
    }

    lvgl::lv_fs_res_t_LV_FS_RES_OK
}

/// Moves the place of the next read; LVGL calls this.
unsafe extern "C" fn seek(
    _driver: *mut lvgl::lv_fs_drv_t,
    file: *mut c_void,
    position: u32,
    whence: lvgl::lv_fs_whence_t,
) -> lvgl::lv_fs_res_t {
    // SAFETY: `file` is a box that `open` handed out.
    let file = unsafe { &mut *file.cast::<Open>() };
    let length = file.bytes().len();
    let from = match whence {
        lvgl::lv_fs_whence_t_LV_FS_SEEK_SET => 0,
        lvgl::lv_fs_whence_t_LV_FS_SEEK_CUR => file.position,
        lvgl::lv_fs_whence_t_LV_FS_SEEK_END => length,
        _ => return lvgl::lv_fs_res_t_LV_FS_RES_INV_PARAM,
    };

    file.position = from.saturating_add(position as usize).min(length);

    lvgl::lv_fs_res_t_LV_FS_RES_OK
}

/// Tells the place of the next read; LVGL calls this.
unsafe extern "C" fn tell(
    _driver: *mut lvgl::lv_fs_drv_t,
    file: *mut c_void,
    position: *mut u32,
) -> lvgl::lv_fs_res_t {
    // SAFETY: `file` is a box that `open` handed out; `position` points to a number.
    unsafe {
        let file = &*file.cast::<Open>();
        // An archive is far smaller than 4 GB.
        *position = u32::try_from(file.position).unwrap_or(u32::MAX);
    }

    lvgl::lv_fs_res_t_LV_FS_RES_OK
}
