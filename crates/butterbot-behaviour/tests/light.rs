//! The status light, after `LEDControl` of the C++ firmware.

use butterbot_behaviour::light::Pattern;

#[test]
fn listening_wins_over_sounding() {
    assert_eq!(Pattern::of(false, false), Pattern::Idle);
    assert_eq!(Pattern::of(false, true), Pattern::Sounding);
    assert_eq!(Pattern::of(true, false), Pattern::Listening);
    assert_eq!(Pattern::of(true, true), Pattern::Listening);
}

#[test]
fn idle_flashes_for_50_ms_every_1050_ms() {
    assert!(Pattern::Idle.is_lit(0));
    assert!(Pattern::Idle.is_lit(49));
    assert!(!Pattern::Idle.is_lit(50));
    assert!(!Pattern::Idle.is_lit(1_049));
    assert!(Pattern::Idle.is_lit(1_050));
}

#[test]
fn listening_flashes_for_50_ms_every_350_ms() {
    assert!(Pattern::Listening.is_lit(0));
    assert!(!Pattern::Listening.is_lit(50));
    assert!(!Pattern::Listening.is_lit(349));
    assert!(Pattern::Listening.is_lit(350));
}

#[test]
fn sounding_is_steady() {
    assert!((0..2_000).all(|elapsed| Pattern::Sounding.is_lit(elapsed)));
}
