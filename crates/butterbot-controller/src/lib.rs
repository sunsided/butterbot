//! What the controller of the `CircuitMess` `ButterBot` does and when.
//!
//! The rules of the controller without its hardware: the firmware runs them on the
//! controller; tests run them on the host. The battery gauge is shared with the robot and
//! lives in `butterbot-behaviour`.
//!
//! Ported from the controller firmware of `CircuitMess` (MIT, Copyright (c) 2026 `CircuitMess`
//! d.o.o.); the notice is in `LICENSE-CircuitMess.md` at the root of the repository.

#![forbid(unsafe_code)]

pub mod actions;
pub mod assets;
pub mod buttons;
pub mod joystick;
pub mod keys;
pub mod lamps;
pub mod link;
pub mod settings;
pub mod stage;
pub mod windows;
