//! The choice and placement of faces. The placement is that of `FaceDet::detectionProcess`
//! of the C++ firmware; the choice is what that function means to do.

use butterbot_vision::face::{Face, Place, largest};

/// A face with the given box.
fn face(left: i32, top: i32, right: i32, bottom: i32) -> Face {
    Face {
        left,
        top,
        right,
        bottom,
        score: 0.9,
    }
}

#[test]
fn the_largest_box_wins() {
    let faces = [face(0, 0, 10, 10), face(20, 20, 60, 50), face(5, 5, 30, 30)];

    assert_eq!(largest(&faces), Some(&faces[1]));
    assert_eq!(largest(&[]), None);
}

#[test]
fn the_first_of_equal_boxes_wins() {
    let faces = [face(0, 0, 10, 20), face(50, 50, 70, 60)];

    assert_eq!(largest(&faces), Some(&faces[0]));
}

#[test]
fn place_is_in_fractions_of_the_picture() {
    let place = face(32, 16, 96, 80).place(128, 128);

    assert_eq!(
        place,
        Place {
            x: 0.25,
            y: 0.125,
            width: 0.5,
            height: 0.5
        }
    );
}
