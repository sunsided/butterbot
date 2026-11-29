//! The temperature and humidity module, after `RM_TempHumModule` and the routines of the
//! C++ firmware.

use butterbot_behaviour::climate::{Reading, Scale, message};

#[test]
fn a_reading_is_decoded_as_in_the_data_sheet() {
    // Humidity 0x80000 of 0x100000 is 50 %; temperature 0x60000 is 0.375 * 200 - 50 = 25.
    let reading = Reading::decode([0x1C, 0x80, 0x00, 0x06, 0x00, 0x00]);

    assert_eq!(
        reading,
        Reading {
            celsius: 25,
            humidity: 50
        }
    );
}

#[test]
fn a_reading_is_rounded_towards_zero() {
    // Temperature 0x3FFFF is just under 0 degrees, -0.0002.
    let reading = Reading::decode([0, 0xFF, 0xFF, 0xF3, 0xFF, 0xFF]);

    assert_eq!(
        reading,
        Reading {
            celsius: 0,
            humidity: 99
        }
    );
    assert_eq!(Reading::decode([0; 6]).celsius, -50);
    assert_eq!(Reading::decode([0, 0, 0, 0x0F, 0xFF, 0xFF]).celsius, 149);
}

#[test]
fn scales_convert_and_speak() {
    assert_eq!(Scale::Celsius.convert(21), 21);
    assert_eq!(Scale::Fahrenheit.convert(21), 69);
    assert_eq!(Scale::Fahrenheit.convert(-10), 14);
    assert_eq!(Scale::Kelvin.convert(21), 294);
    assert_eq!(Scale::Celsius.spoken(21), "21 degrees Celsius");
    assert_eq!(Scale::Fahrenheit.spoken(69), "69 degrees Fahrenheit");
    assert_eq!(Scale::Kelvin.spoken(294), "294 Kelvin");
}

#[test]
fn the_controller_gets_the_reading_in_the_scale() {
    let reading = Reading {
        celsius: 21,
        humidity: 40,
    };

    assert_eq!(
        message(3, Some(reading), Scale::Celsius),
        [3, 0, 21, 0, 40, 0]
    );
    assert_eq!(
        message(0, Some(reading), Scale::Kelvin),
        [0, 0, 0x26, 0x01, 40, 2]
    );
    assert_eq!(message(1, None, Scale::Fahrenheit), [1, 1, 0, 0, 0, 1]);
    assert_eq!(Scale::Kelvin.message(2), [2, 2]);
}
