//! The camera feed: sends the pictures of the camera to the controller over Wi-Fi.
//!
//! A thread of its own takes a picture, compresses it and sends it, again and again. The
//! work stays off the thread that drives the motors: taking a picture can block for seconds
//! when the sensor stalls. The frame format is in [`butterbot_protocol::feed`].

use crate::camera::Camera;
use crate::diagnostics::unused_stack;
use crate::station::CONTROLLER_ADDRESS;
use butterbot_protocol::feed::{PORT, frame};
use std::io;
use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Quality of the JPEG compression, of 100, as in the C++ firmware.
const JPEG_QUALITY: u8 = 15;

/// Most bytes in one datagram, as in the C++ firmware: the segment size of its network
/// stack.
const MAX_DATAGRAM: usize = 1440;

/// Stack of the feed thread in bytes. The JPEG encoder needs about 3 KB of it.
const STACK_SIZE: usize = 8 * 1024;

/// Pause after a picture that could not be taken or sent, so that a lasting fault does not
/// keep a processor busy.
const PAUSE_AFTER_FAILURE: Duration = Duration::from_millis(100);

/// Time between two reports of the feed in the log.
const REPORT_EVERY: Duration = Duration::from_secs(5);

/// The camera, shared between the feed and whoever else takes pictures.
pub type SharedCamera = Arc<Mutex<Camera>>;

/// A running feed. Dropping it stops the feed and waits for its thread.
pub struct Feed {
    /// Tells the thread to stop.
    stop: Arc<AtomicBool>,
    /// The thread; `None` once it is joined.
    thread: Option<JoinHandle<()>>,
}

impl Feed {
    /// Starts sending pictures to the controller. The robot has to be in the Wi-Fi network
    /// of the controller already.
    ///
    /// # Errors
    ///
    /// Fails if the socket or the thread cannot be created.
    pub fn start(camera: SharedCamera) -> io::Result<Self> {
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        socket.connect((CONTROLLER_ADDRESS, PORT))?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_for_thread = Arc::clone(&stop);

        let thread = thread::Builder::new()
            .name("feed".into())
            .stack_size(STACK_SIZE)
            .spawn(move || run(&camera, &socket, &stop_for_thread))?;

        Ok(Self {
            stop,
            thread: Some(thread),
        })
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

/// What the feed did since its last report in the log.
#[derive(Default)]
struct Tally {
    /// Pictures sent.
    sent: u32,
    /// Pictures the camera did not deliver or the encoder could not compress.
    no_picture: u32,
    /// Pictures too large for a frame.
    too_large: u32,
    /// Pictures the network did not take.
    not_sent: u32,
}

/// The loop of the feed thread: sends pictures until `stop` is set.
fn run(camera: &Mutex<Camera>, socket: &UdpSocket, stop: &AtomicBool) {
    let mut tally = Tally::default();
    let mut reported = Instant::now();

    while !stop.load(Ordering::Relaxed) {
        if !send_picture(camera, socket, &mut tally) {
            thread::sleep(PAUSE_AFTER_FAILURE);
        }

        if reported.elapsed() >= REPORT_EVERY {
            log::info!(
                "feed: {} pictures sent, {} not taken, {} too large, {} not sent; {} bytes of stack unused",
                tally.sent,
                tally.no_picture,
                tally.too_large,
                tally.not_sent,
                unused_stack()
            );

            tally = Tally::default();
            reported = Instant::now();
        }
    }
}

/// Takes one picture and sends it. Returns whether that worked, and counts the outcome.
fn send_picture(camera: &Mutex<Camera>, socket: &UdpSocket, tally: &mut Tally) -> bool {
    let jpeg = {
        // A panic of another user leaves the camera itself usable.
        let mut camera = camera.lock().unwrap_or_else(PoisonError::into_inner);

        camera
            .capture()
            .and_then(|mut picture| picture.to_jpeg(JPEG_QUALITY))
    };

    let Some(jpeg) = jpeg else {
        tally.no_picture += 1;
        return false;
    };

    let Some(frame) = frame(&jpeg) else {
        tally.too_large += 1;
        return false;
    };

    // The controller reads the datagrams as one stream, so a frame may be cut anywhere. A
    // frame that is sent in part only costs the controller that one picture.
    let sent = frame
        .chunks(MAX_DATAGRAM)
        .all(|datagram| socket.send(datagram).is_ok());

    if sent {
        tally.sent += 1;
    } else {
        tally.not_sent += 1;
    }

    sent
}
