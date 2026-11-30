//! The settings of the controller in flash: one entry in NVS, the same one the C++
//! firmware uses, so either firmware finds what the other one stored (`Settings` of the
//! C++ firmware).
//!
//! The entry is the only thing this firmware writes to NVS itself. The bond with the
//! robot is in other entries of the same partition, which belong to the Bluetooth stack.

use butterbot_controller::settings::{KEY, NAMESPACE, Settings};
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use esp_idf_svc::sys::EspError;

/// The place of the settings in flash.
pub struct Store(EspNvs<NvsDefault>);

impl Store {
    /// Opens the place of the settings.
    ///
    /// # Errors
    ///
    /// Fails if NVS cannot open the namespace.
    pub fn open(partition: EspDefaultNvsPartition) -> Result<Self, EspError> {
        EspNvs::new(partition, NAMESPACE, true).map(Self)
    }

    /// The stored settings. What is missing, unreadable or unknown is as on a new
    /// controller.
    #[must_use]
    pub fn load(&self) -> Settings {
        // Room for more than this firmware knows, should a later one store more.
        let mut stored = [0; 64];

        match self.0.get_blob(KEY, &mut stored) {
            Ok(Some(stored)) => Settings::decode(stored),
            Ok(None) => Settings::default(),
            Err(error) => {
                log::warn!("settings not read, taking those of a new controller: {error}");
                Settings::default()
            }
        }
    }

    /// Stores the settings.
    ///
    /// # Errors
    ///
    /// Fails if NVS cannot write the entry.
    pub fn save(&mut self, settings: &Settings) -> Result<(), EspError> {
        self.0.set_blob(KEY, &settings.encode())
    }
}
