//! Switching the robot off.

use esp_idf_svc::sys;
use std::thread;
use std::time::Duration;

/// GPIO of the power latch. The bootloader leaves it as an input; low as an output cuts the
/// power. Nothing else in this firmware may touch the pin.
const POWER_LATCH_GPIO: i32 = 4;

/// Switches the robot off and never returns.
///
/// Waits until the button is released, as the C++ firmware does: the button itself keeps
/// the power on while it is held.
pub fn off(mut pressed: impl FnMut() -> bool) -> ! {
    log::info!("power off, release the button");

    while pressed() {
        thread::sleep(Duration::from_millis(10));
    }

    // SAFETY: plain GPIO calls on a pin no driver owns. Level first, then direction, so the
    // pin never drives high.
    unsafe {
        sys::gpio_set_level(POWER_LATCH_GPIO, 0);
        sys::gpio_set_direction(POWER_LATCH_GPIO, sys::gpio_mode_t_GPIO_MODE_OUTPUT);
    }

    // On USB power the robot may stay on; there is nothing left to do either way.
    loop {
        thread::sleep(Duration::from_mins(1));
    }
}
