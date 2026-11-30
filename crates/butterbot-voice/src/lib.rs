//! Voice commands for the Rust firmware of the `CircuitMess` `ButterBot`.
//!
//! The speech recognizer of the robot works on phonemes. This crate holds what does not
//! need the recognizer itself: the table of commands ([`activations`]) and the matcher that
//! maps an unclear transcript to a command ([`fuzzy`]). Both are ports of the C++ firmware.
//!
//! Ported from the firmware of `CircuitMess` (MIT, Copyright (c) 2026 `CircuitMess` d.o.o.); the
//! notice is in `LICENSE-CircuitMess.md` at the root of the repository.

#![forbid(unsafe_code)]

pub mod activations;
pub mod fuzzy;
pub mod phones;

use fuzzy::{DEFAULT_THRESHOLD, Phrase};

/// The phrases that end listening without a command: "cancel" and "nevermind".
///
/// The C++ firmware registers them ahead of the commands, so they are the first two
/// phrases of the recognizer.
pub const ABORT_PHRASES: [(&str, Phrase<'static>); 2] = [
    (
        "cancel",
        Phrase {
            phonemes: "KaNScL",
            core: Some("KaNScL"),
            threshold: DEFAULT_THRESHOLD,
        },
    ),
    (
        "nevermind",
        Phrase {
            phonemes: "NfVkMiND",
            core: Some("NfVkMiND"),
            threshold: DEFAULT_THRESHOLD,
        },
    ),
];
