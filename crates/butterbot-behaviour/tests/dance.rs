//! The dance, after `DanceRoutine` of the C++ firmware.

use butterbot_behaviour::dance::{Choreography, length_ms, remark_pause_ms, remarks};
use butterbot_behaviour::drive::Move;

#[test]
fn every_move_is_followed_by_its_counterpart() {
    let mut numbers = [0, 0, 0, 1].into_iter();
    let mut dance = Choreography::default();
    let mut next = || dance.next(|| numbers.next().unwrap_or(0));

    assert_eq!(
        next(),
        Move {
            left: 60,
            right: 60,
            ms: 800
        }
    );
    assert_eq!(
        next(),
        Move {
            left: -60,
            right: -60,
            ms: 800
        }
    );
    // Number 0 again, but not the same pair again; the second of the pair first.
    assert_eq!(
        next(),
        Move {
            left: 80,
            right: -80,
            ms: 600
        }
    );
    assert_eq!(
        next(),
        Move {
            left: -80,
            right: 80,
            ms: 600
        }
    );
}

#[test]
fn no_pair_comes_twice_in_a_row() {
    let mut seed = 7_u32;
    let mut dance = Choreography::default();
    let mut last = None;

    for _ in 0..200 {
        let first = dance.next(|| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            seed >> 16
        });
        let second = dance.next(|| unreachable!("the counterpart needs no number"));
        let pair = (first.ms, first.left.abs().max(first.right.abs()));

        assert_ne!(first, second);
        assert_eq!(first.ms, second.ms);
        assert_ne!(Some(pair), last);
        last = Some(pair);
    }
}

#[test]
fn lengths_and_remarks_follow_the_cpp_firmware() {
    assert_eq!(length_ms(0), 8_000);
    assert_eq!(length_ms(17_000), 25_000);
    assert_eq!(length_ms(17_001), 8_000);
    assert_eq!(remark_pause_ms(0), 3_000);
    assert_eq!(remark_pause_ms(1_999), 4_999);
    assert!(remarks(34));
    assert!(!remarks(35));
}
