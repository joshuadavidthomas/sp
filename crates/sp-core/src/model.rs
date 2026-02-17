use std::fmt;
use std::time::Duration;

use serde::Deserialize;
use serde::Serialize;

use crate::AlbumId;
use crate::ArtistId;
use crate::DeviceId;
use crate::PlaylistId;
use crate::TrackId;

/// Frequency spectrum data as logarithmically-spaced bands, each normalized to 0.0–1.0.
///
/// Produced by spectrum analysis of PCM audio (FFT → magnitude → log-frequency binning).
/// The number of bands is configurable (typically 32). An empty `bands` vec indicates
/// no spectrum data is available (e.g., silence or no audio playing).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SpectrumData {
    pub bands: Vec<f32>,
}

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
}

/// Aggregated search results grouped by type.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResults {
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub playlists: Vec<Playlist>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayState {
    pub track: Option<Track>,
    pub status: PlaybackStatus,
    pub progress: Duration,
    pub shuffle: ShuffleState,
    pub repeat: RepeatMode,
    pub volume: Volume,
}

/// Whether audio is currently playing or paused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaybackStatus {
    Playing,
    Paused,
}

impl PlaybackStatus {
    #[must_use]
    pub fn is_playing(self) -> bool {
        self == Self::Playing
    }
}

/// Whether shuffle mode is enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShuffleState {
    Off,
    On,
}

impl ShuffleState {
    #[must_use]
    pub fn is_on(self) -> bool {
        self == Self::On
    }
}

/// Playback volume, clamped to 0–100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Volume(u8);

impl Volume {
    /// Create a volume level. Values above 100 are clamped to 100.
    #[must_use]
    pub fn new(raw: u8) -> Self {
        Self(raw.min(100))
    }

    #[must_use]
    pub fn get(self) -> u8 {
        self.0
    }
}

impl<'de> Deserialize<'de> for Volume {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = u8::deserialize(deserializer)?;
        Ok(Self::new(raw))
    }
}

impl fmt::Display for Volume {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}%", self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepeatMode {
    Off,
    Track,
    Context,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: DeviceId,
    pub name: String,
    pub device_type: DeviceType,
    pub active: ActiveState,
}

/// Whether a device is the currently active playback target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActiveState {
    Active,
    Inactive,
}

impl ActiveState {
    #[must_use]
    pub fn is_active(self) -> bool {
        self == Self::Active
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceType {
    Computer,
    Smartphone,
    Speaker,
    Other,
}

impl fmt::Display for DeviceType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Computer => f.write_str("Computer"),
            Self::Smartphone => f.write_str("Smartphone"),
            Self::Speaker => f.write_str("Speaker"),
            Self::Other => f.write_str("Other"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AlbumId;
    use crate::ArtistId;
    use crate::DeviceId;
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
        };
        let json = serde_json::to_string(&playlist).unwrap();
        let parsed: Playlist = serde_json::from_str(&json).unwrap();
        assert_eq!(playlist, parsed);
    }

    #[test]
    fn play_state_with_track_serde_roundtrip() {
        let state = PlayState {
            track: Some(sample_track()),
            status: PlaybackStatus::Playing,
            progress: Duration::from_secs(42),
            shuffle: ShuffleState::Off,
            repeat: RepeatMode::Off,
            volume: Volume::new(75),
        };
        let json = serde_json::to_string(&state).unwrap();
        let parsed: PlayState = serde_json::from_str(&json).unwrap();
        assert_eq!(state, parsed);
    }

    #[test]
    fn play_state_no_track_serde_roundtrip() {
        let state = PlayState {
            track: None,
            status: PlaybackStatus::Paused,
            progress: Duration::ZERO,
            shuffle: ShuffleState::Off,
            repeat: RepeatMode::Off,
            volume: Volume::new(0),
        };
        let json = serde_json::to_string(&state).unwrap();
        let parsed: PlayState = serde_json::from_str(&json).unwrap();
        assert_eq!(state, parsed);
    }

    #[test]
    fn device_info_serde_roundtrip() {
        let device = DeviceInfo {
            id: DeviceId::new("device-abc".to_string()),
            name: "Living Room Speaker".to_string(),
            device_type: DeviceType::Speaker,
            active: ActiveState::Active,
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

    #[test]
    fn playback_status_all_variants_serde() {
        for status in [PlaybackStatus::Playing, PlaybackStatus::Paused] {
            let json = serde_json::to_string(&status).unwrap();
            let parsed: PlaybackStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(status, parsed);
        }
    }

    #[test]
    fn playback_status_is_playing() {
        assert!(PlaybackStatus::Playing.is_playing());
        assert!(!PlaybackStatus::Paused.is_playing());
    }

    #[test]
    fn shuffle_state_all_variants_serde() {
        for state in [ShuffleState::Off, ShuffleState::On] {
            let json = serde_json::to_string(&state).unwrap();
            let parsed: ShuffleState = serde_json::from_str(&json).unwrap();
            assert_eq!(state, parsed);
        }
    }

    #[test]
    fn shuffle_state_is_on() {
        assert!(ShuffleState::On.is_on());
        assert!(!ShuffleState::Off.is_on());
    }

    #[test]
    fn active_state_all_variants_serde() {
        for state in [ActiveState::Active, ActiveState::Inactive] {
            let json = serde_json::to_string(&state).unwrap();
            let parsed: ActiveState = serde_json::from_str(&json).unwrap();
            assert_eq!(state, parsed);
        }
    }

    #[test]
    fn active_state_is_active() {
        assert!(ActiveState::Active.is_active());
        assert!(!ActiveState::Inactive.is_active());
    }

    #[test]
    fn volume_clamps_to_100() {
        assert_eq!(Volume::new(150).get(), 100);
        assert_eq!(Volume::new(255).get(), 100);
    }

    #[test]
    fn volume_accepts_valid_values() {
        assert_eq!(Volume::new(0).get(), 0);
        assert_eq!(Volume::new(50).get(), 50);
        assert_eq!(Volume::new(100).get(), 100);
    }

    #[test]
    fn volume_display() {
        assert_eq!(Volume::new(75).to_string(), "75%");
    }

    #[test]
    fn volume_serde_roundtrip() {
        let vol = Volume::new(42);
        let json = serde_json::to_string(&vol).unwrap();
        let parsed: Volume = serde_json::from_str(&json).unwrap();
        assert_eq!(vol, parsed);
    }

    #[test]
    fn volume_deserialize_clamps_over_100() {
        let vol: Volume = serde_json::from_str("200").unwrap();
        assert_eq!(vol.get(), 100);
    }

    #[test]
    fn volume_ordering() {
        assert!(Volume::new(50) > Volume::new(25));
        assert!(Volume::new(0) < Volume::new(1));
    }

    #[test]
    fn search_results_serde_roundtrip() {
        let results = SearchResults {
            tracks: vec![sample_track()],
            albums: vec![sample_album()],
            artists: vec![sample_artist()],
            playlists: vec![Playlist {
                id: PlaylistId::new("pl-1".to_string()),
                name: "My Playlist".to_string(),
                owner: "user".to_string(),
            }],
        };
        let json = serde_json::to_string(&results).unwrap();
        let parsed: SearchResults = serde_json::from_str(&json).unwrap();
        assert_eq!(results, parsed);
    }

    #[test]
    fn search_results_empty_serde_roundtrip() {
        let results = SearchResults {
            tracks: vec![],
            albums: vec![],
            artists: vec![],
            playlists: vec![],
        };
        let json = serde_json::to_string(&results).unwrap();
        let parsed: SearchResults = serde_json::from_str(&json).unwrap();
        assert_eq!(results, parsed);
    }

    #[test]
    fn spectrum_data_serde_roundtrip() {
        let data = SpectrumData {
            bands: vec![0.0, 0.25, 0.5, 0.75, 1.0],
        };
        let json = serde_json::to_string(&data).unwrap();
        let parsed: SpectrumData = serde_json::from_str(&json).unwrap();
        assert_eq!(data, parsed);
    }

    #[test]
    fn spectrum_data_empty_bands_serde_roundtrip() {
        let data = SpectrumData { bands: vec![] };
        let json = serde_json::to_string(&data).unwrap();
        let parsed: SpectrumData = serde_json::from_str(&json).unwrap();
        assert_eq!(data, parsed);
    }

    #[test]
    fn spectrum_data_default_has_empty_bands() {
        let data = SpectrumData::default();
        assert!(data.bands.is_empty());
    }
}
