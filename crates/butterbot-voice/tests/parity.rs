//! Compares the command table and the fuzzy matcher with the C++ firmware.
//!
//! The fixtures are written by `fixtures/reference.cpp`, which runs the matcher of the C++
//! firmware on the host:
//!
//! - `activations.tsv`: the command table; scenario number, data, text, phonemes, fuzzy
//!   core, threshold.
//! - `matches.tsv`: transcripts made from the phrases with 0 to 5 random errors; for each
//!   the matched phrase (-1 for none), then the index of a random phrase with its distance
//!   and core fit.
//!
//! Phrase indices count the two abort phrases first, then the commands.

use butterbot_voice::ABORT_PHRASES;
use butterbot_voice::activations::ACTIVATIONS;
use butterbot_voice::fuzzy::{Phrase, best_match, core_fit, distance};

/// The command table of the C++ firmware.
const ACTIVATIONS_TSV: &str = include_str!("fixtures/activations.tsv");

/// Results of the matcher of the C++ firmware.
const MATCHES_TSV: &str = include_str!("fixtures/matches.tsv");

/// The phrases as the recognizer of the C++ firmware has them.
fn phrases() -> Vec<Phrase<'static>> {
    ABORT_PHRASES
        .iter()
        .map(|(_, phrase)| *phrase)
        .chain(
            ACTIVATIONS
                .iter()
                .map(butterbot_voice::activations::Activation::phrase),
        )
        .collect()
}

#[test]
fn command_table_matches_the_cpp_firmware() {
    let rows: Vec<Vec<&str>> = ACTIVATIONS_TSV
        .lines()
        .map(|line| line.split('\t').collect())
        .collect();

    assert_eq!(rows.len(), ACTIVATIONS.len());

    for (row, activation) in rows.iter().zip(&ACTIVATIONS) {
        assert_eq!(
            row[0].parse::<u8>().unwrap(),
            activation.scenario as u8,
            "{}",
            row[2]
        );
        assert_eq!(row[1].parse::<u8>().unwrap(), activation.data, "{}", row[2]);
        assert_eq!(row[2], activation.text);
        assert_eq!(row[3], activation.phonemes);
        assert_eq!(row[4], activation.fuzzy_core.unwrap_or(""));
        assert_eq!(
            row[5].parse::<f32>().unwrap().to_bits(),
            activation.fuzzy_threshold.to_bits()
        );
    }
}

#[test]
fn matcher_agrees_with_the_cpp_firmware() {
    let phrases = phrases();
    let mut matched = 0;

    for line in MATCHES_TSV.lines() {
        let row: Vec<&str> = line.split('\t').collect();
        let transcript = row[0];
        let expected = usize::try_from(row[1].parse::<i32>().unwrap()).ok();
        let other = &phrases[row[2].parse::<usize>().unwrap()];

        assert_eq!(best_match(transcript, &phrases), expected, "{transcript:?}");
        matched += usize::from(expected.is_some());

        let expected_distance = row[3].parse::<f32>().unwrap();
        let expected_fit = row[4].parse::<f32>().unwrap();
        assert!(
            (distance(transcript, other) - expected_distance).abs() < 1e-5,
            "{transcript:?}"
        );
        assert!(
            (core_fit(transcript, other) - expected_fit).abs() < 1e-5,
            "{transcript:?}"
        );
    }

    // The fixture exercises both outcomes.
    assert!(matched > 400 && matched < MATCHES_TSV.lines().count() - 400);
}

#[test]
fn every_command_matches_itself() {
    let phrases = phrases();

    for (index, phrase) in phrases.iter().enumerate() {
        let found = best_match(phrase.phonemes, &phrases).expect(phrase.phonemes);

        // Several commands share their phonemes; the first one wins.
        assert_eq!(phrases[found].phonemes, phrases[index].phonemes);
    }
}

#[test]
fn nothing_matches_silence() {
    assert_eq!(best_match("", &phrases()), None);
    assert_eq!(best_match("   ", &phrases()), None);
}
