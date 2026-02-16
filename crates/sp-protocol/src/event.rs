use serde::Deserialize;
use serde::Serialize;
use sp_core::PlayState;
use sp_core::SpectrumData;

/// Daemon-to-client push notifications.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", content = "data")]
pub enum Event {
    /// Playback state changed (track, play/pause, shuffle, repeat, volume).
    StateChanged(Box<PlayState>),

    /// Real-time frequency spectrum snapshot from audio analysis.
    SpectrumUpdate(SpectrumData),

    /// Daemon is shutting down.
    Shutdown,
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sp_core::PlaybackStatus;
    use sp_core::RepeatMode;
    use sp_core::ShuffleState;
    use sp_core::SpectrumData;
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
    fn spectrum_update_serde_roundtrip() {
        let event = Event::SpectrumUpdate(SpectrumData {
            bands: vec![0.0, 0.25, 0.5, 0.75, 1.0],
        });
        let json = serde_json::to_string(&event).unwrap();
        let parsed: Event = serde_json::from_str(&json).unwrap();
        assert_eq!(event, parsed);
    }

    #[test]
    fn spectrum_update_known_json_tag() {
        let event = Event::SpectrumUpdate(SpectrumData { bands: vec![0.5] });
        let json = serde_json::to_string(&event).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["event"], "SpectrumUpdate");
    }

    #[test]
    fn shutdown_known_json_tag() {
        let json = serde_json::to_string(&Event::Shutdown).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["event"], "Shutdown");
    }
}
