//! Objects the robot can name, and what it does around the model that tells them apart.
//!
//! The model takes the middle of a camera picture and gives one score per [`Class`]. The
//! robot names the best class if the model is sure, the two best if it is half sure, and
//! nothing otherwise.

/// Side of a camera picture, in pixels.
pub const PICTURE_SIDE: usize = 128;

/// Bytes of a camera picture: two per pixel (RGB565, high byte first).
pub const PICTURE_LEN: usize = PICTURE_SIDE * PICTURE_SIDE * 2;

/// Side of the picture the model takes, in pixels.
pub const INPUT_SIDE: usize = 120;

/// Bytes of the picture the model takes: three per pixel (red, green, blue).
pub const INPUT_LEN: usize = INPUT_SIDE * INPUT_SIDE * 3;

/// Lowest raw score at which the best class is named alone: 0.9 of 255, rounded up.
const SURE: u8 = 230;

/// Lowest raw score of the second-best class at which both are named: 0.4 of 255.
const HALF_SURE: u8 = 102;

/// An object the model knows, in the order of its scores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Class {
    /// A backpack.
    Backpack,
    /// A bottle.
    Bottle,
    /// The controller of the robot.
    Controller,
    /// A keyboard.
    Keyboard,
    /// A lamp.
    Lamp,
    /// A laptop.
    Laptop,
    /// A mug.
    Mug,
    /// A notebook.
    Notebook,
    /// A phone.
    Phone,
    /// A plant.
    Plant,
}

impl Class {
    /// All classes, in the order of the scores of the model.
    pub const ALL: [Self; 10] = [
        Self::Backpack,
        Self::Bottle,
        Self::Controller,
        Self::Keyboard,
        Self::Lamp,
        Self::Laptop,
        Self::Mug,
        Self::Notebook,
        Self::Phone,
        Self::Plant,
    ];

    /// The name of the object, as the C++ firmware spells it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Backpack => "Backpack",
            Self::Bottle => "Bottle",
            Self::Controller => "Controller",
            Self::Keyboard => "Keyboard",
            Self::Lamp => "Lamp",
            Self::Laptop => "Laptop",
            Self::Mug => "Mug",
            Self::Notebook => "Notebook",
            Self::Phone => "Phone",
            Self::Plant => "Plant",
        }
    }
}

/// Fills the input of the model from a camera picture: the middle [`INPUT_SIDE`] ×
/// [`INPUT_SIDE`] pixels, each colour widened to eight bits by a shift (so white is 248,
/// 252, 248, as in the C++ firmware).
///
/// Returns `false` and leaves `input` alone unless `picture` holds [`PICTURE_LEN`] bytes and
/// `input` [`INPUT_LEN`].
pub fn fill_input(picture: &[u8], input: &mut [u8]) -> bool {
    if picture.len() != PICTURE_LEN || input.len() != INPUT_LEN {
        return false;
    }

    let margin = (PICTURE_SIDE - INPUT_SIDE) / 2;
    let rows = picture.chunks_exact(PICTURE_SIDE * 2).skip(margin);

    for (row, out_row) in rows.zip(input.chunks_exact_mut(INPUT_SIDE * 3)) {
        let pixels = row[margin * 2..].chunks_exact(2);

        for (pixel, out) in pixels.zip(out_row.chunks_exact_mut(3)) {
            let pixel = u16::from_be_bytes([pixel[0], pixel[1]]);

            // The masks keep each colour within eight bits after its shift.
            out[0] = ((pixel >> 11) << 3).to_le_bytes()[0];
            out[1] = (((pixel >> 5) & 0x3f) << 2).to_le_bytes()[0];
            out[2] = ((pixel & 0x1f) << 3).to_le_bytes()[0];
        }
    }

    true
}

/// The objects the robot names, given the raw scores of the model, one per [`Class`]:
/// the best class if its score is at least 0.9 of 255, else the two best if the second
/// scores at least 0.4 of 255, else none. None either if `scores` is not one per class.
///
/// Of classes with the same score the earlier one counts as better. The C++ firmware
/// leaves that order open.
#[must_use]
pub fn named(scores: &[u8]) -> Vec<Class> {
    if scores.len() != Class::ALL.len() {
        return Vec::new();
    }

    let mut ranked: Vec<(Class, u8)> = Class::ALL.into_iter().zip(scores.iter().copied()).collect();
    ranked.sort_by_key(|&(_, score)| core::cmp::Reverse(score));

    let (best, second) = (ranked[0], ranked[1]);

    if best.1 >= SURE {
        vec![best.0]
    } else if second.1 >= HALF_SURE {
        vec![best.0, second.0]
    } else {
        Vec::new()
    }
}
