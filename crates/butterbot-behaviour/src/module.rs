//! The module on the head of the robot: how the robot finds out which one is plugged in,
//! and what it says about that.
//!
//! The connector has two detection pins, six address pins and six control pins. All
//! modules of the robot but one share an address and tell themselves apart by three of the
//! control pins; the temperature and humidity module has its own address and answers on
//! I²C.

use butterbot_phrases::Phrase;

/// A kind of module, in the numbering of the messages to the controller (`ModuleType` of
/// the C++ firmware). A module the robot does not know has the number 0 there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// Temperature and humidity.
    TempHum = 1,
    /// White LEDs.
    Led = 2,
    /// The alarm: a motion sensor.
    Motion = 3,
    /// The gas sensor.
    Gas = 4,
    /// Infrared receiver and transmitter.
    Infrared = 5,
    /// The perfboard.
    Perfboard = 6,
}

/// The I²C address at which the temperature and humidity module answers.
pub const TEMP_HUM_I2C_ADDRESS: u8 = 0x38;

/// The address of the temperature and humidity module.
const TEMP_HUM_ADDRESS: u8 = 61;

/// The address the other modules share.
const SHARED_ADDRESS: u8 = 16;

/// What the pins of the module connector show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pins {
    /// Whether a module is plugged in: the first detection pin low, the second high.
    pub inserted: bool,
    /// The six address pins as a number.
    pub address: u8,
    /// The three control pins that tell the modules of the shared address apart, as a
    /// number.
    pub sub_address: u8,
}

impl Pins {
    /// Reads the pins from the inputs of the I/O expander and the level of the sixth
    /// control pin, which is a pin of the processor (GPIO 2).
    ///
    /// On the expander: detection on pins 9 and 5, the address on pins 10 to 15, the
    /// fourth and fifth control pin on pins 8 and 7.
    #[must_use]
    pub fn read(expander: u16, control_6: bool) -> Self {
        let pin = |number: u8| expander >> number & 1 == 1;

        Self {
            inserted: !pin(9) && pin(5),
            // The six highest pins, in order.
            address: (expander >> 10) as u8,
            sub_address: u8::from(pin(8)) | u8::from(pin(7)) << 1 | u8::from(control_6) << 2,
        }
    }

    /// Whether the address is the one of the temperature and humidity module, so that it
    /// is worth asking for it on I²C.
    #[must_use]
    pub fn may_be_temp_hum(&self) -> bool {
        self.address == TEMP_HUM_ADDRESS
    }

    /// The kind of the module that is plugged in. `temp_hum_answers` says whether
    /// something answers at [`TEMP_HUM_I2C_ADDRESS`]. `None` for a module the robot does
    /// not know.
    #[must_use]
    pub fn kind(&self, temp_hum_answers: bool) -> Option<Kind> {
        match (self.address, self.sub_address) {
            (TEMP_HUM_ADDRESS, _) if temp_hum_answers => Some(Kind::TempHum),
            (SHARED_ADDRESS, 0) => Some(Kind::Motion),
            // The gas module exists with two sub-addresses.
            (SHARED_ADDRESS, 1 | 5) => Some(Kind::Gas),
            (SHARED_ADDRESS, 2) => Some(Kind::Infrared),
            (SHARED_ADDRESS, 3) => Some(Kind::Led),
            (SHARED_ADDRESS, 4) => Some(Kind::Perfboard),
            _ => None,
        }
    }
}

/// What the robot says when a module is plugged in (`inserted`) or taken off. `None` as
/// kind is a module it does not know.
#[must_use]
pub fn phrase(kind: Option<Kind>, inserted: bool) -> Phrase {
    match (kind, inserted) {
        (Some(Kind::TempHum), true) => Phrase::TempHumModuleInsert,
        (Some(Kind::TempHum), false) => Phrase::TempHumModuleRemove,
        (Some(Kind::Led), true) => Phrase::LEDModuleInsert,
        (Some(Kind::Led), false) => Phrase::LEDModuleRemove,
        (Some(Kind::Motion), true) => Phrase::PIRModuleInsert,
        (Some(Kind::Motion), false) => Phrase::PIRModuleRemove,
        (Some(Kind::Gas), true) => Phrase::GasModuleInsert,
        (Some(Kind::Gas), false) => Phrase::GasModuleRemove,
        (Some(Kind::Infrared), true) => Phrase::IRModuleInsert,
        (Some(Kind::Infrared), false) => Phrase::IRModuleRemove,
        (Some(Kind::Perfboard), true) => Phrase::PerfModuleInsert,
        (Some(Kind::Perfboard), false) => Phrase::PerfModuleRemove,
        (None, true) => Phrase::UnknownModuleInsert,
        (None, false) => Phrase::UnknownModuleRemove,
    }
}

/// The payload of the message that tells the controller (`ModuleData` of the C++
/// firmware): the wording, the kind, and whether the module was plugged in.
#[must_use]
pub fn message(wording: u8, kind: Option<Kind>, inserted: bool) -> [u8; 3] {
    [
        wording,
        kind.map_or(0, |kind| kind as u8),
        u8::from(inserted),
    ]
}
