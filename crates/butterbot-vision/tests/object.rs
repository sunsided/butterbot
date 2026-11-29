//! The input and the decision of object detection, compared with the C++ firmware. The
//! fixtures come from `fixtures/object.cpp`.

use butterbot_vision::object::{Class, INPUT_LEN, PICTURE_LEN, fill_input, named};

/// The input the C++ firmware makes of the test picture.
const CROP: &[u8] = include_bytes!("fixtures/crop.bin");

/// The number of classes the C++ firmware names for every pair of best and second score.
const RULE: &[u8] = include_bytes!("fixtures/rule.bin");

#[test]
fn input_matches_the_original() {
    // The same picture as in `object.cpp`: byte i is i * 197 + 13, cut to eight bits.
    let picture: Vec<u8> = (0..PICTURE_LEN)
        .map(|i| (i * 197 + 13).to_le_bytes()[0])
        .collect();
    let mut input = vec![0; INPUT_LEN];

    assert!(fill_input(&picture, &mut input));
    assert_eq!(input, CROP);
}

#[test]
fn input_of_the_wrong_size_is_refused() {
    let mut input = vec![7; INPUT_LEN];

    assert!(!fill_input(&[0; 10], &mut input));
    assert!(!fill_input(&vec![0; PICTURE_LEN], &mut input[1..]));
    assert!(input.iter().all(|&byte| byte == 7));
}

#[test]
fn decision_matches_the_original_for_every_pair_of_scores() {
    let mut expected = RULE.iter();

    for best in 0..=255_u8 {
        for second in 0..=best {
            // Mug is best, Lamp second, the rest score nothing.
            let mut scores = [0; 10];
            scores[Class::Mug as usize] = best;
            scores[Class::Lamp as usize] = second;

            let named = named(&scores);
            let count = usize::from(*expected.next().unwrap());

            assert_eq!(named.len(), count, "best {best}, second {second}");

            // With equal scores the earlier class, Lamp, leads; covered by the test below.
            if best > second {
                assert_eq!(named, [Class::Mug, Class::Lamp][..count]);
            }
        }
    }

    assert!(expected.next().is_none());
}

#[test]
fn equal_scores_keep_the_order_of_the_classes() {
    let mut scores = [0; 10];
    scores[Class::Mug as usize] = 200;
    scores[Class::Lamp as usize] = 200;

    assert_eq!(named(&scores), [Class::Lamp, Class::Mug]);
    assert_eq!(named(&[0; 3]), []);
}
