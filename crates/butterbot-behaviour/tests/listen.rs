//! The intro of listening, after `buildAndPlayIntro` of the C++ firmware.

use butterbot_behaviour::listen::{Phase, intro};

/// Random numbers for a test: a simple generator from a seed.
fn numbers(seed: u32) -> impl FnMut() -> u32 {
    let mut state = seed;

    move || {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        state >> 8
    }
}

#[test]
fn effects_come_from_one_family_and_do_not_repeat_early() {
    for seed in 0..500 {
        let intro = intro(numbers(seed));
        let family = |file: &str| file.rsplit('/').nth(1).map(str::to_owned);

        assert_ne!(intro.prompt, "");
        assert!(
            intro
                .effects
                .iter()
                .all(|file| family(file) == family(intro.effects[0]))
        );

        // The smallest family has four effects, so the first four always differ.
        let mut first: Vec<&str> = intro.effects.iter().take(4).copied().collect();
        first.sort_unstable();
        first.dedup();
        assert_eq!(first.len(), intro.effects.len().min(4), "seed {seed}");
    }
}

#[test]
fn effects_fill_the_time_the_prompt_leaves() {
    // The shortest prompt leaves 1747 ms, the longest 969 ms; effects take 256 to 384 ms.
    for seed in 0..500 {
        let count = intro(numbers(seed)).effects.len();

        assert!((3..=7).contains(&count), "seed {seed}: {count} effects");
    }
}

#[test]
fn phases_have_the_numbers_of_the_original() {
    assert_eq!(Phase::Listening.message(), [0]);
    assert_eq!(Phase::NotUnderstood.message(), [1]);
    assert_eq!(Phase::Aborted.message(), [2]);
}
