//! What the `CircuitMess` `ButterBot` says.
//!
//! The robot has a table of [`Phrase`]s, things it can say, each with one or more wordings
//! ([`Output`]s). A [`Picker`] chooses a wording at random, without repeating one before
//! all others had their turn.
//!
//! The robot sends the numbers of phrase and wording to its controller, which shows the
//! text from its own copy of the table. Both numbers are therefore part of the link.
//!
//! Ported from the firmware of `CircuitMess` (MIT, Copyright (c) 2026 `CircuitMess` d.o.o.); the
//! notice is in `LICENSE-CircuitMess.md` at the root of the repository. The wordings are
//! theirs.

#![forbid(unsafe_code)]

mod table;

pub use table::Phrase;

/// The largest value of the random numbers a [`Picker`] takes: `RAND_MAX` of the robot.
pub const RANDOM_MAX: u32 = 0x7fff_ffff;

/// One wording of a phrase.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Output {
    /// The text the robot speaks. Some hold `printf` placeholders such as `%s`.
    pub spoken: &'static str,
    /// The text the controller shows; empty if it is the spoken one. See [`Output::shown`].
    pub shown: &'static str,
    /// How likely this wording is, 0 to 1. Zero or less: an equal share of what the others
    /// leave.
    pub probability: f32,
    /// A rare wording is never the first one the robot uses for its phrase.
    pub rare: bool,
}

impl Output {
    /// The text the controller shows for this wording.
    #[must_use]
    pub fn shown(&self) -> &'static str {
        if self.shown.is_empty() {
            self.spoken
        } else {
            self.shown
        }
    }
}

/// Chooses wordings, and remembers which ones it used.
///
/// For each phrase it goes through all wordings before one comes again, and keeps the rare
/// ones out of the very first choice.
#[derive(Debug, Clone)]
pub struct Picker {
    /// By phrase and wording: whether the wording was used in the current round.
    used: Vec<Vec<bool>>,
    /// By phrase: whether a wording of it was ever picked, which admits the rare ones.
    started: Vec<bool>,
}

impl Default for Picker {
    fn default() -> Self {
        Self::new()
    }
}

impl Picker {
    /// A picker that has not picked anything yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            used: Phrase::ALL
                .iter()
                .map(|phrase| vec![false; phrase.outputs().len()])
                .collect(),
            started: vec![false; Phrase::ALL.len()],
        }
    }

    /// Picks a wording of `phrase` and returns its number. `random` is a random number from
    /// 0 to [`RANDOM_MAX`]. `None` if the phrase has no wording to pick: none at all, or only
    /// rare ones on the first pick.
    pub fn pick(&mut self, phrase: Phrase, random: u32) -> Option<usize> {
        let outputs = phrase.outputs();
        let allow_rare = self.started[phrase as usize];
        let used = &mut self.used[phrase as usize];
        let eligible = |output: &Output| allow_rare || !output.rare;

        // A new round once every eligible wording had its turn.
        if outputs
            .iter()
            .zip(used.iter())
            .all(|(output, &used)| used || !eligible(output))
        {
            used.fill(false);
        }

        let mut candidates: Vec<(usize, f32)> = outputs
            .iter()
            .enumerate()
            .filter(|&(index, output)| eligible(output) && !used[index])
            .map(|(index, output)| (index, output.probability))
            .collect();

        let &(last, _) = candidates.last()?;
        self.started[phrase as usize] = true;

        spread(&mut candidates);

        // Both numbers are below 2^31; the division is the one of the C++ firmware.
        #[expect(
            clippy::cast_precision_loss,
            reason = "as the C++ firmware computes it"
        )]
        let random = random as f32 / RANDOM_MAX as f32;
        let mut sum = 0.0_f32;

        let picked = candidates
            .iter()
            .find(|&&(_, probability)| {
                sum += probability;
                random <= sum
            })
            // The sum can end just below 1.
            .map_or(last, |&(index, _)| index);

        used[picked] = true;

        Some(picked)
    }
}

/// Turns the probabilities of the candidates into shares that add up to 1: scales them down
/// if they exceed 1, and otherwise gives what is left to the candidates without one, in
/// equal parts. If every candidate has one, they are scaled up.
fn spread(candidates: &mut [(usize, f32)]) {
    let mut sum = 0.0_f32;
    let mut without = 0_u16;

    for &(_, probability) in candidates.iter() {
        if probability <= 0.0 {
            without += 1;
        } else {
            sum += probability;
        }
    }

    if sum > 1.0 {
        for (_, probability) in candidates
            .iter_mut()
            .filter(|(_, probability)| *probability > 0.0)
        {
            *probability /= sum;
        }
    } else if sum < 1.0 {
        if without > 0 {
            let share = (1.0 - sum) / f32::from(without);

            for (_, probability) in candidates
                .iter_mut()
                .filter(|(_, probability)| *probability <= 0.0)
            {
                *probability = share;
            }
        } else {
            for (_, probability) in candidates.iter_mut() {
                *probability /= sum;
            }
        }
    }
}

/// Fills the gaps of a wording, `%s` and `%d`, with `values` in their order, as `printf`
/// does in the C++ firmware. A gap without a value stays empty; values without a gap are
/// left out.
#[must_use]
pub fn fill(wording: &str, values: &[&dyn core::fmt::Display]) -> String {
    let mut filled = String::with_capacity(wording.len());
    let mut values = values.iter();
    let mut rest = wording;

    while let Some(at) = rest.find('%') {
        let (before, gap) = rest.split_at(at);

        filled.push_str(before);

        if gap.starts_with("%s") || gap.starts_with("%d") {
            if let Some(value) = values.next() {
                filled.push_str(&value.to_string());
            }

            rest = &gap[2..];
        } else {
            filled.push('%');
            rest = &gap[1..];
        }
    }

    filled.push_str(rest);

    filled
}
