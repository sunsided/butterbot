//! The infrared module, after `IRSignalProc`, `IRStorage` and `IRTrainRoutine` of the
//! C++ firmware.

use butterbot_behaviour::infrared::{
    Command, ENCODED_LEN, RAW_MAX_SYMBOLS, RawFrame, Signal, Symbol, process, too_similar,
};

/// The on and off time of one carrier cycle at about 38 kHz, in microseconds.
const CYCLE: (u16, u16) = (9, 17);

/// A frame as the receiver delivers it: the marks as carrier cycles. The marks and
/// spaces are in microseconds; the last space is left out, as the end of a frame cuts it.
fn raw(envelope: &[(u16, u16)], done_at_us: i64) -> RawFrame {
    let mut symbols = Vec::new();

    for (place, &(mark, space)) in envelope.iter().enumerate() {
        let cycles = mark / (CYCLE.0 + CYCLE.1);
        let last = place + 1 == envelope.len();

        for cycle in 0..cycles {
            let second_us = match (cycle + 1 == cycles, last) {
                (false, _) => CYCLE.1,
                (true, false) => space,
                (true, true) => 0,
            };

            symbols.push(Symbol {
                first_us: CYCLE.0,
                second_us,
            });
        }
    }

    RawFrame {
        symbols,
        done_at_us,
    }
}

/// A command in the NEC protocol: header, 32 bits, closing mark.
fn nec_command() -> Vec<(u16, u16)> {
    let bits = 0x20DF_10EF_u32;
    let mut envelope = vec![(9_000, 4_500)];

    envelope.extend((0..32).map(|bit| {
        (
            560,
            if bits >> (31 - bit) & 1 == 1 {
                1_690
            } else {
                560
            },
        )
    }));
    envelope.push((560, 0));

    envelope
}

#[test]
fn a_command_with_repeat_stubs_is_sent_once() {
    let stub = [(9_000, 2_250), (560, 0)];
    // Frames 108 ms apart; each is reported 10 ms after its end.
    let capture = [
        raw(&nec_command(), 67_500 + 10_000),
        raw(&stub, 108_000 + 11_810 + 10_000),
        raw(&stub, 216_000 + 11_810 + 10_000),
        raw(&stub, 324_000 + 11_810 + 10_000),
    ];
    let signal = process(&capture).expect("a signal");

    assert_eq!(signal.frame.len(), 34);
    assert_eq!(signal.send_count, 1);
    // The header: 346 cycles of 26 us, less the last off time.
    assert_eq!(
        signal.frame[0],
        Symbol {
            first_us: 8_979,
            second_us: 4_500
        }
    );
    assert_eq!(signal.frame[33].second_us, 0);
    // Every short mark is the same after snapping, and so is every long space.
    assert!(
        signal.frame[1..]
            .iter()
            .all(|symbol| symbol.first_us == signal.frame[1].first_us)
    );
    assert_eq!(signal.carrier_hz, 38_461);
    assert_eq!(signal.carrier_duty_percent, 34);
    assert!(
        (100_000..116_000).contains(&signal.period_us),
        "{}",
        signal.period_us
    );
}

#[test]
fn a_command_that_repeats_unchanged_is_sent_as_a_burst() {
    // Twelve bits in the style of Sony's protocol.
    let mut command = vec![(2_400, 600)];

    command.extend((0..12).map(|bit| (if bit % 3 == 0 { 1_200 } else { 600 }, 600)));

    let capture = [
        raw(&command, 30_000),
        raw(&command, 75_000),
        raw(&command, 120_000),
    ];
    let signal = process(&capture).expect("a signal");

    assert_eq!(signal.frame.len(), 13);
    assert_eq!(signal.send_count, 5);
    assert_eq!(signal.period_us, 45_000);
}

#[test]
fn a_single_frame_is_sent_once() {
    let signal = process(&[raw(&nec_command(), 0)]).expect("a signal");

    assert_eq!(signal.send_count, 1);
    assert_eq!(signal.period_us, 0);
}

#[test]
fn noise_is_no_signal() {
    let stub = [(9_000, 2_250), (560, 0)];

    assert_eq!(process(&[]), None);
    // A lone repeat stub: the button was held too early.
    assert_eq!(process(&[raw(&stub, 0), raw(&stub, 108_000)]), None);
    // A frame that filled the buffer was cut off.
    let full = RawFrame {
        symbols: vec![
            Symbol {
                first_us: 9,
                second_us: 17
            };
            RAW_MAX_SYMBOLS
        ],
        done_at_us: 0,
    };

    assert_eq!(process(&[full]), None);
    // Marks too short for any protocol.
    assert_eq!(process(&[raw(&[(104, 600); 12], 0)]), None);
}

#[test]
fn a_command_is_stored_as_the_cpp_firmware_stores_it() {
    let command = Command {
        name: "TkN nN Tf LfVcqcN".to_owned(),
        signal: Signal {
            frame: vec![
                Symbol {
                    first_us: 9_000,
                    second_us: 4_500,
                },
                Symbol {
                    first_us: 560,
                    second_us: 0,
                },
            ],
            send_count: 5,
            period_us: 45_000,
            carrier_hz: 38_000,
            carrier_duty_percent: 33,
        },
    };
    let bytes = command.encode();

    assert_eq!(ENCODED_LEN, 592);
    assert_eq!(&bytes[..3], b"TkN");
    assert_eq!(bytes[17], 0);
    // The first symbol: 9000 at level 1, then 4500 at level 0.
    assert_eq!(bytes[64..68], [0x28, 0xA3, 0x94, 0x11]);
    assert_eq!(bytes[576..578], [2, 0]);
    assert_eq!(bytes[578], 5);
    assert_eq!(bytes[580..584], 45_000_u32.to_le_bytes());
    assert_eq!(bytes[584..588], 38_000_u32.to_le_bytes());
    assert_eq!(bytes[588], 33);
    assert_eq!(Command::decode(&bytes), Some(command));
}

#[test]
fn a_damaged_command_is_not_read() {
    let mut bytes = [0; ENCODED_LEN];

    // No symbols.
    assert_eq!(Command::decode(&bytes), None);
    // More symbols than fit.
    bytes[576..578].copy_from_slice(&129_u16.to_le_bytes());
    assert_eq!(Command::decode(&bytes), None);
    assert_eq!(Command::decode(&bytes[1..]), None);
}

#[test]
fn names_that_sound_alike_are_refused() {
    assert!(too_similar("TkN nN Tf LfVcqcN", "TkN nN Tf LfVcqcN"));
    // One of seventeen differs.
    assert!(too_similar("TkN nN Tf LfVcqcN", "TkN nN Tf LfVcqcM"));
    assert!(!too_similar("TkN nN Tf LfVcqcN", "VnLYoM cP"));
    assert!(!too_similar("", ""));
}
