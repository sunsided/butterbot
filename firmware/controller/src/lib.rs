//! The hardware of the controller of the `CircuitMess` `ButterBot`, as the binaries of this
//! crate use it. The rules behind it are in the crate `butterbot-controller`.
//!
//! Ported from the controller firmware of `CircuitMess` (MIT, Copyright (c) 2026 `CircuitMess`
//! d.o.o.); the notice is in `LICENSE-CircuitMess.md` at the root of the repository.

pub mod actions;
pub mod battery;
pub mod board;
pub mod config;
pub mod display;
pub mod feed;
pub mod home;
pub mod lights;
pub mod link;
pub mod movie;
pub mod network;
pub mod pictures;
pub mod power;
pub mod remote;
pub mod screen;
pub mod settings;
pub mod store;
pub mod top_bar;
pub mod ui;
