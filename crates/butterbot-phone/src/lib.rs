//! Line protocol between the `CircuitMess` `ButterBot` and its Android app.
//!
//! The app and the robot exchange lines of text over a Bluetooth serial service. A line is
//! a command and its parameters, separated by `;` and ended by a line feed:
//!
//! ```text
//! notifAdd;7;5:Hello;11:line1
//! line2;3:app;;1;2:OK;4:Nope
//! ```
//!
//! A parameter may be written as `<length>:<bytes>`; then it may contain `;` and line feeds.
//!
//! - [`Framer`] cuts the received bytes into lines.
//! - [`Message`] is what the app tells the robot, [`Request`] what the robot tells the app.
//! - [`Phone`] keeps what the app told: notifications and what plays.
//! - [`reading`] turns that into what the robot says.
//!
//! Ported from the firmware of `CircuitMess` (MIT, Copyright (c) 2026 `CircuitMess` d.o.o.); the
//! notice is in `LICENSE-CircuitMess.md` at the root of the repository.

#![forbid(unsafe_code)]

mod frame;
mod message;
mod phone;
pub mod reading;

pub use frame::{Framer, frame_end, split_fields};
pub use message::{Category, MediaInfo, MediaState, Message, Notification, Request};
pub use phone::{Effect, MAX_NOTIFICATIONS, Phone};

/// Version of the protocol this crate speaks. The app has to name the same one.
pub const PROTOCOL_VERSION: &str = "1";

/// Version the C++ firmware reports to the app.
pub const FIRMWARE_VERSION: &str = "v2.1";
