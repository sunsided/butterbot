//! Checks the cutting of lines and fields against the C++ firmware.
//!
//! `fixtures/frames.tsv` and `fixtures/fields.tsv` hold what the C++ code makes of made-up
//! inputs; `fixtures/reference.cpp` produces both.

use butterbot_phone::{frame_end, split_fields};

/// Inputs and the offset after their first line.
const FRAMES: &str = include_str!("fixtures/frames.tsv");

/// Inputs and their fields.
const FIELDS: &str = include_str!("fixtures/fields.tsv");

/// Reads bytes written as hex digits.
fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

#[test]
fn lines_end_where_the_cpp_firmware_ends_them() {
    for case in FRAMES.lines() {
        let (input, expected) = case.split_once('\t').unwrap();
        let expected = (expected != "-").then(|| expected.parse::<usize>().unwrap());

        assert_eq!(frame_end(&unhex(input)), expected, "input {input}");
    }
}

#[test]
fn lines_split_into_the_fields_of_the_cpp_firmware() {
    for case in FIELDS.lines() {
        let (input, expected) = case.split_once('\t').unwrap();
        let expected: Vec<Vec<u8>> = match expected {
            "." => Vec::new(),
            fields => fields.split(',').map(unhex).collect(),
        };

        assert_eq!(split_fields(&unhex(input)), expected, "input {input}");
    }
}
