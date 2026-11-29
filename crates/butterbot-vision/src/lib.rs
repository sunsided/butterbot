//! What the `CircuitMess` `ButterBot` makes of its camera pictures.
//!
//! The models that find faces and objects run on the robot only. This crate holds what the
//! firmware does around them, so that it can be tested on the host.
//!
//! Ported from the firmware of `CircuitMess` (MIT, Copyright (c) 2026 `CircuitMess` d.o.o.); the
//! notice is in `LICENSE-CircuitMess.md` at the root of the repository.

#![forbid(unsafe_code)]

pub mod face;
pub mod object;
