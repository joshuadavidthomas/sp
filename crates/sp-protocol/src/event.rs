use serde::Deserialize;
use serde::Serialize;
use sp_core::PlayState;

/// Daemon-to-client push notifications.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", content = "data")]
pub enum Event {
    /// Playback state changed (track, play/pause, shuffle, repeat, volume).
    StateChanged(Box<PlayState>),

    /// Daemon is shutting down.
    Shutdown,
}
