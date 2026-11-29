//! What the robot does on its own while nobody asks anything of it: after a random pause
//! it rambles, comments on what it sees, drives around, or looks for a person. After
//! `IdleState` and `ObserveRoutine` of the C++ firmware.

use butterbot_phrases::Phrase;
use butterbot_vision::object::Class;

/// How often the robot does something on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Activity {
    /// Never.
    Off,
    /// Every 5 to 10 minutes.
    Chill,
    /// Every 1 to 5 minutes; what the robot starts with.
    #[default]
    Active,
    /// Every 15 to 60 seconds.
    Hyper,
}

impl Activity {
    /// The pause before the robot next does something on its own, in milliseconds, for a
    /// random number. `None` if it never does.
    #[must_use]
    pub fn pause_ms(self, random: u32) -> Option<u32> {
        let (shortest, longest) = match self {
            Self::Off => return None,
            Self::Chill => (300_000, 600_000),
            Self::Active => (60_000, 300_000),
            Self::Hyper => (15_000, 60_000),
        };

        Some(shortest + random % (longest - shortest))
    }
}

/// Something the robot does on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Routine {
    /// Says something.
    Ramble,
    /// Comments on what is in front of the camera.
    Observe,
    /// Drives around.
    Wander,
    /// Looks for a person.
    Person,
}

/// The routines the robot picks from at any time, with their weights.
const ANY_POWER: [(Routine, u32); 2] = [(Routine::Ramble, 3), (Routine::Observe, 1)];

/// The routines the robot picks from only off the charger, because it drives in them.
const UNPLUGGED: [(Routine, u32); 2] = [(Routine::Wander, 2), (Routine::Person, 1)];

impl Routine {
    /// Picks what to do for a random number. Off the charger (`unplugged`) the robot also
    /// picks the routines in which it drives.
    ///
    /// As in the C++ firmware, the first routine is slightly more likely than its weight
    /// says, because the draw includes both ends.
    #[must_use]
    pub fn pick(random: u32, unplugged: bool) -> Option<Self> {
        let driving: &[(Self, u32)] = if unplugged { &UNPLUGGED } else { &[] };
        let routines = ANY_POWER.iter().chain(driving);
        let total: u32 = routines.clone().map(|&(_, weight)| weight).sum();
        let draw = random % (total + 1);
        let mut sum = 0;

        routines
            .into_iter()
            .find(|&&(_, weight)| {
                sum += weight;
                draw <= sum
            })
            .map(|&(routine, _)| routine)
    }
}

/// What the robot says about up to two objects it sees, the surest first: a remark on
/// the pair if it has one, else on the first object.
#[must_use]
pub fn observation(seen: &[Class]) -> Phrase {
    match *seen {
        [] => Phrase::ObserveNone,
        [only] => single(only),
        [first, second, ..] => pair(first, second).unwrap_or_else(|| single(first)),
    }
}

/// What the robot says about one object.
fn single(class: Class) -> Phrase {
    match class {
        Class::Backpack => Phrase::ObserveBackpack,
        Class::Bottle => Phrase::ObserveBottle,
        Class::Controller => Phrase::ObserveController,
        Class::Keyboard => Phrase::ObserveKeyboard,
        Class::Lamp => Phrase::ObserveLamp,
        Class::Laptop => Phrase::ObserveLaptop,
        Class::Mug => Phrase::ObserveMug,
        Class::Notebook => Phrase::ObserveNotebook,
        Class::Phone => Phrase::ObservePhone,
        Class::Plant => Phrase::ObservePlant,
    }
}

/// What the robot says about two objects together, in either order, if it has a remark
/// on that pair.
fn pair(a: Class, b: Class) -> Option<Phrase> {
    let (a, b) = if a as u8 > b as u8 { (b, a) } else { (a, b) };

    Some(match (a, b) {
        (Class::Backpack, Class::Bottle) => Phrase::ObserveBackpackBottle,
        (Class::Backpack, Class::Laptop) => Phrase::ObserveBackpackLaptop,
        (Class::Controller, Class::Laptop) => Phrase::ObserveControllerLaptop,
        (Class::Controller, Class::Phone) => Phrase::ObserveControllerPhone,
        (Class::Keyboard, Class::Mug) => Phrase::ObserveKeyboardMug,
        (Class::Laptop, Class::Mug) => Phrase::ObserveLaptopMug,
        (Class::Laptop, Class::Phone) => Phrase::ObserveLaptopPhone,
        (Class::Laptop, Class::Plant) => Phrase::ObservePlantLaptop,
        (Class::Mug, Class::Plant) => Phrase::ObservePlantMug,
        (Class::Notebook, Class::Phone) => Phrase::ObserveNotebookPhone,
        _ => return None,
    })
}
