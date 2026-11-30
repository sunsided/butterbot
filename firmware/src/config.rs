//! What the owner set for this build of the firmware.
//!
//! The values come from the section `robot` of `butterbot.nova` at the root of the
//! repository, a NOVA file checked against the schema `butterbot.novs` when the firmware
//! is built. Without that file, and for
//! every value it leaves out, the values of `butterbot.example.nova` count.

use butterbot_protocol::BottomSensorMode;

include!(concat!(env!("OUT_DIR"), "/build_settings.rs"));
