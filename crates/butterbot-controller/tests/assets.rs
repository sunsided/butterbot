//! The picture archives, after `archive.sh`, `ArchiveCache` and `LVGIF` of the C++ firmware
//! and after the heatshrink format.

use butterbot_controller::assets::{Animation, Archive, unpack};

/// Packs bits, given as text of `0` and `1` with spaces for reading, into bytes.
fn bytes(bits: &str) -> Vec<u8> {
    let bits: Vec<u8> = bits.bytes().filter(|bit| *bit != b' ').collect();

    bits.chunks(8)
        .map(|byte| {
            let text = format!("{:0<8}", std::str::from_utf8(byte).unwrap());
            u8::from_str_radix(&text, 2).unwrap()
        })
        .collect()
}

#[test]
fn literals_and_repeats_are_unpacked() {
    // "a", "b", then four bytes from two bytes back: the copy runs into itself.
    let packed = bytes("1 01100001  1 01100010  0 00000000000001 0000011");

    assert_eq!(unpack(&packed), b"ababab");
}

#[test]
fn a_repeat_from_before_the_start_gives_zeros() {
    // "a", then three bytes from three bytes back: two of them lie before the start.
    let packed = bytes("1 01100001  0 00000000000010 0000010");

    assert_eq!(unpack(&packed), b"a\0\0a");
}

#[test]
fn an_archive_gives_its_files_by_name() {
    let mut archive = vec![2, 0, 0, 0];
    archive.extend(b"/a/0.bin\0\x03\0\0\0/desc.bin\0\x02\0\0\0\0");
    archive.extend(b"abcde");

    let archive = Archive::parse(archive).unwrap();

    assert_eq!(archive.len(), 2);
    assert_eq!(archive.file("/a/0.bin"), Some(&b"abc"[..]));
    assert_eq!(archive.file("/desc.bin"), Some(&b"de"[..]));
    assert_eq!(archive.file("/b.bin"), None);
}

#[test]
fn a_cut_off_archive_is_refused() {
    let mut archive = vec![1, 0, 0, 0];
    archive.extend(b"/a.bin\0\x03\0\0\0\0ab");

    assert!(Archive::parse(archive).is_none());
    assert!(Archive::parse(vec![1, 0, 0]).is_none());
}

#[test]
fn a_description_gives_size_and_times() {
    // 128 by 96 pixels, two pictures of 50 and 2560 ms.
    let description = [0, 128, 0, 96, 0, 0, 0, 2, 0, 5, 1, 0];

    assert_eq!(
        Animation::parse(&description),
        Some(Animation {
            width: 128,
            height: 96,
            durations_ms: vec![50, 2_560],
        })
    );
    assert_eq!(Animation::parse(&description[..11]), None);
    assert_eq!(Animation::parse(&[0, 1, 0, 1, 0, 0, 0, 0]), None);
}
