//! The settings of the robot in flash: one blob in the non-volatile storage, under the
//! same names as in the C++ firmware, so that either firmware finds what the other
//! stored.

use butterbot_behaviour::settings::Settings;
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use esp_idf_svc::sys::EspError;

/// The namespace of the settings in the storage.
const NAMESPACE: &str = "Butterbot";

/// The name of the blob with the settings.
const BLOB: &str = "Settings";

/// The settings, and where they are stored.
pub struct Store {
    /// The namespace of the settings in the storage.
    storage: EspNvs<NvsDefault>,
    /// The settings as they are stored.
    settings: Settings,
}

impl Store {
    /// Opens the storage and reads the settings. Without stored settings, or with ones
    /// of another size than expected, the robot starts with the defaults.
    ///
    /// # Errors
    ///
    /// Fails if the storage cannot be opened.
    pub fn open(partition: EspDefaultNvsPartition) -> Result<Self, EspError> {
        let storage = EspNvs::new(partition, NAMESPACE, true)?;
        // Room for more than the settings, so that a longer blob is noticed.
        let mut buffer = [0; 4 * Settings::LEN];
        let settings = match storage.get_blob(BLOB, &mut buffer) {
            Ok(Some(stored)) if stored.len() <= Settings::LEN => {
                log::info!("settings: {} bytes stored", stored.len());
                Settings::decode(stored)
            }
            Ok(None) => {
                log::info!("settings: none stored, using the defaults");
                Settings::default()
            }
            other => {
                log::warn!(
                    "settings: not readable ({:?}), using the defaults",
                    other.err()
                );
                Settings::default()
            }
        };

        log::info!("settings: {settings:?}");

        Ok(Self { storage, settings })
    }

    /// The settings.
    #[must_use]
    pub fn get(&self) -> Settings {
        self.settings
    }

    /// Changes the settings and stores them, if they are different afterwards. If they
    /// cannot be stored, the change holds until the robot restarts.
    pub fn update(&mut self, change: impl FnOnce(&mut Settings)) {
        let before = self.settings;

        change(&mut self.settings);

        if self.settings == before {
            return;
        }

        match self.storage.set_blob(BLOB, &self.settings.encode()) {
            Ok(()) => log::info!("settings stored: {:?}", self.settings),
            Err(error) => log::error!("cannot store the settings: {error}"),
        }
    }
}
