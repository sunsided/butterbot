//! Phase 4: the links to the controller and the phone, without anything carried out.
//!
//! Advertises like the stock firmware and logs what a connected controller sends. To the
//! Android app it answers as far as the app needs to stay connected, and logs what kind of
//! lines arrive. The motors stay off.

use butterbot_firmware::diagnostics::free_internal_ram;
use butterbot_firmware::link::{Channel, Event, Link};
use butterbot_phone::{Framer, Message, PROTOCOL_VERSION, Request};
use esp_idf_svc::bt::BtDriver;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys;
use std::error::Error;
use std::sync::Arc;

/// The conversation with the Android app.
struct Phone {
    /// Cuts the received bytes into lines.
    framer: Framer,
    /// Whether the app introduced itself with the right protocol version.
    greeted: bool,
}

impl Phone {
    /// Takes in bytes of the app and answers its lines.
    fn receive(&mut self, link: &Link, bytes: &[u8]) {
        self.framer.push(bytes);

        while let Some(line) = self.framer.next_line() {
            match Message::parse(&line) {
                Some(Message::Hello { version }) => {
                    log::info!("app says hello with protocol version {version}");
                    send(link, Request::Version);

                    if version == PROTOCOL_VERSION {
                        self.greeted = true;
                        send(link, Request::Time);
                        send(link, Request::NotificationList);
                    }
                }
                Some(message) if self.greeted => log::info!("app: {}", describe(&message)),
                Some(_) => log::warn!("app sent a line before its hello"),
                None => log::warn!(
                    "app sent a line of {} bytes that is not understood",
                    line.len()
                ),
            }
        }
    }

    /// Forgets the conversation, for when the app is gone.
    fn reset(&mut self) {
        self.framer.clear();
        self.greeted = false;
    }
}

/// Sends a line to the app.
fn send(link: &Link, request: Request) {
    if let Err(error) = link.send_to_phone(request.line().as_bytes()) {
        log::error!("cannot send {request:?} to the app: {error}");
    }
}

/// What a line of the app is about, without its text: notifications are private.
fn describe(message: &Message) -> String {
    match message {
        Message::Hello { .. } => "hello".into(),
        Message::Time {
            timestamp,
            offset_minutes,
        } => {
            format!("time {timestamp}, {offset_minutes} minutes from UTC")
        }
        Message::NotificationAdded(notification) => format!(
            "new notification {} ({:?}), title of {} and text of {} bytes",
            notification.id,
            notification.category,
            notification.title.len(),
            notification.message.len()
        ),
        Message::NotificationModified(notification) => {
            format!("notification {} changed", notification.id)
        }
        Message::NotificationRemoved(id) => format!("notification {id} removed"),
        Message::CallStopped(id) => format!("call {id} stopped ringing"),
        Message::FindPhoneStopped => "phone stopped ringing".into(),
        Message::MediaState(state) => format!("media {state:?}"),
        Message::MediaInfo(info) => format!("media info, title of {} bytes", info.title.len()),
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;

    // Never `take()`: it erases the partition when it is full or has a newer format, and
    // the partition holds the bonds and settings of the stock firmware.
    let nvs = EspDefaultNvsPartition::take_with(false)?;
    let driver = Arc::new(BtDriver::new(peripherals.modem, Some(nvs))?);
    let (link, events) = Link::start(driver)?;

    let bonds: Vec<String> = Link::bonds().iter().map(ToString::to_string).collect();
    log::info!(
        "bonded with {bonds:?}; {} bytes of internal RAM free",
        free_internal_ram()
    );

    let mut phone = Phone {
        framer: Framer::new(),
        greeted: false,
    };

    for event in events {
        match event {
            Event::PhoneData(bytes) => phone.receive(&link, &bytes),
            Event::Disconnected(Channel::Phone) => {
                log::info!("{event:?}");
                phone.reset();
            }
            _ => log::info!("{event:?}"),
        }
    }

    Ok(())
}
