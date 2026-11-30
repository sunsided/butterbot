//! The camera feed: receives the pictures the robot sends over Wi-Fi during remote
//! control and decodes them. `Feed` and `UDPListener` of the C++ firmware.
//!
//! A thread of its own waits for datagrams, finds the frames in them and decodes each
//! JPEG; the thread of LVGL only fetches the newest picture. The frame format is in
//! [`butterbot_protocol::feed`].

use crate::network::ADDRESS;
use butterbot_protocol::feed::{PORT, Stream};
use esp_idf_svc::sys::{self, jpeg};
use std::io;
use std::net::UdpSocket;
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Width and height of a picture, in pixels.
pub const SIDE: u32 = 128;

/// Length of a decoded picture, in bytes: 16 bits a pixel.
pub const PICTURE_LEN: usize = (SIDE * SIDE * 2) as usize;

/// The decoder wants its output at an address that is a multiple of this.
const ALIGNMENT: usize = 16;

/// Stack of the thread, in bytes. The C++ firmware gives its two threads 4096 each.
const STACK_SIZE: usize = 8 * 1024;

/// How long the thread waits for a datagram before it looks whether it has to stop.
const WAIT: Duration = Duration::from_millis(100);

/// The newest picture, shared between the thread of the feed and the one of LVGL.
#[derive(Default)]
struct Newest {
    /// The picture: [`PICTURE_LEN`] bytes once the first one arrived, empty before.
    pixels: Vec<u8>,
    /// Whether nobody fetched the picture yet.
    fresh: bool,
}

/// The running feed. It stops, and frees its socket, when this is dropped.
pub struct Feed {
    /// Tells the thread to stop.
    stop: Arc<AtomicBool>,
    /// The newest picture.
    newest: Arc<Mutex<Newest>>,
    /// The thread; `None` only while dropping.
    thread: Option<JoinHandle<()>>,
}

impl Feed {
    /// Starts to listen for pictures.
    ///
    /// # Errors
    ///
    /// Fails if the socket cannot be opened or the thread cannot start. There is only one
    /// socket for this, so a second feed at the same time fails.
    pub fn start() -> io::Result<Self> {
        let socket = UdpSocket::bind((ADDRESS, PORT))?;

        socket.set_read_timeout(Some(WAIT))?;

        let stop = Arc::new(AtomicBool::new(false));
        let newest = Arc::new(Mutex::new(Newest::default()));
        let (stop_there, newest_there) = (Arc::clone(&stop), Arc::clone(&newest));
        let thread = thread::Builder::new()
            .name("feed".into())
            .stack_size(STACK_SIZE)
            .spawn(move || run(&socket, &stop_there, &newest_there))?;

        Ok(Self {
            stop,
            newest,
            thread: Some(thread),
        })
    }

    /// Copies the newest picture into `pixels` if there is one that was not fetched yet.
    /// Returns whether it did. `pixels` has to be [`PICTURE_LEN`] long.
    pub fn fetch(&self, pixels: &mut [u8]) -> bool {
        // A panic of the thread leaves the last whole picture usable.
        let mut newest = self.newest.lock().unwrap_or_else(PoisonError::into_inner);

        if !newest.fresh || newest.pixels.len() != pixels.len() {
            return false;
        }

        pixels.copy_from_slice(&newest.pixels);
        newest.fresh = false;

        true
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);

        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            log::error!("the feed thread panicked");
        }
    }
}

/// The JPEG decoder with the memory it writes a picture to.
struct Decoder {
    /// The decoder of ESP-IDF.
    handle: jpeg::jpeg_dec_handle_t,
    /// [`PICTURE_LEN`] bytes at a multiple of [`ALIGNMENT`], in external RAM.
    output: NonNull<u8>,
}

impl Decoder {
    /// Opens a decoder for pictures of 16 bits a pixel, low byte first. `None` if there
    /// is no memory for it.
    fn open() -> Option<Self> {
        let mut config = jpeg::jpeg_dec_config_t {
            output_type: jpeg::jpeg_pixel_format_t_JPEG_PIXEL_FORMAT_RGB565_LE,
            ..Default::default()
        };
        let mut handle = ptr::null_mut();

        // SAFETY: both pointers are to living values of the types the decoder expects.
        let opened = unsafe { jpeg::jpeg_dec_open(&raw mut config, &raw mut handle) };

        if opened != jpeg::jpeg_error_t_JPEG_ERR_OK {
            return None;
        }

        // SAFETY: a plain allocation; the result is checked.
        let output =
            unsafe { sys::heap_caps_aligned_alloc(ALIGNMENT, PICTURE_LEN, sys::MALLOC_CAP_SPIRAM) };
        let Some(output) = NonNull::new(output.cast()) else {
            // SAFETY: the handle was opened above and is not used again.
            unsafe { jpeg::jpeg_dec_close(handle) };
            return None;
        };

        Some(Self { handle, output })
    }

    /// Decodes a JPEG. `None` unless it is a picture of [`SIDE`] by [`SIDE`] pixels.
    fn decode(&mut self, jpeg: &[u8]) -> Option<&[u8]> {
        let mut io = jpeg::jpeg_dec_io_t {
            // The decoder only reads its input.
            inbuf: jpeg.as_ptr().cast_mut(),
            inbuf_len: i32::try_from(jpeg.len()).ok()?,
            outbuf: self.output.as_ptr(),
            ..Default::default()
        };
        let mut header = jpeg::jpeg_dec_header_info_t::default();

        // SAFETY: the handle is open, and input and header live through the call.
        let parsed =
            unsafe { jpeg::jpeg_dec_parse_header(self.handle, &raw mut io, &raw mut header) };

        // The size is checked before a pixel is written: the output has room for exactly
        // one picture of this size.
        if parsed != jpeg::jpeg_error_t_JPEG_ERR_OK
            || u32::from(header.width) != SIDE
            || u32::from(header.height) != SIDE
        {
            return None;
        }

        // SAFETY: as above; the output has room for the picture whose size was checked.
        let decoded = unsafe { jpeg::jpeg_dec_process(self.handle, &raw mut io) };

        if decoded != jpeg::jpeg_error_t_JPEG_ERR_OK {
            return None;
        }

        // SAFETY: the output is PICTURE_LEN bytes long, written by the decoder, and not
        // changed while the slice lives: that needs `&mut self`.
        Some(unsafe { std::slice::from_raw_parts(self.output.as_ptr(), PICTURE_LEN) })
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: both were made in `open` and are not used after this.
        unsafe {
            jpeg::jpeg_dec_close(self.handle);
            sys::heap_caps_free(self.output.as_ptr().cast());
        }
    }
}

/// Receives, finds frames and decodes until told to stop.
fn run(socket: &UdpSocket, stop: &AtomicBool, newest: &Mutex<Newest>) {
    let Some(mut decoder) = Decoder::open() else {
        log::error!("feed: no JPEG decoder");
        return;
    };
    let mut stream = Stream::new();
    // Not on the small stack of this thread. The robot sends less in a datagram.
    let mut datagram = vec![0; 4096];
    let (mut shown, mut dropped) = (0_u32, 0_u32);

    while !stop.load(Ordering::Relaxed) {
        // A timeout, or an error that the next call may not have.
        let Ok(length) = socket.recv(&mut datagram) else {
            continue;
        };

        stream.push(&datagram[..length]);

        while let Some(jpeg) = stream.next_jpeg() {
            let Some(pixels) = decoder.decode(&jpeg) else {
                dropped += 1;
                continue;
            };
            let mut newest = newest.lock().unwrap_or_else(PoisonError::into_inner);

            newest.pixels.clear();
            newest.pixels.extend_from_slice(pixels);
            newest.fresh = true;
            shown += 1;
        }
    }

    // SAFETY: a null handle asks about the calling task, which exists.
    let unused = unsafe { sys::uxTaskGetStackHighWaterMark(ptr::null_mut()) };

    log::info!("feed: {shown} pictures decoded, {dropped} dropped; {unused} bytes of stack unused");
}
