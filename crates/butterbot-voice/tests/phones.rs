//! Checks the phones the synthesizer gets for phonemes of the recognizer.

use butterbot_voice::activations::ACTIVATIONS;
use butterbot_voice::phones::{phone, spoken};

#[test]
fn a_phrase_becomes_phones_between_pauses() {
    assert_eq!(spoken("LgST"), "pau l ih s t pau");
    assert_eq!(spoken("STnP DaNSgl"), "pau s t aa p d ae n s ih ng pau");
}

#[test]
fn what_is_no_phoneme_is_left_out() {
    assert_eq!(spoken(""), "pau pau");
    assert_eq!(spoken("K?1 T"), "pau k t pau");
}

#[test]
fn every_symbol_of_the_commands_has_a_phone() {
    for activation in ACTIVATIONS {
        let symbols = activation.phonemes.chars().filter(|&symbol| symbol != ' ');

        for symbol in symbols {
            assert!(phone(symbol).is_some(), "no phone for {symbol:?}");
        }
    }
}
