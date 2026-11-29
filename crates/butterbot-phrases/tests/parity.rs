//! The phrase table and the choice of wordings, compared with the C++ firmware. The
//! fixtures come from `fixtures/dump.cpp`.

use butterbot_phrases::{Phrase, Picker};

/// Every wording of the C++ firmware; see `dump.cpp` for the columns.
const PHRASES: &str = include_str!("fixtures/phrases.tsv");

/// The wordings the C++ firmware picks; see `dump.cpp`.
const PICKS: &str = include_str!("fixtures/picks.tsv");

/// The random numbers of `dump.cpp`.
struct Random(u64);

impl Random {
    /// The next number, as `fixture_rand` of `dump.cpp` gives it.
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);

        u32::try_from((self.0 >> 33) & 0x7fff_ffff).unwrap()
    }
}

#[test]
fn table_matches_the_original() {
    let mut lines = PHRASES.lines();

    for (number, phrase) in Phrase::ALL.into_iter().enumerate() {
        assert_eq!(phrase as usize, number);

        for (index, output) in phrase.outputs().iter().enumerate() {
            let line = lines.next().unwrap();
            let expected = format!(
                "{number}\t{index}\t{:08x}\t{}\t{}\t{}",
                output.probability.to_bits(),
                u8::from(output.rare),
                output.spoken,
                output.shown
            );

            assert_eq!(expected, line);
        }
    }

    assert_eq!(lines.next(), None);
}

#[test]
fn picks_match_the_original() {
    let mut random = Random(1);
    let mut picker = Picker::new();
    let mut lines = PICKS.lines();

    for phrase in Phrase::ALL {
        if phrase.outputs().is_empty() {
            continue;
        }

        let mut fields = lines.next().unwrap().split('\t');
        assert_eq!(fields.next(), Some((phrase as usize).to_string().as_str()));

        for expected in fields {
            let wording = picker.pick(phrase, random.next());
            let wording = wording.map_or(-1, |index| i64::try_from(index).unwrap());

            assert_eq!(wording.to_string(), expected, "{phrase:?}");
        }
    }

    assert_eq!(lines.next(), None);
}

#[test]
fn a_phrase_without_wordings_gives_none() {
    assert_eq!(Picker::new().pick(Phrase::None, 0), None);
}
