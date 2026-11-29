//! The annoyance of the robot about pokes, as `PokeEventRoutine` of the C++ firmware
//! computes it.

use butterbot_behaviour::poke::{Level, Pokes};
use butterbot_phrases::Phrase;

#[test]
fn annoyance_rises_every_five_pokes() {
    let mut pokes = Pokes::new();
    let levels: Vec<Level> = (0..12)
        .map(|poke| pokes.poke(5_000 + poke * 1_000))
        .collect();

    assert_eq!(levels[..4], [Level::One; 4]);
    assert_eq!(levels[4..9], [Level::Two; 5]);
    assert_eq!(levels[9..], [Level::Three; 3]);
}

#[test]
fn a_minute_of_peace_starts_the_count_again() {
    let mut pokes = Pokes::new();

    for poke in 0..10 {
        pokes.poke(poke * 100);
    }

    assert_eq!(pokes.poke(900 + 59_999), Level::Three);
    assert_eq!(pokes.poke(900 + 59_999 + 60_000), Level::One);
}

#[test]
fn the_first_poke_is_level_one_whenever_it_comes() {
    assert_eq!(Pokes::new().poke(0), Level::One);
    assert_eq!(Pokes::new().poke(3_600_000), Level::One);
}

#[test]
fn level_names_its_phrase_and_message() {
    assert_eq!(Level::One.phrase(), Phrase::PokeLvl1);
    assert_eq!(Level::Three.phrase(), Phrase::PokeLvl3);
    assert_eq!(Level::Two.message(7), [1, 7]);
}

#[test]
fn the_count_does_not_wrap() {
    let mut pokes = Pokes::new();
    let last = (0..300).map(|poke| pokes.poke(poke)).last();

    assert_eq!(last, Some(Level::Three));
}
