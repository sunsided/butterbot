//! Rolling dice, after `DiceRollRoutine` of the C++ firmware.

use butterbot_behaviour::dice::{COUNTS, KINDS, Kind, Phase, message, roll};

#[test]
fn a_command_names_its_dice_from_one_on() {
    assert_eq!(Kind::from_detail(0), None);
    assert_eq!(Kind::from_detail(1), Some(Kind::D4));
    assert_eq!(Kind::from_detail(6), Some(Kind::D20));
    assert_eq!(Kind::from_detail(7), Some(Kind::D100));
    assert_eq!(Kind::from_detail(8), None);
}

#[test]
fn messages_have_the_layout_of_the_original() {
    assert_eq!(message(Phase::AskCount, None, 0, 0), [0, 7, 0, 0, 0, 0]);
    assert_eq!(message(Phase::AskKind, None, 3, 0), [1, 7, 3, 0, 0, 0]);
    assert_eq!(
        message(Phase::Rolling, Some(Kind::D20), 3, 0),
        [2, 5, 3, 0, 0, 0]
    );
    assert_eq!(
        message(Phase::Result, Some(Kind::D100), 13, 1_000),
        [3, 6, 13, 0, 0xe8, 0x03]
    );
}

#[test]
fn a_roll_adds_one_to_sides_per_dice() {
    assert_eq!(roll(3, Kind::D6, || 0), 3);
    assert_eq!(roll(3, Kind::D6, || 5), 18);
    assert_eq!(roll(3, Kind::D6, || 6), 3);
    assert_eq!(roll(100, Kind::D100, || 99), 10_000);
    assert_eq!(roll(0, Kind::D4, || 1), 0);
}

#[test]
fn every_word_must_be_heard_as_a_whole_word_of_its_phrase() {
    let cores = COUNTS
        .iter()
        .map(|word| word.phrase)
        .chain(KINDS.iter().map(|word| word.phrase));

    for phrase in cores {
        let core = phrase.core.expect("every dice word has a core");

        assert!(
            phrase.phonemes.contains(core),
            "{core} not in {}",
            phrase.phonemes
        );
    }

    assert_eq!(COUNTS.iter().map(|word| word.meaning).max(), Some(100));
    assert_eq!(
        KINDS
            .iter()
            .filter(|word| word.meaning == Kind::D20)
            .count(),
        6
    );
}
