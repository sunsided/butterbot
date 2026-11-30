//! What the `CircuitMess` `ButterBot` does and when.
//!
//! The rules behind the routines of the robot, without the hardware: they take the time and
//! what happened, and say what the robot does next. The firmware runs them on the robot;
//! tests run them on the host.
//!
//! Ported from the firmware of `CircuitMess` (MIT, Copyright (c) 2026 `CircuitMess` d.o.o.); the
//! notice is in `LICENSE-CircuitMess.md` at the root of the repository.

#![forbid(unsafe_code)]

pub mod alarm;
pub mod battery;
pub mod button;
pub mod climate;
pub mod clock;
pub mod dance;
pub mod dice;
pub mod drive;
pub mod gas;
pub mod idle;
pub mod infrared;
pub mod light;
pub mod lights;
pub mod listen;
pub mod module;
pub mod motion;
pub mod poke;
pub mod seek;
pub mod settings;
