//! Cutting received bytes into lines, and lines into fields.

/// Separates the fields of a line.
const SEPARATOR: u8 = b';';

/// Ends a line.
const LINE_END: u8 = b'\n';

/// Reads the decimal number at the start of `bytes`, if a `:` follows it: the length of a
/// field written as `<length>:<bytes>`. Returns the length and where the bytes start.
///
/// A number too large to count wraps around, as in the C++ firmware; such a line cannot
/// arrive whole anyway.
fn length_prefix(bytes: &[u8]) -> Option<(usize, usize)> {
    let digits = bytes
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();

    if digits == 0 || bytes.get(digits) != Some(&b':') {
        return None;
    }

    let length = bytes[..digits].iter().fold(0_usize, |value, digit| {
        value
            .wrapping_mul(10)
            .wrapping_add(usize::from(digit - b'0'))
    });

    Some((length, digits + 1))
}

/// Where the first line in `buffer` ends: the offset after its line feed. `None` while the
/// line is incomplete.
///
/// A line feed inside a field with a length prefix does not end the line.
#[must_use]
pub fn frame_end(buffer: &[u8]) -> Option<usize> {
    let mut at = 0;

    loop {
        let rest = &buffer[at..];

        if let Some((length, start)) = length_prefix(rest) {
            if rest.len() - start < length {
                return None;
            }

            at += start + length;
        } else {
            at += rest
                .iter()
                .position(|&byte| byte == SEPARATOR || byte == LINE_END)?;
        }

        match buffer.get(at)? {
            &LINE_END => return Some(at + 1),
            // After a field with a length prefix anything may follow; the C++ firmware
            // takes it for the separator.
            _ => at += 1,
        }
    }
}

/// The fields of a line. A length prefix is removed from its field.
#[must_use]
pub fn split_fields(line: &[u8]) -> Vec<&[u8]> {
    let mut fields = Vec::new();
    let mut at = 0;

    while at < line.len() {
        let rest = &line[at..];

        let taken = if let Some((length, start)) = length_prefix(rest) {
            let end = start.saturating_add(length).min(rest.len());
            fields.push(&rest[start..end]);
            end
        } else {
            let end = rest
                .iter()
                .position(|&byte| byte == SEPARATOR)
                .unwrap_or(rest.len());
            fields.push(&rest[..end]);
            end
        };

        at += taken;

        if line.get(at) == Some(&SEPARATOR) {
            at += 1;
        }
    }

    if line.last() == Some(&SEPARATOR) {
        fields.push(&[]);
    }

    fields
}

/// Collects received bytes and hands out the complete lines.
#[derive(Debug, Default)]
pub struct Framer {
    /// Bytes that do not make a complete line yet.
    buffer: Vec<u8>,
}

impl Framer {
    /// A framer without bytes.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds received bytes.
    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// Takes the next complete line, without the white space around it. `None` when no
    /// complete line is left.
    pub fn next_line(&mut self) -> Option<Vec<u8>> {
        let end = frame_end(&self.buffer)?;
        let line = self.buffer.drain(..end).collect::<Vec<u8>>();

        Some(trim(&line).to_vec())
    }

    /// Drops the bytes of an unfinished line, for when the app disconnects.
    pub fn clear(&mut self) {
        self.buffer.clear();
    }
}

/// Whether the C library of the robot counts a byte as white space.
fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t'..=b'\r')
}

/// A line without the white space at its ends.
fn trim(line: &[u8]) -> &[u8] {
    let start = line
        .iter()
        .position(|&byte| !is_space(byte))
        .unwrap_or(line.len());
    let end = line
        .iter()
        .rposition(|&byte| !is_space(byte))
        .map_or(start, |last| last + 1);

    &line[start..end]
}
