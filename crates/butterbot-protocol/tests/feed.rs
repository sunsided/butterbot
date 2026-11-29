//! The frame of the camera feed, checked against bytes written out by hand from the format
//! of the C++ firmware (`FeedFrame.h`, `Feed::sendFrame`).

use butterbot_protocol::feed::{MAX_FRAME_LEN, OVERHEAD, frame, unframe};

/// A frame with a three-byte picture. The length 3 is `03 00 00 00`; the C++ firmware stores
/// byte `i` of it at position `{2, 3, 1, 0}[i]` of the copy, which gives `00 00 03 00`.
const SMALL: [u8; 27] = [
    0x18, 0x20, 0x55, 0xf2, 0x5a, 0xc0, 0x4d, 0xaa, // header
    0x03, 0x00, 0x00, 0x00, // length
    0x00, 0x00, 0x03, 0x00, // length, shuffled
    0xff, 0xd8, 0xd9, // picture
    0x42, 0x2c, 0xd9, 0xe3, 0xff, 0xa0, 0x11, 0x01, // trailer
];

#[test]
fn frame_matches_the_layout_of_the_original() {
    assert_eq!(frame(&[0xff, 0xd8, 0xd9]).unwrap(), SMALL);
    assert_eq!(unframe(&SMALL), Some(&[0xff, 0xd8, 0xd9][..]));
}

#[test]
fn every_byte_of_the_length_lands_where_the_original_puts_it() {
    // 0x0403_0201 does not fit a frame, so build the two fields from a legal length whose
    // two used bytes differ: 0x0201 = 513.
    let framed = frame(&vec![0; 0x0201]).unwrap();

    assert_eq!(framed[8..12], [0x01, 0x02, 0x00, 0x00]);
    assert_eq!(framed[12..16], [0x00, 0x00, 0x01, 0x02]);
}

#[test]
fn pictures_over_the_limit_are_dropped() {
    assert!(frame(&vec![0; MAX_FRAME_LEN - OVERHEAD]).is_some());
    assert!(frame(&vec![0; MAX_FRAME_LEN - OVERHEAD + 1]).is_none());
}

#[test]
fn damaged_frames_are_refused() {
    for position in 0..SMALL.len() {
        // A changed picture byte is not detectable: the format has no checksum over it.
        if (16..19).contains(&position) {
            continue;
        }

        let mut damaged = SMALL;
        damaged[position] ^= 0x10;

        assert_eq!(unframe(&damaged), None, "byte {position}");
    }

    assert_eq!(unframe(&SMALL[..SMALL.len() - 1]), None);
}
