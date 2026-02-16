use serde::Deserialize;
use serde::Serialize;
use sp_core::Album;
use sp_core::DeviceId;
use sp_core::DeviceInfo;
use sp_core::PlayState;
use sp_core::Playlist;
use sp_core::SearchResults;
use sp_core::Track;

/// Daemon-to-client response payloads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum Response {
    Ok,
    Pong,
    State(PlayState),
    Devices(Vec<DeviceInfo>),
    SearchResults(SearchResults),
    Queue(Vec<Track>),
    SavedTracks {
        tracks: Vec<Track>,
        total: u32,
    },
    SavedAlbums {
        albums: Vec<Album>,
        total: u32,
    },
    AlbumTracks(Vec<Track>),
    ArtistAlbums(Vec<Album>),
    SavedPlaylists {
        playlists: Vec<Playlist>,
        total: u32,
    },
    PlaylistTracks(Vec<Track>),
    Error(ResponseError),
}

/// Structured error returned inside a [`Response::Error`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
pub enum ResponseError {
    #[error("not authenticated")]
    NotAuthenticated,

    #[error("playback error: {reason}")]
    PlaybackFailed { reason: String },

    #[error("device not found: {device_id}")]
    DeviceNotFound { device_id: DeviceId },

    #[error("internal error: {reason}")]
    Internal { reason: String },
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sp_core::ActiveState;
    use sp_core::AlbumId;
    use sp_core::ArtistId;
    use sp_core::PlaybackStatus;
    use sp_core::PlaylistId;
    use sp_core::RepeatMode;
    use sp_core::ShuffleState;
    use sp_core::TrackId;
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

    fn sample_track() -> Track {
        Track {
            id: TrackId::new("t1".to_string()),
            name: "Song".to_string(),
            artists: vec![sp_core::Artist {
                id: ArtistId::new("a1".to_string()),
                name: "Artist".to_string(),
            }],
            album: sp_core::Album {
                id: AlbumId::new("al1".to_string()),
                name: "Album".to_string(),
                artists: vec![],
                images: vec![],
            },
            duration: Duration::from_secs(180),
        }
    }

    #[test]
    fn ok_serde_roundtrip() {
        let resp = Response::Ok;
        let json = serde_json::to_string(&resp).unwrap();
        let parsed: Response = serde_json::from_str(&json).unwrap();
        assert_eq!(resp, parsed);
    }

    #[test]
    fn pong_serde_roundtrip() {
        let resp = Response::Pong;
        let json = serde_json::to_string(&resp).unwrap();
        let parsed: Response = serde_json::from_str(&json).unwrap();
        assert_eq!(resp, parsed);
    }

    #[test]
    fn state_serde_roundtrip() {
        let resp = Response::State(sample_play_state());
        let json = serde_json::to_string(&resp).unwrap();
        let parsed: Response = serde_json::from_str(&json).unwrap();
        assert_eq!(resp, parsed);
    }

    #[test]
    fn devices_serde_roundtrip() {
        let resp = Response::Devices(vec![DeviceInfo {
            id: DeviceId::new("d1".to_string()),
            name: "Speaker".to_string(),
            device_type: sp_core::DeviceType::Speaker,
            active: ActiveState::Active,
        }]);
        let json = serde_json::to_string(&resp).unwrap();
        let parsed: Response = serde_json::from_str(&json).unwrap();
        assert_eq!(resp, parsed);
    }

    #[test]
    fn search_results_serde_roundtrip() {
        let resp = Response::SearchResults(SearchResults {
            tracks: vec![sample_track()],
            albums: vec![sp_core::Album {
                id: AlbumId::new("al1".to_string()),
                name: "Album".to_string(),
                artists: vec![],
                images: vec![],
            }],
            artists: vec![sp_core::Artist {
                id: ArtistId::new("a1".to_string()),
                name: "Artist".to_string(),
            }],
            playlists: vec![sp_core::Playlist {
                id: PlaylistId::new("pl1".to_string()),
                name: "Playlist".to_string(),
                owner: "owner".to_string(),
                tracks: vec![],
            }],
        });
        let json = serde_json::to_string(&resp).unwrap();
        let parsed: Response = serde_json::from_str(&json).unwrap();
        assert_eq!(resp, parsed);
    }

    #[test]
    fn queue_serde_roundtrip() {
        let resp = Response::Queue(vec![]);
        let json = serde_json::to_string(&resp).unwrap();
        let parsed: Response = serde_json::from_str(&json).unwrap();
        assert_eq!(resp, parsed);
    }

    #[test]
    fn saved_tracks_serde_roundtrip() {
        let resp = Response::SavedTracks {
            tracks: vec![sample_track()],
            total: 42,
        };
        let json = serde_json::to_string(&resp).unwrap();
        let parsed: Response = serde_json::from_str(&json).unwrap();
        assert_eq!(resp, parsed);
    }

    #[test]
    fn saved_albums_serde_roundtrip() {
        let resp = Response::SavedAlbums {
            albums: vec![sp_core::Album {
                id: AlbumId::new("al1".to_string()),
                name: "Album".to_string(),
                artists: vec![],
                images: vec![],
            }],
            total: 10,
        };
        let json = serde_json::to_string(&resp).unwrap();
        let parsed: Response = serde_json::from_str(&json).unwrap();
        assert_eq!(resp, parsed);
    }

    #[test]
    fn album_tracks_serde_roundtrip() {
        let resp = Response::AlbumTracks(vec![sample_track()]);
        let json = serde_json::to_string(&resp).unwrap();
        let parsed: Response = serde_json::from_str(&json).unwrap();
        assert_eq!(resp, parsed);
    }

    #[test]
    fn artist_albums_serde_roundtrip() {
        let resp = Response::ArtistAlbums(vec![sp_core::Album {
            id: AlbumId::new("al1".to_string()),
            name: "Album".to_string(),
            artists: vec![],
            images: vec![],
        }]);
        let json = serde_json::to_string(&resp).unwrap();
        let parsed: Response = serde_json::from_str(&json).unwrap();
        assert_eq!(resp, parsed);
    }

    #[test]
    fn saved_playlists_serde_roundtrip() {
        let resp = Response::SavedPlaylists {
            playlists: vec![sp_core::Playlist {
                id: PlaylistId::new("pl1".to_string()),
                name: "My Playlist".to_string(),
                owner: "user".to_string(),
                tracks: vec![],
            }],
            total: 5,
        };
        let json = serde_json::to_string(&resp).unwrap();
        let parsed: Response = serde_json::from_str(&json).unwrap();
        assert_eq!(resp, parsed);
    }

    #[test]
    fn playlist_tracks_serde_roundtrip() {
        let resp = Response::PlaylistTracks(vec![sample_track()]);
        let json = serde_json::to_string(&resp).unwrap();
        let parsed: Response = serde_json::from_str(&json).unwrap();
        assert_eq!(resp, parsed);
    }

    #[test]
    fn error_serde_roundtrip() {
        let resp = Response::Error(ResponseError::NotAuthenticated);
        let json = serde_json::to_string(&resp).unwrap();
        let parsed: Response = serde_json::from_str(&json).unwrap();
        assert_eq!(resp, parsed);
    }

    #[test]
    fn tag_field_is_type() {
        let json = serde_json::to_string(&Response::Ok).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["type"], "Ok");
    }

    #[test]
    fn known_json_ok() {
        let json = r#"{"type":"Ok"}"#;
        let parsed: Response = serde_json::from_str(json).unwrap();
        assert_eq!(parsed, Response::Ok);
    }

    #[test]
    fn known_json_pong() {
        let json = r#"{"type":"Pong"}"#;
        let parsed: Response = serde_json::from_str(json).unwrap();
        assert_eq!(parsed, Response::Pong);
    }

    #[test]
    fn response_error_display_not_authenticated() {
        let err = ResponseError::NotAuthenticated;
        assert_eq!(err.to_string(), "not authenticated");
    }

    #[test]
    fn response_error_display_playback_failed() {
        let err = ResponseError::PlaybackFailed {
            reason: "device offline".to_string(),
        };
        assert_eq!(err.to_string(), "playback error: device offline");
    }

    #[test]
    fn response_error_display_device_not_found() {
        let err = ResponseError::DeviceNotFound {
            device_id: DeviceId::new("xyz".to_string()),
        };
        assert_eq!(err.to_string(), "device not found: xyz");
    }

    #[test]
    fn response_error_display_internal() {
        let err = ResponseError::Internal {
            reason: "something broke".to_string(),
        };
        assert_eq!(err.to_string(), "internal error: something broke");
    }
}
