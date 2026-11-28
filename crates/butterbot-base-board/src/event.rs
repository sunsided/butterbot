//! Events of the base board and the values they carry.

/// The state of the charger.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ChargingState {
    /// No charger is connected.
    Unplugged,
    /// The battery is charging.
    Charging,
    /// A charger is connected and the battery is full.
    Full,
}

impl ChargingState {
    /// Decodes the value of the charge state register.
    pub(crate) const fn from_wire(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Unplugged),
            1 => Some(Self::Charging),
            2 => Some(Self::Full),
            _ => None,
        }
    }
}

/// The proximity sensors of the base board.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ProximitySensor {
    /// Looks ahead, for obstacles.
    Front,
    /// Looks down, for the edge of a table.
    Bottom,
}

impl ProximitySensor {
    /// Decodes a sensor from its byte on the wire.
    const fn from_wire(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Front),
            1 => Some(Self::Bottom),
            _ => None,
        }
    }
}

/// What a proximity sensor sees.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ProximityState {
    /// The base board has no baseline for the sensor yet.
    Unknown,
    /// Something is in front of the sensor.
    Covered,
    /// Nothing is in front of the sensor.
    Uncovered,
}

impl ProximityState {
    /// Decodes a state from its byte on the wire.
    const fn from_wire(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Unknown),
            1 => Some(Self::Covered),
            2 => Some(Self::Uncovered),
            _ => None,
        }
    }
}

/// Something that happened on the base board.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Event {
    /// The answer to a requested proximity reading.
    ProximityReading {
        /// What the front sensor sees.
        front: ProximityState,
        /// What the bottom sensor sees.
        bottom: ProximityState,
    },
    /// A sensor crossed its threshold while the base board was scanning.
    ProximityChange {
        /// The sensor that changed.
        sensor: ProximitySensor,
        /// `true` if the sensor is covered now.
        covered: bool,
    },
    /// The charger was connected or removed, or the battery became full.
    ChargeStateChanged(ChargingState),
    /// An event this driver cannot decode, with its bytes as received.
    Unknown([u8; Event::WIRE_LEN]),
}

impl Event {
    /// Size of one event on the wire, in bytes: the type, then two bytes of data.
    pub const WIRE_LEN: usize = 3;

    /// Decodes one event. Bytes that match no known event become [`Event::Unknown`].
    #[must_use]
    pub const fn from_wire(raw: [u8; Self::WIRE_LEN]) -> Self {
        let decoded = match raw[0] {
            0 => Self::proximity_reading(raw[1], raw[2]),
            1 => Self::proximity_change(raw[1], raw[2]),
            2 => Self::charge_state_changed(raw[1]),
            _ => None,
        };

        match decoded {
            Some(event) => event,
            None => Self::Unknown(raw),
        }
    }

    /// Decodes the data of a proximity reading.
    const fn proximity_reading(front: u8, bottom: u8) -> Option<Self> {
        match (
            ProximityState::from_wire(front),
            ProximityState::from_wire(bottom),
        ) {
            (Some(front), Some(bottom)) => Some(Self::ProximityReading { front, bottom }),
            _ => None,
        }
    }

    /// Decodes the data of a proximity change.
    const fn proximity_change(sensor: u8, covered: u8) -> Option<Self> {
        match (ProximitySensor::from_wire(sensor), covered) {
            (Some(sensor), 0 | 1) => Some(Self::ProximityChange {
                sensor,
                covered: covered == 1,
            }),
            _ => None,
        }
    }

    /// Decodes the data of a charge state change.
    const fn charge_state_changed(state: u8) -> Option<Self> {
        match ChargingState::from_wire(state) {
            Some(state) => Some(Self::ChargeStateChanged(state)),
            None => None,
        }
    }
}
