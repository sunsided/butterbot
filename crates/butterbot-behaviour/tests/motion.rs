//! Motion detection, after `MotionService` of the C++ firmware.

use butterbot_behaviour::motion::{Lifted, Motion, Outcome, Pose, Sample};

/// A batch as the accelerometer delivers it: 32 equal samples.
fn steady(sample: Sample) -> Vec<Sample> {
    vec![sample; 32]
}

/// A batch of a robot held in the hand: upright, but not still.
fn held() -> Vec<Sample> {
    (0..32)
        .map(|i| {
            if i % 2 == 0 {
                [1.0, 0.2, 0.0]
            } else {
                [1.0, -0.2, 0.0]
            }
        })
        .collect()
}

/// Feeds the same batch every 320 ms from `start_ms` and returns the outcomes.
fn feed(lifted: &mut Lifted, batch: &[Sample], start_ms: u64, times: u64) -> Vec<Outcome> {
    (0..times)
        .map(|i| lifted.batch(batch, start_ms + i * 320))
        .collect()
}

/// What was reported, in order.
fn motions(outcomes: &[Outcome]) -> Vec<Motion> {
    outcomes
        .iter()
        .filter_map(|outcome| outcome.motion)
        .collect()
}

#[test]
fn the_strongest_axis_gives_the_orientation() {
    assert_eq!(Pose::of([1.0, 0.0, 0.0]), Pose::Straight);
    assert_eq!(Pose::of([-1.0, 0.0, 0.0]), Pose::UpsideDown);
    assert_eq!(Pose::of([0.0, 1.0, 0.0]), Pose::Left);
    assert_eq!(Pose::of([0.0, -1.0, 0.0]), Pose::Right);
    assert_eq!(Pose::of([0.0, 0.0, 1.0]), Pose::Backward);
    assert_eq!(Pose::of([0.0, 0.0, -1.0]), Pose::Forward);
    // Tilted halfway, in free fall, and pushed hard.
    assert_eq!(Pose::of([0.6, 0.6, 0.0]), Pose::Moving);
    assert_eq!(Pose::of([0.1, 0.0, 0.0]), Pose::Moving);
    assert_eq!(Pose::of([2.0, 0.0, 0.0]), Pose::Moving);
}

#[test]
fn a_pick_up_is_reported_once_after_two_seconds() {
    let mut lifted = Lifted::new(0, false);
    let outcomes = feed(&mut lifted, &held(), 320, 20);

    assert_eq!(motions(&outcomes), [Motion::Pickup]);
    // The first batch starts the two seconds, so the eighth is the first after them.
    assert_eq!(outcomes[7].motion, Some(Motion::Pickup));
    assert!(
        outcomes
            .iter()
            .all(|outcome| !outcome.put_down && !outcome.shaken)
    );
}

#[test]
fn standing_still_and_upright_ends_it_without_a_pick_up() {
    let mut lifted = Lifted::new(0, false);
    let outcomes = feed(&mut lifted, &steady([1.0, 0.0, 0.0]), 320, 6);

    assert_eq!(motions(&outcomes), []);
    assert!(!outcomes[4].put_down);
    assert!(outcomes[5].put_down);
}

#[test]
fn a_trusted_bottom_sensor_reports_a_pick_up_without_movement() {
    let mut lifted = Lifted::new(0, true);
    let outcomes = feed(&mut lifted, &steady([1.0, 0.0, 0.0]), 320, 10);

    assert_eq!(motions(&outcomes), [Motion::Pickup]);
    assert!(outcomes.iter().all(|outcome| !outcome.put_down));
}

#[test]
fn a_fall_is_reported_per_side_and_allows_the_next_pick_up() {
    let mut lifted = Lifted::new(0, false);
    let mut outcomes = feed(&mut lifted, &held(), 320, 10);

    outcomes.extend(feed(&mut lifted, &steady([0.0, 1.0, 0.0]), 4_000, 10));
    outcomes.extend(feed(&mut lifted, &steady([-1.0, 0.0, 0.0]), 8_000, 10));
    outcomes.extend(feed(&mut lifted, &held(), 12_000, 10));

    assert_eq!(
        motions(&outcomes),
        [
            Motion::Pickup,
            Motion::Fall,
            Motion::UpsideDown,
            Motion::Pickup
        ]
    );
}

#[test]
fn rolling_to_another_side_restarts_the_two_seconds() {
    let mut lifted = Lifted::new(0, false);

    feed(&mut lifted, &steady([0.0, 1.0, 0.0]), 320, 5);

    let outcomes = feed(&mut lifted, &steady([0.0, 0.0, 1.0]), 1_920, 6);

    assert_eq!(motions(&outcomes), []);
}

#[test]
fn shaking_is_reported_once_until_it_stops() {
    let mut lifted = Lifted::new(0, false);
    let shaking: Vec<Sample> = (0..32)
        .map(|i| {
            if i % 2 == 0 {
                [1.8, 0.0, 0.0]
            } else {
                [-0.2, 0.0, 0.0]
            }
        })
        .collect();
    let outcomes = feed(&mut lifted, &shaking, 320, 4);

    assert_eq!(outcomes.iter().filter(|outcome| outcome.shaken).count(), 1);
    assert!(outcomes[0].shaken);

    // Calm for longer than the window, then shaken again.
    feed(&mut lifted, &held(), 2_000, 3);

    assert!(
        feed(&mut lifted, &shaking, 3_000, 2)
            .iter()
            .any(|outcome| outcome.shaken)
    );
}

#[test]
fn an_empty_batch_changes_nothing() {
    let mut lifted = Lifted::new(0, false);

    assert_eq!(lifted.batch(&[], 320), Outcome::default());
}
