//! Passes the ESP-IDF build settings of `esp-idf-sys` on to this crate, and turns the
//! build settings of the owner into constants.

use serde::Deserialize;
use std::error::Error;
use std::path::Path;
use std::{env, fs};

/// The schema of the build settings.
const SCHEMA: &str = "../../butterbot.novs";

/// The build settings of the owner; the file may be missing.
const SETTINGS: &str = "../../butterbot.nova";

/// The build settings that count where the owner set nothing.
const DEFAULTS: &str = "../../butterbot.example.nova";

/// The build settings of all devices, as the schema describes them.
#[derive(Default, Deserialize)]
struct Build {
    /// The settings of the controller.
    #[serde(default)]
    controller: Controller,
}

/// The build settings of the controller.
#[derive(Default, Deserialize)]
struct Controller {
    /// The readings between which the joystick moves.
    #[serde(default)]
    joystick: Joystick,
}

/// The readings between which the joystick moves.
#[derive(Default, Deserialize)]
struct Joystick {
    /// Left to right.
    horizontal: Option<Travel>,
    /// Backward to forward.
    vertical: Option<Travel>,
}

/// The readings of one axis, lowest first.
#[derive(Clone, Copy, Deserialize)]
struct Travel {
    /// The reading at one end.
    low: u16,
    /// The reading at rest.
    rest: u16,
    /// The reading at the other end.
    high: u16,
}

impl Travel {
    /// The travel as Rust source. Fails if the readings are not in order.
    fn source(self, axis: &str) -> Result<String, String> {
        let Self { low, rest, high } = self;

        if low < rest && rest < high {
            Ok(format!(
                "Travel {{ low: {low}, rest: {rest}, high: {high} }}"
            ))
        } else {
            Err(format!(
                "joystick {axis}: low {low}, rest {rest}, high {high} are not in this order"
            ))
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    embuild::espidf::sysenv::output();

    for file in [SCHEMA, SETTINGS, DEFAULTS] {
        println!("cargo:rerun-if-changed={file}");
    }

    let schema = novafile::schema::parse_schema(&fs::read_to_string(SCHEMA)?)
        .map_err(|error| format!("{SCHEMA}: {error}"))?;
    let read = |file: &str| -> Result<Joystick, Box<dyn Error>> {
        let text = fs::read_to_string(file)?;
        let build: Build = novafile::serde::from_str_with_schema(&text, &schema)
            .map_err(|error| format!("{file}: {error}"))?;

        Ok(build.controller.joystick)
    };

    let defaults = read(DEFAULTS)?;
    let owner = if Path::new(SETTINGS).exists() {
        read(SETTINGS)?
    } else {
        Joystick::default()
    };

    let horizontal = owner
        .horizontal
        .or(defaults.horizontal)
        .ok_or("no horizontal joystick travel in the defaults")?
        .source("horizontal")?;
    let vertical = owner
        .vertical
        .or(defaults.vertical)
        .ok_or("no vertical joystick travel in the defaults")?
        .source("vertical")?;

    let constants = format!(
        "/// The readings between which the joystick moves from left to right.\n\
         pub const JOYSTICK_HORIZONTAL: Travel = {horizontal};\n\n\
         /// The readings between which the joystick moves from backward to forward.\n\
         pub const JOYSTICK_VERTICAL: Travel = {vertical};\n"
    );

    fs::write(
        Path::new(&env::var("OUT_DIR")?).join("build_settings.rs"),
        constants,
    )?;

    Ok(())
}
