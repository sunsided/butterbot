//! The patterns of the lights. The small lights follow the numbers of `LEDController.h`
//! of the C++ firmware; the big green light blinks longer, to be seen.

use butterbot_controller::lamps::{Lamp, Pattern};

#[test]
fn a_searching_controller_blinks_twice_a_second() {
    let on: Vec<_> = (0..1_000)
        .step_by(25)
        .filter(|&ms| Pattern::SEARCHING.is_on(ms))
        .collect();

    assert_eq!(on, [0, 25, 50, 500, 525, 550]);
}

#[test]
fn the_big_light_blinks_three_times_a_second_while_searching() {
    let starts: Vec<_> = (0..2_000)
        .filter(|&ms| Pattern::Triple.is_on(ms) && (ms == 0 || !Pattern::Triple.is_on(ms - 1)))
        .collect();

    assert_eq!(starts, [0, 200, 400, 1_000, 1_200, 1_400]);
}

#[test]
fn a_report_blinks_once_for_every_ten_bytes_and_at_least_once() {
    let blinks = |detail_len| {
        let pattern = Pattern::data(detail_len);

        (0..10_000)
            .filter(|&ms| pattern.is_on(ms) && (ms == 0 || !pattern.is_on(ms - 1)))
            .count()
    };

    assert_eq!(blinks(0), 1);
    assert_eq!(blinks(9), 1);
    assert_eq!(blinks(35), 3);
}

#[test]
fn a_new_report_starts_the_blinks_anew_but_a_running_pattern_goes_on() {
    let mut lamp = Lamp::default();

    lamp.set(Pattern::data(0), 1_000);
    assert!(lamp.is_on(1_000));
    assert!(!lamp.is_on(1_150));

    lamp.set(Pattern::data(0), 1_150);
    assert!(lamp.is_on(1_150));

    lamp.set(Pattern::SEARCHING, 2_000);
    lamp.set(Pattern::SEARCHING, 2_100);
    assert!(!lamp.is_on(2_100));
    assert!(lamp.is_on(2_500));
}
