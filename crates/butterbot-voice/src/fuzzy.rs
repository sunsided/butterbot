//! Fuzzy matching of a heard phoneme transcript against the known phrases.
//!
//! The speech recognizer reports what it heard as a string of phonemes even when it could
//! not settle on a phrase. This module finds the phrase that transcript most likely meant.
//! It is a port of the matcher of the C++ firmware and gives the same results.
//!
//! The measure is an edit distance over phonemes with costs that follow how the recognizer
//! errs: similar sounds are cheap to confuse, weak sounds cheap to lose, short filler words
//! count less and the *core* words of a phrase count more. A phrase is accepted when its
//! distance is below its threshold and its core words are found in the transcript.
//!
//! Phonemes are single ASCII characters in the alphabet of the recognizer; words are
//! separated by spaces.

/// Weight of the phonemes of words with at most [`SHORT_WORD_MAX_PHONEMES`] phonemes.
const SHORT_WORD_WEIGHT: f32 = 0.5;

/// Longest word that counts as a short word.
const SHORT_WORD_MAX_PHONEMES: usize = 4;

/// Weight of the phonemes of core words.
const CORE_WORD_WEIGHT: f32 = 2.0;

/// Cost of a phoneme that repeats the one before it.
const REPEAT_PHONEME_COST: f32 = 0.1;

/// Two transcript phonemes this cheap to substitute count as a repetition.
const REPEAT_SIMILARITY_MAX: f32 = 0.3;

/// Highest cost of an error at the last phoneme.
const TAIL_PHONEME_COST: f32 = 0.3;

/// Highest cost of an error at the first phoneme.
const HEAD_PHONEME_COST: f32 = 0.3;

/// Shortest phrase whose first and last consonant may be lost cheaply.
const EDGE_DISCOUNT_MIN_PHRASE: usize = 6;

/// Shortest transcript whose first and last phoneme may be wrong cheaply.
const EDGE_DISCOUNT_MIN_TRANSCRIPT: usize = 4;

/// Highest cost of a nasal the recognizer heard before a plosive.
const NASAL_INTRUSION_COST: f32 = 0.3;

/// Worst [`core_fit`] a phrase may have to be accepted.
const CORE_MATCH_MAX: f32 = 0.4;

/// Threshold of a phrase unless it sets its own.
pub const DEFAULT_THRESHOLD: f32 = 0.2;

/// A phrase the matcher knows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Phrase<'a> {
    /// The phonemes of the phrase, words separated by spaces.
    pub phonemes: &'a str,
    /// The words of the phrase that must be heard, separated by spaces. Each one is a word
    /// of [`Self::phonemes`]. `None` if no word is required.
    pub core: Option<&'a str>,
    /// The distance below which the phrase is accepted.
    pub threshold: f32,
}

/// Finds the phrase a transcript most likely meant.
///
/// Returns the index of the accepted phrase with the smallest [`distance`], or `None` if no
/// phrase is accepted or the transcript is empty.
#[must_use]
pub fn best_match(transcript: &str, phrases: &[Phrase<'_>]) -> Option<usize> {
    let transcript = strip_spaces(transcript);

    if transcript.is_empty() {
        return None;
    }

    let mut best: Option<(usize, f32)> = None;

    for (index, phrase) in phrases.iter().enumerate() {
        let score = phrase_distance(&transcript, &Weighted::new(phrase.phonemes, phrase.core));
        let accepted =
            core_words_fit(&transcript, phrase.core) <= CORE_MATCH_MAX && score < phrase.threshold;

        if accepted && best.is_none_or(|(_, best_score)| score < best_score) {
            best = Some((index, score));
        }
    }

    best.map(|(index, _)| index)
}

/// The distance between a transcript and a phrase: 0 for a perfect match, around 1 for
/// unrelated ones.
#[must_use]
pub fn distance(transcript: &str, phrase: &Phrase<'_>) -> f32 {
    phrase_distance(
        &strip_spaces(transcript),
        &Weighted::new(phrase.phonemes, phrase.core),
    )
}

/// How badly the core words of a phrase are missing from a transcript: 0 if all are found
/// somewhere in it, growing with the errors in the worst one. 0 without core words.
#[must_use]
pub fn core_fit(transcript: &str, phrase: &Phrase<'_>) -> f32 {
    core_words_fit(&strip_spaces(transcript), phrase.core)
}

/// The manner of articulation of a phoneme, as far as the costs care.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    /// A vowel.
    Vowel,
    /// A stop such as P or B.
    Plosive,
    /// A fricative such as F or S.
    Fricative,
    /// An affricate, as in "ch" and "j".
    Affricate,
    /// A nasal such as M or N.
    Nasal,
    /// A glide or liquid such as L or R.
    Glide,
    /// Not a phoneme of the recognizer.
    Other,
}

/// The class of a phoneme.
fn class(phoneme: u8) -> Class {
    match phoneme {
        b'a' | b'b' | b'c' | b'd' | b'e' | b'f' | b'g' | b'i' | b'k' | b'm' | b'n' | b'o'
        | b't' | b'u' | b'w' => Class::Vowel,
        b'P' | b'B' | b'T' | b'D' | b'K' | b'G' => Class::Plosive,
        b'F' | b'V' | b'S' | b'Z' | b's' | b'r' | b'v' | b'j' | b'h' => Class::Fricative,
        b'p' | b'q' => Class::Affricate,
        b'M' | b'N' | b'l' => Class::Nasal,
        b'L' | b'R' | b'W' | b'Y' => Class::Glide,
        _ => Class::Other,
    }
}

/// Pairs that differ in voicing only.
const VOICING_PAIRS: [&[u8; 2]; 8] = [b"PB", b"TD", b"KG", b"FV", b"SZ", b"sr", b"vj", b"pq"];

/// Vowels that sound alike.
const NEAR_VOWEL_PAIRS: [&[u8; 2]; 15] = [
    b"gm", b"fa", b"cn", b"cf", b"en", b"eb", b"wo", b"df", b"kc", b"fg", b"ec", b"cg", b"ci",
    b"cm", b"ca",
];

/// Consonants that speakers with an accent swap.
const ACCENT_PAIRS: [&[u8; 2]; 11] = [
    b"vT", b"vF", b"vS", b"jD", b"jZ", b"WV", b"ps", b"qY", b"KT", b"GD", b"DB",
];

/// Whether two phonemes form one of the pairs, in either order.
fn is_pair(a: u8, b: u8, pairs: &[&[u8; 2]]) -> bool {
    pairs
        .iter()
        .any(|pair| (a == pair[0] && b == pair[1]) || (a == pair[1] && b == pair[0]))
}

/// The cost of a phoneme that is missing or extra. Weak sounds are cheaper.
fn indel_cost(phoneme: u8) -> f32 {
    match phoneme {
        b'c' => 0.4,
        b'L' | b'R' | b'h' | b'j' | b'v' => 0.5,
        _ => 1.0,
    }
}

/// The cost of hearing one phoneme for another.
///
/// With `weak_cap`, a substitution that involves a weak sound costs no more than losing it.
fn substitution_cost(a: u8, b: u8, weak_cap: bool) -> f32 {
    if a == b {
        return 0.0;
    }

    if is_pair(a, b, &VOICING_PAIRS) || is_pair(a, b, &NEAR_VOWEL_PAIRS) {
        return 0.3;
    }

    if is_pair(a, b, &ACCENT_PAIRS) {
        return 0.4;
    }

    let mut cost = 1.0;

    if class(a) == class(b) {
        cost = if class(a) == Class::Vowel { 0.5 } else { 0.6 };
    }

    if weak_cap && cost > 0.5 && (indel_cost(a) < 1.0 || indel_cost(b) < 1.0) {
        cost = 0.5;
    }

    cost
}

/// The cost of a missing or extra phoneme in a word of the given weight. The weight does
/// not apply to weak sounds.
fn weighted_indel_cost(phoneme: u8, weight: f32) -> f32 {
    let cost = indel_cost(phoneme);

    if cost < 1.0 { cost } else { cost * weight }
}

/// The phonemes of a string without the spaces between words.
fn strip_spaces(phonemes: &str) -> Vec<u8> {
    phonemes
        .bytes()
        .filter(|&phoneme| phoneme != b' ')
        .collect()
}

/// The words of a phoneme string.
fn words(phonemes: &str) -> impl Iterator<Item = &[u8]> {
    phonemes
        .as_bytes()
        .split(|&phoneme| phoneme == b' ')
        .filter(|word| !word.is_empty())
}

/// A phrase as a flat list of phonemes, each with the weight of its word.
struct Weighted {
    /// The phonemes without spaces.
    chars: Vec<u8>,
    /// The weight of each phoneme; same length as `chars`.
    weights: Vec<f32>,
}

impl Weighted {
    /// Weighs the phonemes of a phrase: core words count double, short words half.
    fn new(phonemes: &str, core: Option<&str>) -> Self {
        let mut chars = Vec::with_capacity(phonemes.len());
        let mut weights = Vec::with_capacity(phonemes.len());

        for word in words(phonemes) {
            let weight = if core.is_some_and(|core| words(core).any(|core| core == word)) {
                CORE_WORD_WEIGHT
            } else if word.len() <= SHORT_WORD_MAX_PHONEMES {
                SHORT_WORD_WEIGHT
            } else {
                1.0
            };

            chars.extend_from_slice(word);
            weights.extend(std::iter::repeat_n(weight, word.len()));
        }

        Self { chars, weights }
    }

    /// The cost of an extra phoneme of the phrase at the 1-based position `j`.
    fn extra_cost(&self, j: usize) -> f32 {
        let length = self.chars.len();
        let edges = length >= EDGE_DISCOUNT_MIN_PHRASE;

        if j >= 2 && self.chars[j - 1] == self.chars[j - 2] {
            REPEAT_PHONEME_COST
        } else if j == length && edges && class(self.chars[length - 1]) != Class::Vowel {
            TAIL_PHONEME_COST
        } else if j == 1 && edges && class(self.chars[0]) != Class::Vowel {
            HEAD_PHONEME_COST
        } else {
            weighted_indel_cost(self.chars[j - 1], self.weights[j - 1])
        }
    }
}

/// Whether the transcript phoneme at the 1-based position `i` repeats the one before it.
fn repeats(transcript: &[u8], i: usize) -> bool {
    i >= 2 && substitution_cost(transcript[i - 1], transcript[i - 2], true) <= REPEAT_SIMILARITY_MAX
}

/// Whether the transcript phoneme at the 1-based position `i` is a nasal before a plosive,
/// which the recognizer tends to hear where there is none.
fn is_nasal_intrusion(transcript: &[u8], i: usize) -> bool {
    i < transcript.len()
        && class(transcript[i - 1]) == Class::Nasal
        && class(transcript[i]) == Class::Plosive
}

/// Weighted edit distance between a transcript without spaces and a phrase, divided by the
/// length of the longer one.
fn phrase_distance(transcript: &[u8], phrase: &Weighted) -> f32 {
    let n = transcript.len();
    let m = phrase.chars.len();

    let mut previous = vec![0.0_f32; m + 1];
    let mut current = vec![0.0_f32; m + 1];

    for j in 1..=m {
        previous[j] = previous[j - 1] + phrase.extra_cost(j);
    }

    for i in 1..=n {
        let heard = transcript[i - 1];
        let repeat = repeats(transcript, i);
        let at_start = i == 1 && n >= EDGE_DISCOUNT_MIN_TRANSCRIPT;
        let at_end = i == n && n >= EDGE_DISCOUNT_MIN_TRANSCRIPT;
        let nasal_intrusion = is_nasal_intrusion(transcript, i);

        current[0] = previous[0]
            + if repeat {
                REPEAT_PHONEME_COST
            } else if at_start {
                indel_cost(heard).min(HEAD_PHONEME_COST)
            } else {
                indel_cost(heard)
            };

        for j in 1..=m {
            let weight = phrase.weights[j - 1];

            let mut delete_cost = if repeat {
                REPEAT_PHONEME_COST
            } else {
                weighted_indel_cost(heard, weight)
            };

            if nasal_intrusion {
                delete_cost = delete_cost.min(NASAL_INTRUSION_COST);
            }

            let mut substitute_cost = substitution_cost(heard, phrase.chars[j - 1], true) * weight;

            if at_start {
                delete_cost = delete_cost.min(HEAD_PHONEME_COST);
                substitute_cost = substitute_cost.min(HEAD_PHONEME_COST);
            }

            if at_end {
                delete_cost = delete_cost.min(TAIL_PHONEME_COST);
                substitute_cost = substitute_cost.min(TAIL_PHONEME_COST);
            }

            let delete = previous[j] + delete_cost;
            let insert = current[j - 1] + phrase.extra_cost(j);
            let substitute = previous[j - 1] + substitute_cost;

            current[j] = delete.min(insert).min(substitute);
        }

        core::mem::swap(&mut previous, &mut current);
    }

    previous[m] / count(n.max(m))
}

/// How badly one core word is missing from a transcript: the cheapest way to find the word
/// anywhere in the transcript, divided by the length of the word.
fn core_word_fit(transcript: &[u8], word: &[u8]) -> f32 {
    let n = transcript.len();

    if n == 0 {
        return 1.0;
    }

    let mut previous = vec![0.0_f32; n + 1];
    let mut current = vec![0.0_f32; n + 1];

    for &wanted in word {
        current[0] = previous[0] + indel_cost(wanted);

        for i in 1..=n {
            let heard = transcript[i - 1];

            let mut extra_cost = if repeats(transcript, i) {
                REPEAT_PHONEME_COST
            } else {
                indel_cost(heard)
            };

            if is_nasal_intrusion(transcript, i) {
                extra_cost = extra_cost.min(NASAL_INTRUSION_COST);
            }

            let swapped = previous[i - 1] + substitution_cost(wanted, heard, false);
            let skipped = previous[i] + indel_cost(wanted);
            let extra = current[i - 1] + extra_cost;

            current[i] = swapped.min(skipped).min(extra);
        }

        core::mem::swap(&mut previous, &mut current);
    }

    previous.iter().copied().fold(f32::INFINITY, f32::min) / count(word.len())
}

/// The fit of the worst core word; see [`core_fit`].
fn core_words_fit(transcript: &[u8], core: Option<&str>) -> f32 {
    core.map_or(0.0, |core| {
        words(core)
            .map(|word| core_word_fit(transcript, word))
            .fold(0.0, f32::max)
    })
}

/// A number of phonemes as a float.
#[expect(
    clippy::cast_precision_loss,
    reason = "phrases have far fewer than 2^24 phonemes"
)]
fn count(phonemes: usize) -> f32 {
    phonemes as f32
}
