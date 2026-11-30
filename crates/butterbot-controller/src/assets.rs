//! The pictures of the user interface as the controller stores them: archives of files,
//! packed with heatshrink, as `archive.sh`, `CompressedFile`, `ArchiveCache` and `LVGIF`
//! of the C++ firmware write and read them.
//!
//! An archive starts with the number of files as 32 bits, lowest byte first. Then comes,
//! for every file, its name with a zero byte at the end and its length as 32 bits. One
//! zero byte ends this list; the contents of the files follow in the same order.

use std::collections::HashMap;
use std::ops::Range;

/// Bits of a distance in a packed archive; `heatshrink -w 14`.
const WINDOW_BITS: u32 = 14;

/// Bits of a length in a packed archive; `heatshrink -l 7`.
const LENGTH_BITS: u32 = 7;

/// Longest name of a file in an archive, as in the C++ firmware.
const MAX_NAME_LEN: usize = 32;

/// Reads a packed archive bit by bit, highest bit of a byte first.
struct Bits<'a> {
    /// The bytes not yet begun.
    rest: &'a [u8],
    /// The bits of the byte in work, the next one on top.
    current: u8,
    /// How many bits of `current` are left.
    left: u32,
}

impl Bits<'_> {
    /// The next `count` bits as a number; `None` at the end of the archive.
    fn take(&mut self, count: u32) -> Option<usize> {
        let mut number = 0;

        for _ in 0..count {
            if self.left == 0 {
                (self.current, self.rest) = self.rest.split_first().map(|(&b, rest)| (b, rest))?;
                self.left = 8;
            }

            number = number << 1 | usize::from(self.current >> 7);
            self.current <<= 1;
            self.left -= 1;
        }

        Some(number)
    }
}

/// Unpacks what heatshrink packed with a window of 14 and a lookahead of 7 bits.
///
/// A repeat may reach back before the start of the output; heatshrink reads zeros there,
/// and its packer makes use of that.
#[must_use]
pub fn unpack(packed: &[u8]) -> Vec<u8> {
    let mut bits = Bits {
        rest: packed,
        current: 0,
        left: 0,
    };
    let mut plain = Vec::with_capacity(packed.len() * 2);

    // The bits left over in the last byte do not make a whole step, so the loop ends there.
    while let Some(literal) = bits.take(1) {
        if literal == 1 {
            let Some(byte) = bits.take(8) else { break };
            #[expect(clippy::cast_possible_truncation, reason = "eight bits were taken")]
            plain.push(byte as u8);
            continue;
        }

        let (Some(back), Some(length)) = (bits.take(WINDOW_BITS), bits.take(LENGTH_BITS)) else {
            break;
        };
        let distance = back + 1;

        // Byte by byte: the copy may run into what it writes.
        for _ in 0..=length {
            let byte = plain.len().checked_sub(distance).map_or(0, |at| plain[at]);
            plain.push(byte);
        }
    }

    plain
}

/// The files of one archive, held in memory.
#[derive(Debug, Clone, Default)]
pub struct Archive {
    /// The whole unpacked archive.
    bytes: Vec<u8>,
    /// Where the contents of each file are in `bytes`, by name. Names start with a slash.
    files: HashMap<String, Range<usize>>,
}

impl Archive {
    /// Reads an unpacked archive. `None` if it is cut off or a name is too long.
    #[must_use]
    pub fn parse(bytes: Vec<u8>) -> Option<Self> {
        let number = |at: usize| -> Option<usize> {
            let bytes = bytes.get(at..)?.first_chunk()?;
            usize::try_from(u32::from_le_bytes(*bytes)).ok()
        };
        let count = number(0)?;
        let mut at = 4;
        let mut lengths = Vec::new();

        for _ in 0..count {
            let name_len = bytes.get(at..)?.iter().position(|&byte| byte == 0)?;
            let name = std::str::from_utf8(&bytes[at..at + name_len]).ok()?;

            if name_len > MAX_NAME_LEN {
                return None;
            }

            lengths.push((name.to_owned(), number(at + name_len + 1)?));
            at += name_len + 5;
        }

        // The zero byte that ends the list.
        at += 1;

        let mut files = HashMap::with_capacity(lengths.len());

        for (name, length) in lengths {
            let end = at.checked_add(length).filter(|&end| end <= bytes.len())?;
            files.insert(name, at..end);
            at = end;
        }

        Some(Self { bytes, files })
    }

    /// The contents of a file, e.g. of `/intro/0.bin`.
    #[must_use]
    pub fn file(&self, name: &str) -> Option<&[u8]> {
        self.files.get(name).map(|range| &self.bytes[range.clone()])
    }

    /// The number of files.
    #[must_use]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Whether the archive holds no file.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

/// A moving picture: its pictures are the files `0.bin`, `1.bin` and so on of a folder,
/// and this is what the file `desc.bin` next to them says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Animation {
    /// Width of the pictures in pixels.
    pub width: u16,
    /// Height of the pictures in pixels.
    pub height: u16,
    /// How long each picture is shown, in ms. Never empty.
    pub durations_ms: Vec<u32>,
}

impl Animation {
    /// Reads a `desc.bin`: width, height and the number of pictures, then for every picture
    /// its time in hundredths of a second; all numbers highest byte first. `None` if the
    /// file is cut off or names no picture.
    #[must_use]
    pub fn parse(description: &[u8]) -> Option<Self> {
        let (header, times) = description.split_first_chunk::<8>()?;
        let count = usize::try_from(u32::from_be_bytes(header[4..].try_into().ok()?)).ok()?;
        let times = times.get(..count.checked_mul(2)?)?;

        (count > 0).then(|| Self {
            width: u16::from_be_bytes([header[0], header[1]]),
            height: u16::from_be_bytes([header[2], header[3]]),
            durations_ms: times
                .chunks_exact(2)
                .map(|time| u32::from(u16::from_be_bytes([time[0], time[1]])) * 10)
                .collect(),
        })
    }
}
