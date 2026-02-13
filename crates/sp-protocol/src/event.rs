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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sp_core::PlaybackStatus;
    use sp_core::RepeatMode;
    use sp_core::ShuffleState;
    use sp_core::Volume;

    use super::*;

    fn sample_play_state() -> PlayState {
        PlayState {
            track: None,
            status: PlaybackStatus::Paused,
            progress: Duration::ZERO,
            shuffle: ShuffleState::Off,
            repeat: RepeatMode::Off,
            volume: Volume::new(0),
        }
    }

    #[test]
    fn state_changed_serde_roundtrip() {
        let event = Event::StateChanged(Box::new(sample_play_state()));
        let json = serde_json::to_string(&event).unwrap();
        let parsed: Event = serde_json::from_str(&json).unwrap();
        assert_eq!(event, parsed);
    }

    #[test]
    fn shutdown_serde_roundtrip() {
        let event = Event::Shutdown;
        let json = serde_json::to_string(&event).unwrap();
        let parsed: Event = serde_json::from_str(&json).unwrap();
        assert_eq!(event, parsed);
    }

    #[test]
    fn state_changed_known_json_tag() {
        let json =
            serde_json::to_string(&Event::StateChanged(Box::new(sample_play_state()))).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["event"], "StateChanged");
    }

    #[test]
    fn shutdown_known_json_tag() {
        let json = serde_json::to_string(&Event::Shutdown).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["event"], "Shutdown");
    }
}
