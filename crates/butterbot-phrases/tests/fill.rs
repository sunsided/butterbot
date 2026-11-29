//! Filling the gaps of a wording, as `snprintf` does in the C++ firmware.

use butterbot_phrases::fill;

#[test]
fn gaps_are_filled_in_order() {
    assert_eq!(fill("The time is %s", &[&"9:05 AM"]), "The time is 9:05 AM");
    assert_eq!(
        fill("A %s and a %s.", &[&"Mug", &"Plant"]),
        "A Mug and a Plant."
    );
    assert_eq!(
        fill("It is %s with %d percent humidity.", &[&"21", &40]),
        "It is 21 with 40 percent humidity."
    );
}

#[test]
fn the_same_value_can_fill_two_gaps() {
    assert_eq!(
        fill("%s. Definitely a %s.", &[&"Lamp", &"Lamp"]),
        "Lamp. Definitely a Lamp."
    );
}

#[test]
fn a_wording_without_gaps_stays_as_it_is() {
    assert_eq!(fill("Nothing here", &[&"unused"]), "Nothing here");
    assert_eq!(fill("100% sure", &[]), "100% sure");
}

#[test]
fn a_gap_without_a_value_stays_empty() {
    assert_eq!(fill("A %s and a %s.", &[&"Mug"]), "A Mug and a .");
}
