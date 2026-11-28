//! The motor check: proves the motors run and that the base board stops them by itself.
//!
//! ```mermaid
//! stateDiagram-v2
//!     Idle --> DeadMan: start
//!     DeadMan --> Pause: 1.5 s, one command only
//!     Pause --> KeepAlive: 1 s
//!     KeepAlive --> Idle: 1.5 s, command every 250 ms
//! ```
//!
//! The dead-man step comes first: the wheels must stop about half a second after the single
//! command. Only then does the keep-alive step run them for its full time. Every step ends
//! with an explicit stop.

use butterbot_base_board::{BaseBoard, Error, MOTOR_KEEP_ALIVE_MS};
use embedded_hal::i2c::I2c;
use std::time::{Duration, Instant};

/// Motor speed of the check. The C++ firmware goes up to 100.
const SPEED: i8 = 30;

/// Length of the two steps in which the motors are commanded.
const RUN: Duration = Duration::from_millis(1500);

/// Rest between the two steps.
const PAUSE: Duration = Duration::from_secs(1);

/// Interval of the repeated motor command.
const KEEP_ALIVE: Duration = Duration::from_millis(MOTOR_KEEP_ALIVE_MS as u64);

/// Where the check is.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Step {
    /// Not running.
    Idle,
    /// Asked to start; the first command is not sent yet.
    Start,
    /// One command was sent and is not repeated.
    DeadMan {
        /// When the step ends.
        until: Instant,
    },
    /// Motors stopped between the two steps.
    Pause {
        /// When the step ends.
        until: Instant,
    },
    /// The command is repeated.
    KeepAlive {
        /// When the step ends.
        until: Instant,
        /// When the command is due again.
        next: Instant,
    },
}

/// The motor check as a state machine, advanced from the main loop.
pub struct MotorCheck {
    /// The current step.
    step: Step,
}

impl MotorCheck {
    /// Creates the check, not running.
    pub const fn new() -> Self {
        Self { step: Step::Idle }
    }

    /// Starts the check, unless it runs already.
    pub fn start(&mut self) {
        if self.step == Step::Idle {
            self.step = Step::Start;
        }
    }

    /// Advances the check.
    ///
    /// # Errors
    ///
    /// Fails if a command to the base board fails. The check then ends; without commands the
    /// base board stops the motors by itself.
    pub fn tick<I: I2c>(
        &mut self,
        base: &mut BaseBoard<I>,
        now: Instant,
    ) -> Result<(), Error<I::Error>> {
        let next = self.advance(base, now);

        if next.is_err() {
            self.step = Step::Idle;
        }

        next.map(|step| self.step = step)
    }

    /// Does what is due in the current step and returns the step to continue with.
    fn advance<I: I2c>(
        &self,
        base: &mut BaseBoard<I>,
        now: Instant,
    ) -> Result<Step, Error<I::Error>> {
        match self.step {
            Step::Start => {
                log::info!(
                    "motor check 1/2: one command, wheels must stop by themselves after 0.5 s"
                );
                base.set_motors(SPEED, SPEED)?;
                Ok(Step::DeadMan { until: now + RUN })
            }
            Step::DeadMan { until } if now >= until => {
                base.set_motors(0, 0)?;
                Ok(Step::Pause { until: now + PAUSE })
            }
            Step::Pause { until } if now >= until => {
                log::info!("motor check 2/2: command repeated, wheels must run for 1.5 s");
                base.set_motors(SPEED, SPEED)?;
                Ok(Step::KeepAlive {
                    until: now + RUN,
                    next: now + KEEP_ALIVE,
                })
            }
            Step::KeepAlive { until, .. } if now >= until => {
                base.set_motors(0, 0)?;
                log::info!("motor check done");
                Ok(Step::Idle)
            }
            Step::KeepAlive { until, next } if now >= next => {
                base.set_motors(SPEED, SPEED)?;
                Ok(Step::KeepAlive {
                    until,
                    next: now + KEEP_ALIVE,
                })
            }
            step => Ok(step),
        }
    }
}
