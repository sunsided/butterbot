//! Faces the detector found in a picture.

/// A face in a picture, as the detector reports it: a box in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    /// Left edge of the box, in pixels from the left of the picture.
    pub left: i32,
    /// Top edge of the box, in pixels from the top of the picture.
    pub top: i32,
    /// Right edge of the box, in pixels from the left of the picture.
    pub right: i32,
    /// Bottom edge of the box, in pixels from the top of the picture.
    pub bottom: i32,
    /// How sure the detector is, from 0 to 1.
    pub score: f32,
}

impl Face {
    /// Area of the box in square pixels.
    #[must_use]
    pub fn area(&self) -> i32 {
        (self.right - self.left) * (self.bottom - self.top)
    }

    /// The box as fractions of a picture that is `width` by `height` pixels.
    #[must_use]
    pub fn place(&self, width: u16, height: u16) -> Place {
        let (width, height) = (f32::from(width), f32::from(height));
        let fraction = |pixels: i32, of: f32| {
            // Pixel coordinates of a camera picture are far below the 24 bits `f32` holds.
            #[expect(clippy::cast_precision_loss, reason = "coordinates are small")]
            let pixels = pixels as f32;

            pixels / of
        };

        Place {
            x: fraction(self.left, width),
            y: fraction(self.top, height),
            width: fraction(self.right - self.left, width),
            height: fraction(self.bottom - self.top, height),
        }
    }
}

/// Where a face is in the picture, in fractions of the width and height of the picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// Left edge: 0 is the left of the picture, 1 the right.
    pub x: f32,
    /// Top edge: 0 is the top of the picture, 1 the bottom.
    pub y: f32,
    /// Width of the box.
    pub width: f32,
    /// Height of the box.
    pub height: f32,
}

/// The face with the largest box: the one the robot reacts to. Of two equally large boxes
/// the first wins. `None` if there are no faces.
///
/// This differs from the C++ firmware on purpose. Its variable is called `largestBox`, but
/// the comparison it hands to `max_element` is reversed, so it picks the smallest box.
#[must_use]
pub fn largest(faces: &[Face]) -> Option<&Face> {
    faces.iter().reduce(|best, face| {
        if face.area() > best.area() {
            face
        } else {
            best
        }
    })
}
