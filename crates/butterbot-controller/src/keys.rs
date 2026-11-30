//! The joystick as four keys, for lists and settings: `JoystickInputLVGL` of the C++
//! firmware together with the key repeat of LVGL.

use butterbot_protocol::Drive;

/// How far the joystick has to be pushed to count as a key, of 100.
const PUSHED: i8 = 40;

/// How long the joystick has to be held before its key repeats, in ms: the long press of
/// the C++ firmware and one repeat.
const REPEAT_AFTER_MS: u32 = 450;

/// How fast the key repeats while the joystick is held, in ms.
const REPEAT_EVERY_MS: u32 = 100;

/// A direction of the joystick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Forward.
    Up,
    /// Backward.
    Down,
    /// To the left.
    Left,
    /// To the right.
    Right,
}

/// Turns positions of the joystick into key presses: one when it is pushed, and more
/// while it is held.
#[derive(Debug, Clone, Default)]
pub struct Keys {
    /// The key that is held, and when it presses again, in ms.
    held: Option<(Key, u32)>,
}

impl Keys {
    /// Takes the position of the joystick at the time `now_ms`. Returns a key if one was
    /// pressed just now or repeats now. Sideways wins over forward and backward.
    pub fn read(&mut self, position: Drive, now_ms: u32) -> Option<Key> {
        let key = match position {
            Drive { x, .. } if x >= PUSHED => Key::Right,
            Drive { x, .. } if x <= -PUSHED => Key::Left,
            Drive { y, .. } if y >= PUSHED => Key::Up,
            Drive { y, .. } if y <= -PUSHED => Key::Down,
            _ => {
                self.held = None;
                return None;
            }
        };
        let wait_ms = match self.held {
            Some((held, next_ms)) if held == key => {
                // Half a turn of the clock ahead is "not yet".
                if now_ms.wrapping_sub(next_ms) > u32::MAX / 2 {
                    return None;
                }

                REPEAT_EVERY_MS
            }
            _ => REPEAT_AFTER_MS,
        };

        self.held = Some((key, now_ms.wrapping_add(wait_ms)));

        Some(key)
    }
}
