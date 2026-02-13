use std::time::Duration;

use serde::Deserialize;
use serde::Serialize;

use crate::AlbumId;
use crate::ArtistId;
use crate::PlaylistId;
use crate::TrackId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    pub id: TrackId,
    pub name: String,
    pub artists: Vec<Artist>,
    pub album: Album,
    pub duration: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Album {
    pub id: AlbumId,
    pub name: String,
    pub artists: Vec<Artist>,
    pub images: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artist {
    pub id: ArtistId,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: PlaylistId,
    pub name: String,
    pub owner: String,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayState {
    pub track: Option<Track>,
    pub playing: bool,
    pub progress: Duration,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub volume: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepeatMode {
    Off,
    Track,
    Context,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub device_type: DeviceType,
    pub active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceType {
    Computer,
    Smartphone,
    Speaker,
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AlbumId;
    use crate::ArtistId;
    use crate::PlaylistId;
    use crate::TrackId;

    fn sample_artist() -> Artist {
        Artist {
            id: ArtistId::new("artist-1".to_string()),
            name: "Test Artist".to_string(),
        }
    }

    fn sample_album() -> Album {
        Album {
            id: AlbumId::new("album-1".to_string()),
            name: "Test Album".to_string(),
            artists: vec![sample_artist()],
            images: vec!["https://example.com/cover.jpg".to_string()],
        }
    }

    fn sample_track() -> Track {
        Track {
            id: TrackId::new("track-1".to_string()),
            name: "Test Track".to_string(),
            artists: vec![sample_artist()],
            album: sample_album(),
            duration: Duration::from_secs(210),
        }
    }

    #[test]
    fn artist_serde_roundtrip() {
        let artist = sample_artist();
        let json = serde_json::to_string(&artist).unwrap();
        let parsed: Artist = serde_json::from_str(&json).unwrap();
        assert_eq!(artist, parsed);
    }

    #[test]
    fn album_serde_roundtrip() {
        let album = sample_album();
        let json = serde_json::to_string(&album).unwrap();
        let parsed: Album = serde_json::from_str(&json).unwrap();
        assert_eq!(album, parsed);
    }

    #[test]
    fn track_serde_roundtrip() {
        let track = sample_track();
        let json = serde_json::to_string(&track).unwrap();
        let parsed: Track = serde_json::from_str(&json).unwrap();
        assert_eq!(track, parsed);
    }

    #[test]
    fn playlist_serde_roundtrip() {
        let playlist = Playlist {
            id: PlaylistId::new("playlist-1".to_string()),
            name: "My Playlist".to_string(),
            owner: "testuser".to_string(),
            tracks: vec![sample_track()],
        };
        let json = serde_json::to_string(&playlist).unwrap();
        let parsed: Playlist = serde_json::from_str(&json).unwrap();
        assert_eq!(playlist, parsed);
    }

    #[test]
    fn play_state_with_track_serde_roundtrip() {
        let state = PlayState {
            track: Some(sample_track()),
            playing: true,
            progress: Duration::from_secs(42),
            shuffle: false,
            repeat: RepeatMode::Off,
            volume: 75,
        };
        let json = serde_json::to_string(&state).unwrap();
        let parsed: PlayState = serde_json::from_str(&json).unwrap();
        assert_eq!(state, parsed);
    }

    #[test]
    fn play_state_no_track_serde_roundtrip() {
        let state = PlayState {
            track: None,
            playing: false,
            progress: Duration::ZERO,
            shuffle: false,
            repeat: RepeatMode::Off,
            volume: 0,
        };
        let json = serde_json::to_string(&state).unwrap();
        let parsed: PlayState = serde_json::from_str(&json).unwrap();
        assert_eq!(state, parsed);
    }

    #[test]
    fn device_info_serde_roundtrip() {
        let device = DeviceInfo {
            id: "device-abc".to_string(),
            name: "Living Room Speaker".to_string(),
            device_type: DeviceType::Speaker,
            active: true,
        };
        let json = serde_json::to_string(&device).unwrap();
        let parsed: DeviceInfo = serde_json::from_str(&json).unwrap();
        assert_eq!(device, parsed);
    }

    #[test]
    fn repeat_mode_all_variants_serde() {
        for mode in [RepeatMode::Off, RepeatMode::Track, RepeatMode::Context] {
            let json = serde_json::to_string(&mode).unwrap();
            let parsed: RepeatMode = serde_json::from_str(&json).unwrap();
            assert_eq!(mode, parsed);
        }
    }

    #[test]
    fn device_type_all_variants_serde() {
        for dt in [
            DeviceType::Computer,
            DeviceType::Smartphone,
            DeviceType::Speaker,
            DeviceType::Other,
        ] {
            let json = serde_json::to_string(&dt).unwrap();
            let parsed: DeviceType = serde_json::from_str(&json).unwrap();
            assert_eq!(dt, parsed);
        }
    }
}
