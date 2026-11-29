//! The lights of the LED module, after `LEDModuleControl` and the LED routines of the C++
//! firmware.

use butterbot_behaviour::lights::Lights;
use butterbot_phrases::Phrase;

/// Whether two brightness values are the same but for rounding.
fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn on_and_off_say_when_nothing_changes() {
    let mut lights = Lights::new();

    assert_eq!(lights.turn_off(), Phrase::LEDAlreadyTurnOFFPhrases);
    assert_eq!(lights.turn_on(), Phrase::LEDTurnONPhrases);
    assert!(close(lights.brightness(123.0), 0.1));
    assert_eq!(lights.turn_on(), Phrase::LEDAlreadyTurnONPhrases);
    assert_eq!(lights.turn_off(), Phrase::LEDTurnOFFPhrases);
    assert!(close(lights.brightness(123.0), 0.0));
}

#[test]
fn a_pattern_counts_as_on() {
    let mut lights = Lights::new();

    lights.strobe();

    assert_eq!(lights.turn_on(), Phrase::LEDAlreadyTurnONPhrases);
    assert_eq!(lights.turn_off(), Phrase::LEDTurnOFFPhrases);
}

#[test]
fn the_strobe_flashes_for_50_ms_every_400_ms() {
    let mut lights = Lights::new();

    assert_eq!(lights.strobe(), Phrase::LEDStrobePhrases);
    assert!(close(lights.brightness(0.0), 0.1));
    assert!(close(lights.brightness(49.0), 0.1));
    assert!(close(lights.brightness(50.0), 0.0));
    assert!(close(lights.brightness(399.0), 0.0));
    assert!(close(lights.brightness(400.0), 0.1));
}

#[test]
fn breathing_starts_dark_and_peaks_in_the_middle() {
    let mut lights = Lights::new();

    assert_eq!(lights.breathe(), Phrase::LEDBreathePhrases);
    assert!(close(lights.brightness(0.0), 0.0));
    assert!(close(lights.brightness(500.0), 0.05));
    assert!(close(lights.brightness(1_000.0), 0.1));
    assert!(close(lights.brightness(2_000.0), 0.0));
}

#[test]
fn faster_stops_at_the_fastest_strobe() {
    let mut lights = Lights::new();

    lights.strobe();

    // 400 ms, then 266.7, 177.8, 118.5, and 100 at the limit.
    for _ in 0..4 {
        assert_eq!(lights.faster(), Phrase::LEDFasterPhrases);
    }

    assert_eq!(lights.faster(), Phrase::LEDAlreadyFasterPhrases);
    assert!(close(lights.brightness(100.0), 0.1));
    assert!(close(lights.brightness(99.0), 0.0));
}

#[test]
fn slower_stops_at_the_slowest_breathing() {
    let mut lights = Lights::new();

    lights.breathe();

    // 2 s, then 3, 4.5, 6.75, and 8 at the limit.
    for _ in 0..4 {
        assert_eq!(lights.slower(), Phrase::LEDSlowerPhrases);
    }

    assert_eq!(lights.slower(), Phrase::LEDAlreadySlowerPhrases);
    assert!(close(lights.brightness(4_000.0), 0.1));
}

#[test]
fn speed_is_agreed_to_even_without_a_pattern() {
    let mut lights = Lights::new();

    assert_eq!(lights.faster(), Phrase::LEDFasterPhrases);
    assert_eq!(lights.slower(), Phrase::LEDSlowerPhrases);
}

#[test]
fn each_pattern_keeps_its_own_speed() {
    let mut lights = Lights::new();

    lights.strobe();
    lights.faster();
    lights.breathe();

    assert!(close(lights.brightness(1_000.0), 0.1));
}

#[test]
fn stored_speeds_are_kept_within_the_limits() {
    let mut lights = Lights::with_periods(0.2, 4.0);

    assert_eq!(lights.periods(), (0.2, 4.0));
    assert!(close(lights.brightness(0.0), 0.0));

    lights.strobe();

    assert!(close(lights.brightness(200.0), 0.1));
    assert_eq!(Lights::with_periods(0.0, 99.0).periods(), (0.1, 8.0));
}
