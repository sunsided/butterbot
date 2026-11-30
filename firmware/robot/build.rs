//! Passes the ESP-IDF build settings of `esp-idf-sys` on to this crate, and turns the
//! build settings of the owner into constants.

use serde::Deserialize;
use std::error::Error;
use std::path::Path;
use std::{env, fs};

/// Symbols of the C++ standard library that the face libraries of Espressif need: parts of
/// its hash maps.
///
/// In the link line the standard library comes before those libraries, so the linker has
/// passed it when the need shows up. Asking for the symbols up front makes it take them on
/// the first pass.
const CXX_SYMBOLS: [&str; 2] = [
    "_ZSt11_Hash_bytesPKvjj",
    "_ZNKSt8__detail20_Prime_rehash_policy14_M_need_rehashEjjj",
];

/// The schema of the build settings.
const SCHEMA: &str = "../../butterbot.novs";

/// The build settings of the owner; the file may be missing.
const SETTINGS: &str = "../../butterbot.nova";

/// The build settings that count where the owner set nothing.
const DEFAULTS: &str = "../../butterbot.example.nova";

/// How the sensor under the robot is used, as the schema names it.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum BottomSensor {
    /// The sensor is ignored.
    Off,
    /// The sensor is ignored while the robot drives.
    Reduced,
    /// The sensor stops the robot at an edge.
    On,
}

/// The build settings of all devices, as the schema describes them.
#[derive(Default, Deserialize)]
struct Build {
    /// The settings of the robot.
    #[serde(default)]
    robot: Robot,
}

/// The build settings of the robot.
#[derive(Default, Deserialize)]
struct Robot {
    /// Loudness of the speaker, 0 to 1.
    gain: Option<f32>,
    /// Highest motor speed, in percent of full speed.
    speed_limit: Option<i8>,
    /// How the sensor under the robot is used at every start; `None` leaves that to
    /// what the controller stored.
    bottom_sensor: Option<BottomSensor>,
}

fn main() -> Result<(), Box<dyn Error>> {
    embuild::espidf::sysenv::output();

    for symbol in CXX_SYMBOLS {
        println!("cargo:rustc-link-arg=-Wl,-u,{symbol}");
    }

    for file in [SCHEMA, SETTINGS, DEFAULTS] {
        println!("cargo:rerun-if-changed={file}");
    }

    let schema = novafile::schema::parse_schema(&fs::read_to_string(SCHEMA)?)
        .map_err(|error| format!("{SCHEMA}: {error}"))?;
    let read = |file: &str| -> Result<Robot, Box<dyn Error>> {
        let text = fs::read_to_string(file)?;
        let build: Build = novafile::serde::from_str_with_schema(&text, &schema)
            .map_err(|error| format!("{file}: {error}"))?;

        Ok(build.robot)
    };

    let defaults = read(DEFAULTS)?;
    let owner = if Path::new(SETTINGS).exists() {
        read(SETTINGS)?
    } else {
        Robot::default()
    };

    let gain = owner
        .gain
        .or(defaults.gain)
        .ok_or("no gain in the defaults")?;
    let speed_limit = owner
        .speed_limit
        .or(defaults.speed_limit)
        .ok_or("no speed limit in the defaults")?;
    let bottom_sensor = match owner.bottom_sensor.or(defaults.bottom_sensor) {
        None => "None",
        Some(BottomSensor::Off) => "Some(BottomSensorMode::Off)",
        Some(BottomSensor::Reduced) => "Some(BottomSensorMode::Reduced)",
        Some(BottomSensor::On) => "Some(BottomSensorMode::On)",
    };

    let constants = format!(
        "/// Loudness of the speaker, from silent (0) to full (1).\n\
         pub const GAIN: f32 = {gain:?};\n\n\
         /// Highest motor speed, in percent of full speed, for remote control and for\n\
         /// driving on its own.\n\
         pub const SPEED_LIMIT: i8 = {speed_limit};\n\n\
         /// How the sensor under the robot is used, set at every start in place of what\n\
         /// the controller stored. `None` lets the stored setting count.\n\
         pub const BOTTOM_SENSOR: Option<BottomSensorMode> = {bottom_sensor};\n"
    );

    fs::write(
        Path::new(&env::var("OUT_DIR")?).join("build_settings.rs"),
        constants,
    )?;

    Ok(())
}
