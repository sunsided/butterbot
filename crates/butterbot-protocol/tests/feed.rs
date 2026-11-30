//! The frame of the camera feed, checked against bytes written out by hand from the format
//! of the C++ firmware (`FeedFrame.h`, `Feed::sendFrame`).

use butterbot_protocol::feed::{MAX_FRAME_LEN, OVERHEAD, Stream, frame, unframe};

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

/// A frame around `jpeg`.
fn framed(jpeg: &[u8]) -> Vec<u8> {
    frame(jpeg).expect("the picture is small enough")
}

#[test]
fn a_stream_finds_a_frame_that_arrives_in_pieces() {
    let mut stream = Stream::new();
    let bytes = framed(b"picture");

    for piece in bytes.chunks(5) {
        assert_eq!(stream.next_jpeg(), None);
        stream.push(piece);
    }

    assert_eq!(stream.next_jpeg().as_deref(), Some(&b"picture"[..]));
    assert_eq!(stream.next_jpeg(), None);
}

#[test]
fn a_stream_skips_what_is_no_frame() {
    let mut stream = Stream::new();

    stream.push(b"noise");
    stream.push(&framed(b"one"));
    stream.push(&framed(b"two"));

    assert_eq!(stream.next_jpeg().as_deref(), Some(&b"one"[..]));
    assert_eq!(stream.next_jpeg().as_deref(), Some(&b"two"[..]));
}

#[test]
fn a_stream_drops_a_frame_with_a_wrong_length_or_trailer() {
    let mut wrong_copy = framed(b"one");
    let mut wrong_trailer = framed(b"two");
    let last = wrong_trailer.len() - 1;

    wrong_copy[12] ^= 0xff;
    wrong_trailer[last] ^= 0xff;

    let mut stream = Stream::new();

    stream.push(&wrong_copy);
    stream.push(&wrong_trailer);
    stream.push(&framed(b"three"));

    assert_eq!(stream.next_jpeg().as_deref(), Some(&b"three"[..]));
}

#[test]
fn a_stream_recovers_after_a_frame_that_lost_its_end() {
    let mut stream = Stream::new();
    let cut = framed(&[7; 100]);

    stream.push(&cut[..60]);
    stream.push(&framed(&[9; 200]));
    // The cut frame takes the start of the next one for its end and fails on its trailer;
    // the one after that is found again.
    stream.push(&framed(b"after"));

    assert_eq!(stream.next_jpeg().as_deref(), Some(&b"after"[..]));
}

#[test]
fn a_stream_never_waits_for_a_frame_longer_than_any_the_robot_sends() {
    let mut stream = Stream::new();
    let mut huge = framed(b"x");

    // A length of 16 MB, with a matching copy.
    huge[8..12].copy_from_slice(&[0, 0, 0, 1]);
    huge[12..16].copy_from_slice(&[1, 0, 0, 0]);
    stream.push(&huge);
    stream.push(&framed(b"next"));

    assert_eq!(stream.next_jpeg().as_deref(), Some(&b"next"[..]));
}

#[test]
fn a_stream_keeps_only_so_much_when_nobody_reads() {
    let mut stream = Stream::new();

    for _ in 0..100 {
        stream.push(&[0x18; 4096]);
    }

    stream.push(&framed(b"late"));

    assert_eq!(stream.next_jpeg().as_deref(), Some(&b"late"[..]));
}

#[test]
fn a_stream_survives_the_largest_length_there_is() {
    let mut stream = Stream::new();
    let mut huge = framed(b"x");

    // All bytes alike, so the shuffled copy matches. On the chip, with 32 bits, adding
    // anything to this length wraps.
    huge[8..16].copy_from_slice(&[0xff; 8]);
    stream.push(&huge);
    stream.push(&framed(b"next"));

    assert_eq!(stream.next_jpeg().as_deref(), Some(&b"next"[..]));
}
