//! The camera feed: pictures the robot sends to the controller during remote control.
//!
//! The pictures do not travel over Bluetooth. The robot joins the Wi-Fi network of the
//! controller and sends each picture as a JPEG in a [`frame`] over UDP to [`PORT`]. The
//! controller treats what it receives as one stream of bytes and searches it for frames,
//! so a frame may be split over several datagrams.
//!
//! ```text
//! header (8 bytes) | length (4) | length, bytes shuffled (4) | JPEG | trailer (8)
//! ```

/// UDP port of the controller that takes the feed.
pub const PORT: u16 = 6001;

/// The bytes a frame starts with.
pub const HEADER: [u8; 8] = [0x18, 0x20, 0x55, 0xf2, 0x5a, 0xc0, 0x4d, 0xaa];

/// The bytes a frame ends with.
pub const TRAILER: [u8; 8] = [0x42, 0x2c, 0xd9, 0xe3, 0xff, 0xa0, 0x11, 0x01];

/// Length of a frame without its JPEG, in bytes.
pub const OVERHEAD: usize = HEADER.len() + 2 * LENGTH_LEN + TRAILER.len();

/// Longest frame the robot sends, in bytes, [`OVERHEAD`] included. The C++ firmware drops
/// larger pictures.
pub const MAX_FRAME_LEN: usize = 10 * 1024;

/// Length of the length field, in bytes: a `size_t` of the robot.
const LENGTH_LEN: usize = 4;

/// Where each byte of the length goes in its second, shuffled copy: byte `i` of the length
/// is byte `SHUFFLE[i]` of the copy. The controller checks the two against each other.
const SHUFFLE: [usize; LENGTH_LEN] = [2, 3, 1, 0];

/// The shuffled copy of a length field.
fn shuffled(length: [u8; LENGTH_LEN]) -> [u8; LENGTH_LEN] {
    let mut copy = [0; LENGTH_LEN];

    for (byte, position) in length.into_iter().zip(SHUFFLE) {
        copy[position] = byte;
    }

    copy
}

/// Packs a JPEG into a frame. `None` if the frame would be longer than [`MAX_FRAME_LEN`].
#[must_use]
pub fn frame(jpeg: &[u8]) -> Option<Vec<u8>> {
    let total = OVERHEAD + jpeg.len();

    if total > MAX_FRAME_LEN {
        return None;
    }

    let length = u32::try_from(jpeg.len()).ok()?.to_le_bytes();
    let mut frame = Vec::with_capacity(total);

    frame.extend_from_slice(&HEADER);
    frame.extend_from_slice(&length);
    frame.extend_from_slice(&shuffled(length));
    frame.extend_from_slice(jpeg);
    frame.extend_from_slice(&TRAILER);

    Some(frame)
}

/// Reads the frame at the start of `bytes`, with the checks of the controller: header, both
/// copies of the length, and the trailer where the length says. Returns the JPEG, or `None`
/// if `bytes` does not start with a whole, valid frame.
#[must_use]
pub fn unframe(bytes: &[u8]) -> Option<&[u8]> {
    let rest = bytes.strip_prefix(&HEADER)?;
    let (length, rest) = rest.split_first_chunk::<LENGTH_LEN>()?;
    let (copy, rest) = rest.split_first_chunk::<LENGTH_LEN>()?;

    if shuffled(*length) != *copy {
        return None;
    }

    let length = usize::try_from(u32::from_le_bytes(*length)).ok()?;
    let (jpeg, rest) = rest.split_at_checked(length)?;

    rest.starts_with(&TRAILER).then_some(jpeg)
}

/// The most bytes a [`Stream`] keeps; what does not fit is dropped. Room for three frames,
/// as in the C++ firmware.
const MAX_WAITING: usize = 3 * MAX_FRAME_LEN;

/// The receiving side: takes the datagrams as they arrive and finds the frames in them, as
/// `Feed::findFrame` of the C++ firmware does.
///
/// A datagram can be lost or cut anywhere, so nothing is trusted: bytes before a header
/// are dropped, a length that does not match its copy costs the header, and a frame
/// without its trailer is dropped whole.
#[derive(Debug, Clone, Default)]
pub struct Stream {
    /// What arrived and is not used up yet. Never longer than [`MAX_WAITING`].
    waiting: Vec<u8>,
}

impl Stream {
    /// An empty stream.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes the bytes of a datagram. If they do not fit, everything that waits is dropped
    /// first: the reader is too slow, and the newest picture is the one worth showing.
    pub fn push(&mut self, bytes: &[u8]) {
        if self.waiting.len() + bytes.len() > MAX_WAITING {
            self.waiting.clear();
        }

        let fitting = bytes.len().min(MAX_WAITING);

        self.waiting.extend_from_slice(&bytes[..fitting]);
    }

    /// The JPEG of the next whole frame. `None` if more bytes have to arrive first.
    pub fn next_jpeg(&mut self) -> Option<Vec<u8>> {
        loop {
            let Some(start) = find(&self.waiting, &HEADER) else {
                // The end may be the start of a header that is yet to arrive in full.
                let keep = self.waiting.len().min(HEADER.len() - 1);

                self.waiting.drain(..self.waiting.len() - keep);
                return None;
            };

            self.waiting.drain(..start);

            let lengths = self
                .waiting
                .get(HEADER.len()..HEADER.len() + 2 * LENGTH_LEN)?;
            let (length, copy) = lengths.split_at(LENGTH_LEN);
            let length: [u8; LENGTH_LEN] = length.try_into().ok()?;
            let jpeg_len = u32::from_le_bytes(length) as usize;

            // Not a frame after all: look for the next header behind this one. Compared
            // this way round, a length close to the largest number cannot wrap.
            if shuffled(length) != copy || jpeg_len > MAX_FRAME_LEN - OVERHEAD {
                self.waiting.drain(..HEADER.len());
                continue;
            }

            let total = OVERHEAD + jpeg_len;

            if self.waiting.len() < total {
                return None;
            }

            let jpeg = unframe(&self.waiting[..total]).map(<[u8]>::to_vec);

            self.waiting.drain(..total);

            if jpeg.is_some() {
                return jpeg;
            }
        }
    }
}

/// Where `needle` first starts in `bytes`.
fn find(bytes: &[u8], needle: &[u8]) -> Option<usize> {
    bytes
        .windows(needle.len())
        .position(|window| window == needle)
}
