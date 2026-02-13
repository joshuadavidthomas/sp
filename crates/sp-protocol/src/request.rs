use std::time::Duration;

use serde::Deserialize;
use serde::Serialize;
use sp_core::RepeatMode;

/// Client-to-daemon commands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params")]
pub enum Request {
    Ping,
    Play,
    Pause,
    PlayPause,
    Next,
    Previous,
    Seek { position: Duration },
    SetVolume { volume: u8 },
    SetShuffle { shuffle: bool },
    SetRepeat { mode: RepeatMode },
    GetState,
    GetDevices,
    Transfer { device_id: String },
    Search { query: String },
    GetQueue,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_unit_variants_serde_roundtrip() {
        let variants = [
            Request::Ping,
            Request::Play,
            Request::Pause,
            Request::PlayPause,
            Request::Next,
            Request::Previous,
            Request::GetState,
            Request::GetDevices,
            Request::GetQueue,
        ];
        for req in variants {
            let json = serde_json::to_string(&req).unwrap();
            let parsed: Request = serde_json::from_str(&json).unwrap();
            assert_eq!(req, parsed);
        }
    }

    #[test]
    fn seek_serde_roundtrip() {
        let req = Request::Seek {
            position: Duration::from_secs(30),
        };
        let json = serde_json::to_string(&req).unwrap();
        let parsed: Request = serde_json::from_str(&json).unwrap();
        assert_eq!(req, parsed);
    }

    #[test]
    fn set_volume_serde_roundtrip() {
        let req = Request::SetVolume { volume: 80 };
        let json = serde_json::to_string(&req).unwrap();
        let parsed: Request = serde_json::from_str(&json).unwrap();
        assert_eq!(req, parsed);
    }

    #[test]
    fn set_shuffle_serde_roundtrip() {
        let req = Request::SetShuffle { shuffle: true };
        let json = serde_json::to_string(&req).unwrap();
        let parsed: Request = serde_json::from_str(&json).unwrap();
        assert_eq!(req, parsed);
    }

    #[test]
    fn set_repeat_serde_roundtrip() {
        let req = Request::SetRepeat {
            mode: RepeatMode::Track,
        };
        let json = serde_json::to_string(&req).unwrap();
        let parsed: Request = serde_json::from_str(&json).unwrap();
        assert_eq!(req, parsed);
    }

    #[test]
    fn transfer_serde_roundtrip() {
        let req = Request::Transfer {
            device_id: "device-abc".to_string(),
        };
        let json = serde_json::to_string(&req).unwrap();
        let parsed: Request = serde_json::from_str(&json).unwrap();
        assert_eq!(req, parsed);
    }

    #[test]
    fn search_serde_roundtrip() {
        let req = Request::Search {
            query: "test query".to_string(),
        };
        let json = serde_json::to_string(&req).unwrap();
        let parsed: Request = serde_json::from_str(&json).unwrap();
        assert_eq!(req, parsed);
    }

    #[test]
    fn known_json_ping() {
        let json = r#"{"method":"Ping"}"#;
        let parsed: Request = serde_json::from_str(json).unwrap();
        assert_eq!(parsed, Request::Ping);
    }

    #[test]
    fn known_json_search() {
        let json = r#"{"method":"Search","params":{"query":"hello"}}"#;
        let parsed: Request = serde_json::from_str(json).unwrap();
        assert_eq!(
            parsed,
            Request::Search {
                query: "hello".to_string()
            }
        );
    }

    #[test]
    fn known_json_set_volume() {
        let json = r#"{"method":"SetVolume","params":{"volume":50}}"#;
        let parsed: Request = serde_json::from_str(json).unwrap();
        assert_eq!(parsed, Request::SetVolume { volume: 50 });
    }

    #[test]
    fn tag_field_is_method() {
        let json = serde_json::to_string(&Request::Play).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["method"], "Play");
    }
}
