//! The module connector on the head of the robot: a thread looks once a second whether a
//! module was plugged in or taken off, and which one.

use crate::light::SharedExpander;
use crate::threads::with_external_stacks;
use butterbot_behaviour::module::{Kind, Pins, TEMP_HUM_I2C_ADDRESS};
use esp_idf_svc::hal::delay::TickType;
use esp_idf_svc::hal::gpio::{Input, PinDriver};
use esp_idf_svc::hal::i2c::I2cDriver;
use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

/// The pins of the I/O expander that belong to the connector and are read: detection (9,
/// 5), address (10 to 15) and the control pins that tell modules apart (8, 7).
const EXPANDER_INPUTS: u16 = 0b1111_1111_1010_0000;

/// How often the thread looks at the connector.
const EVERY: Duration = Duration::from_secs(1);

/// How long the temperature and humidity module has to answer.
const ANSWER_TIMEOUT: Duration = Duration::from_millis(50);

/// Stack of the thread, in bytes.
const STACK_BYTES: usize = 3 * 1024;

/// The I²C bus of the connector, shared by the thread that watches the connector and the
/// robot, which reads the module.
pub type SharedModuleBus = Arc<Mutex<I2cDriver<'static>>>;

/// A module was plugged in or taken off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    /// Which module; `None` for one the robot does not know.
    pub kind: Option<Kind>,
    /// Whether it was plugged in; taken off otherwise.
    pub inserted: bool,
}

/// What the thread needs of the hardware.
pub struct Connector {
    /// The I/O expander with most pins of the connector.
    pub expander: SharedExpander,
    /// The sixth control pin of the connector (GPIO 2).
    pub control_6: PinDriver<'static, Input>,
    /// The I²C bus of the connector.
    pub bus: SharedModuleBus,
}

/// Starts the thread that watches the connector. A module that is plugged in already is
/// reported like one that was just plugged in.
///
/// # Errors
///
/// Fails if the thread cannot be created.
pub fn watch(connector: Connector) -> io::Result<Receiver<Event>> {
    let (events, receiver) = channel();
    let builder = thread::Builder::new()
        .name("modules".into())
        .stack_size(STACK_BYTES);

    with_external_stacks(|| builder.spawn(move || run(&connector, &events)))?;

    Ok(receiver)
}

/// Watches the connector until nobody listens any more.
fn run(connector: &Connector, events: &Sender<Event>) {
    let made_inputs = connector
        .expander
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .make_inputs(EXPANDER_INPUTS);

    if let Err(error) = made_inputs {
        log::error!("cannot watch the module connector: {error:?}");
        return;
    }

    // The module that is plugged in, if any: `Some(None)` is one the robot does not know.
    let mut plugged: Option<Option<Kind>> = None;
    let mut seen = None;

    loop {
        thread::sleep(EVERY);

        let inputs = connector
            .expander
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .read_inputs();
        let Ok(inputs) = inputs else {
            continue;
        };

        let control_6 = connector.control_6.is_high();
        let pins = Pins::read(inputs, control_6);
        let now = (inputs & EXPANDER_INPUTS, control_6);

        if seen != Some(now) {
            log::info!(
                "connector: expander {:#018b}, sixth control pin {control_6}: {pins:?}",
                now.0
            );
            seen = Some(now);
        }
        let event = match (plugged, pins.inserted) {
            (Some(kind), false) => {
                plugged = None;
                Event {
                    kind,
                    inserted: false,
                }
            }
            (None, true) => {
                let answers = pins.may_be_temp_hum() && temp_hum_answers(&connector.bus);
                let kind = pins.kind(answers);

                log::info!(
                    "module {kind:?}: address {}, sub-address {}",
                    pins.address,
                    pins.sub_address
                );
                plugged = Some(kind);
                Event {
                    kind,
                    inserted: true,
                }
            }
            _ => continue,
        };

        if events.send(event).is_err() {
            return;
        }
    }
}

/// Whether something answers at the address of the temperature and humidity module.
fn temp_hum_answers(bus: &SharedModuleBus) -> bool {
    let mut bus = bus.lock().unwrap_or_else(PoisonError::into_inner);

    bus.write(
        TEMP_HUM_I2C_ADDRESS,
        &[],
        TickType::from(ANSWER_TIMEOUT).ticks(),
    )
    .is_ok()
}
