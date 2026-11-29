//! The queueing rules of the playback service.

use butterbot_audio::playlist::Playlist;

#[test]
fn sounds_come_out_in_order() {
    let mut playlist = Playlist::new();
    playlist.play(["a", "b"]);
    playlist.enqueue(["c"]);

    let order: Vec<_> = std::iter::from_fn(|| playlist.take_next())
        .map(|(sound, _)| sound)
        .collect();

    assert_eq!(order, ["a", "b", "c"]);
}

#[test]
fn play_drops_the_queue_and_makes_the_current_sound_obsolete() {
    let mut playlist = Playlist::new();
    playlist.play(["a", "b"]);
    let (_, generation) = playlist.take_next().unwrap();

    playlist.play(["c"]);

    assert_ne!(playlist.generation(), generation);
    assert_eq!(playlist.take_next().map(|(sound, _)| sound), Some("c"));
    assert_eq!(playlist.take_next(), None);
}

#[test]
fn enqueue_keeps_the_current_sound() {
    let mut playlist = Playlist::new();
    playlist.play(["a"]);
    let (_, generation) = playlist.take_next().unwrap();

    playlist.enqueue(["b"]);

    assert_eq!(playlist.generation(), generation);
    assert_eq!(playlist.take_next(), Some(("b", generation)));
}

#[test]
fn enqueue_while_idle_plays() {
    let mut playlist = Playlist::new();

    playlist.enqueue(["a"]);

    assert!(playlist.is_playing());
    assert_eq!(playlist.take_next().map(|(sound, _)| sound), Some("a"));
}

#[test]
fn stop_drops_everything() {
    let mut playlist = Playlist::new();
    playlist.play(["a", "b"]);
    let (_, generation) = playlist.take_next().unwrap();

    playlist.stop();

    assert_ne!(playlist.generation(), generation);
    assert_eq!(playlist.take_next(), None);
    assert!(!playlist.is_playing());
}

#[test]
fn playing_lasts_until_the_end_is_seen() {
    let mut playlist = Playlist::new();
    assert!(!playlist.is_playing());

    playlist.play(["a"]);
    assert!(playlist.is_playing());

    playlist.take_next();
    assert!(playlist.is_playing(), "the sound is still being played");

    playlist.take_next();
    assert!(!playlist.is_playing());
}

#[test]
fn play_without_sounds_changes_nothing() {
    let mut playlist = Playlist::new();
    playlist.play(["a", "b"]);
    let (_, generation) = playlist.take_next().unwrap();

    playlist.play([]);

    assert_eq!(playlist.generation(), generation);
    assert_eq!(playlist.take_next(), Some(("b", generation)));
}
