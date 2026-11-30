//! The build settings of the owner: `butterbot.nova` at the root of the repository, or
//! `butterbot.example.nova` where that says nothing. `build.rs` turns them into constants.

use butterbot_controller::joystick::Travel;

include!(concat!(env!("OUT_DIR"), "/build_settings.rs"));
