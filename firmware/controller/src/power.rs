//! Switching the controller off: it sleeps so deeply that only its power switch wakes it.

use crate::lights::{Light, Lights};
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::sys;

/// Dims the display, switches all lights off and sleeps for good, as
/// `ShutdownService::shutdown` of the C++ firmware does.
pub fn shutdown(lights: &mut Lights) -> ! {
    for step in (0..=100_u8).rev() {
        let _ = lights.set(Light::Backlight, f32::from(step) / 100.0);
        FreeRtos::delay_ms(1);
    }

    for (light, gpio) in Light::ALL.into_iter().zip(Lights::GPIOS) {
        let _ = lights.set(light, 0.0);
        hold(gpio, light == Light::Backlight);
    }

    // SAFETY: plain calls into ESP-IDF without pointers; the last one does not return.
    unsafe {
        sys::gpio_deep_sleep_hold_en();
        sys::esp_sleep_disable_wakeup_source(sys::esp_sleep_source_t_ESP_SLEEP_WAKEUP_ALL);
        sys::esp_deep_sleep_start();
    }
}

/// Takes a pin away from its light, sets its level and keeps it there during sleep.
fn hold(gpio: i32, high: bool) {
    // SAFETY: plain calls into ESP-IDF without pointers, with the number of a pin that the
    // lights of this board use.
    unsafe {
        sys::gpio_reset_pin(gpio);
        sys::gpio_set_direction(gpio, sys::gpio_mode_t_GPIO_MODE_OUTPUT);
        sys::gpio_set_level(gpio, u32::from(high));
        sys::gpio_hold_en(gpio);
    }
}
