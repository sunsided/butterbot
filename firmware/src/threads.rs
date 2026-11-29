//! Where the stacks of threads live.
//!
//! Internal RAM is scarce on the robot (Bluetooth, Wi-Fi and the speech models need it),
//! external RAM is plenty. A thread can have its stack in external RAM unless it writes to
//! the flash or maps a part of it, which makes external RAM unreachable for a moment
//! (ESP-IDF stops with an assertion then), or serves time-critical hardware: the C++ firmware keeps the stack of audio internal, and a camera stream with
//! an external stack is known to lose data.

use esp_idf_svc::hal::task::thread::{MallocCap, ThreadSpawnConfiguration};

/// Runs `spawn`, in which the calling thread creates threads, so that their stacks come
/// from external RAM. Threads the calling thread creates afterwards are not affected, and
/// neither are threads that the new threads create.
///
/// If the setting cannot be changed, the stacks come from internal RAM as usual.
pub fn with_external_stacks<T>(spawn: impl FnOnce() -> T) -> T {
    let before = ThreadSpawnConfiguration::get();
    let external = ThreadSpawnConfiguration {
        stack_alloc_caps: MallocCap::Spiram | MallocCap::Cap8bit,
        ..ThreadSpawnConfiguration::default()
    };

    if let Err(error) = external.set() {
        log::warn!("stacks stay in internal RAM: {error}");
    }

    let spawned = spawn();

    if let Err(error) = before.unwrap_or_default().set() {
        log::warn!("cannot put stacks back into internal RAM: {error}");
    }

    spawned
}
