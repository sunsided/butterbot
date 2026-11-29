//! Measurements for sizing stacks and memory during bring-up.

use esp_idf_svc::sys;

/// The smallest amount of free stack the calling thread has had so far, in bytes.
#[must_use]
pub fn unused_stack() -> u32 {
    // SAFETY: a null handle asks about the calling task, which exists.
    unsafe { sys::uxTaskGetStackHighWaterMark(core::ptr::null_mut()) }
}

/// Free external RAM (PSRAM), in bytes.
#[must_use]
pub fn free_external_ram() -> usize {
    // SAFETY: plain query of the heap bookkeeping.
    unsafe { sys::heap_caps_get_free_size(sys::MALLOC_CAP_SPIRAM) }
}

/// Free internal RAM, in bytes.
#[must_use]
pub fn free_internal_ram() -> usize {
    // SAFETY: plain query of the heap bookkeeping.
    unsafe { sys::heap_caps_get_free_size(sys::MALLOC_CAP_INTERNAL) }
}
