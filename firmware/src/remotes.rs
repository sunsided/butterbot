//! The learned remote-control commands in flash: one blob per command in the
//! non-volatile storage, under the same names as in the C++ firmware, so that either
//! firmware finds what the other stored.

use butterbot_behaviour::infrared::{Command, ENCODED_LEN, MAX_COMMANDS};
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use esp_idf_svc::sys::EspError;

/// The namespace of the commands in the storage.
const NAMESPACE: &str = "BB_IR";

/// The name of the blob in a slot.
fn key(slot: usize) -> String {
    format!("c{slot}")
}

/// A command with what the robot needs around it.
struct Stored {
    /// The slot in the storage. Slots never move, so a failed write can lose one command
    /// but never mix two.
    slot: usize,
    /// The command.
    command: Command,
    /// The name of the command, kept for the life of the program because the speech
    /// recognizer wants it so.
    name: &'static str,
}

/// The learned commands, and where they are stored.
pub struct Remotes {
    /// The namespace of the commands in the storage.
    storage: EspNvs<NvsDefault>,
    /// The commands, in the order of their slots after a start and of learning after it.
    commands: Vec<Stored>,
}

impl Remotes {
    /// Opens the storage and reads the commands. A slot that cannot be read is left
    /// alone and counts as free.
    ///
    /// # Errors
    ///
    /// Fails if the storage cannot be opened.
    pub fn open(partition: EspDefaultNvsPartition) -> Result<Self, EspError> {
        // shortcut: the layouts from before the release of the C++ firmware (a blob
        // "commands", a key "cnt") are not cleaned up; do it if such a robot shows up.
        let storage = EspNvs::new(partition, NAMESPACE, true)?;
        let mut buffer = vec![0; ENCODED_LEN + 1];
        let mut commands = Vec::new();

        for slot in 0..MAX_COMMANDS {
            match storage.get_blob(&key(slot), &mut buffer) {
                Ok(Some(bytes)) => match Command::decode(bytes) {
                    Some(command) => commands.push(Stored::new(slot, command)),
                    None => log::warn!("remote command {slot}: not understood, ignored"),
                },
                Ok(None) => {}
                Err(error) => log::warn!("remote command {slot}: not readable: {error}"),
            }
        }

        log::info!("remote commands: {} stored", commands.len());

        Ok(Self { storage, commands })
    }

    /// The names of the commands, as phonemes.
    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.commands.iter().map(|stored| stored.name)
    }

    /// The command at `index` of [`Self::names`].
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&Command> {
        self.commands.get(index).map(|stored| &stored.command)
    }

    /// Whether there is no room for another command.
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.commands.len() >= MAX_COMMANDS
    }

    /// Stores a new command. Returns whether it is stored.
    pub fn add(&mut self, command: Command) -> bool {
        let free =
            (0..MAX_COMMANDS).find(|slot| self.commands.iter().all(|stored| stored.slot != *slot));
        let Some(slot) = free else {
            return false;
        };

        if let Err(error) = self.storage.set_blob(&key(slot), &command.encode()) {
            log::error!("cannot store the remote command: {error}");
            return false;
        }

        log::info!("remote command stored in slot {slot}: {:?}", command.name);
        self.commands.push(Stored::new(slot, command));

        true
    }

    /// Forgets the command at `index` of [`Self::names`]. Returns whether it is gone.
    pub fn remove(&mut self, index: usize) -> bool {
        let Some(stored) = self.commands.get(index) else {
            return false;
        };

        if let Err(error) = self.storage.remove(&key(stored.slot)) {
            log::error!("cannot forget the remote command: {error}");
            return false;
        }

        self.commands.remove(index);

        true
    }

    /// Forgets all commands, also what lies in slots that could not be read.
    pub fn clear(&mut self) {
        for slot in 0..MAX_COMMANDS {
            if let Err(error) = self.storage.remove(&key(slot)) {
                log::error!("cannot forget remote command {slot}: {error}");
            }
        }

        self.commands.clear();
    }
}

impl Stored {
    /// A stored command. Its name is never freed: there are ten slots, and a name is
    /// only made when a command is read at the start or learned.
    fn new(slot: usize, command: Command) -> Self {
        let name = Box::leak(command.name.clone().into_boxed_str());

        Self {
            slot,
            command,
            name,
        }
    }
}
