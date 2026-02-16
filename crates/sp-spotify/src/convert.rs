//! Conversions between rspotify/librespot types and sp-core domain types.

use std::time::Duration;

use rspotify::model::CurrentPlaybackContext;
use rspotify::model::Device;
use rspotify::model::FullAlbum;
use rspotify::model::FullArtist;
use rspotify::model::FullTrack;
use rspotify::model::PlayableItem;
use rspotify::model::RepeatState;
use rspotify::model::SimplifiedAlbum;
use rspotify::model::SimplifiedArtist;
use rspotify::model::SimplifiedPlaylist;
use rspotify::model::SimplifiedTrack;
use rspotify::prelude::Id;
use sp_core::ActiveState;
use sp_core::Album;
use sp_core::AlbumId;
use sp_core::Artist;
use sp_core::ArtistId;
use sp_core::DeviceId;
use sp_core::DeviceInfo;
use sp_core::DeviceType;
use sp_core::PlayState;
use sp_core::PlaybackStatus;
use sp_core::Playlist;
use sp_core::PlaylistId;
use sp_core::RepeatMode;
use sp_core::ShuffleState;
use sp_core::Track;
use sp_core::TrackId;
use sp_core::Volume;

pub(crate) fn convert_full_track(track: &FullTrack) -> Track {
    let id = track.id.as_ref().map_or_else(
        || TrackId::new(String::new()),
        |id| TrackId::new(id.id().to_string()),
    );

    Track {
        id,
        name: track.name.clone(),
        artists: track
            .artists
            .iter()
            .map(convert_simplified_artist)
            .collect(),
        album: convert_simplified_album(&track.album),
        duration: chrono_to_std(track.duration),
    }
}

fn convert_simplified_artist(artist: &SimplifiedArtist) -> Artist {
    let id = artist.id.as_ref().map_or_else(
        || ArtistId::new(String::new()),
        |id| ArtistId::new(id.id().to_string()),
    );

    Artist {
        id,
        name: artist.name.clone(),
    }
}

pub(crate) fn convert_simplified_album(album: &SimplifiedAlbum) -> Album {
    let id = album.id.as_ref().map_or_else(
        || AlbumId::new(String::new()),
        |id| AlbumId::new(id.id().to_string()),
    );

    Album {
        id,
        name: album.name.clone(),
        artists: album
            .artists
            .iter()
            .map(convert_simplified_artist)
            .collect(),
        images: album.images.iter().map(|img| img.url.clone()).collect(),
    }
}

pub(crate) fn convert_full_artist(artist: &FullArtist) -> Artist {
    Artist {
        id: ArtistId::new(artist.id.id().to_string()),
        name: artist.name.clone(),
    }
}

pub(crate) fn convert_full_album(album: &FullAlbum) -> Album {
    Album {
        id: AlbumId::new(album.id.id().to_string()),
        name: album.name.clone(),
        artists: album
            .artists
            .iter()
            .map(convert_simplified_artist)
            .collect(),
        images: album.images.iter().map(|img| img.url.clone()).collect(),
    }
}

/// Convert a simplified track into a domain Track.
///
/// Simplified tracks come from album track listings and lack some data
/// that full tracks carry (notably the album field is optional).
/// The caller can supply the parent album to fill in the missing info.
pub(crate) fn convert_simplified_track(
    track: &SimplifiedTrack,
    parent_album: Option<&Album>,
) -> Track {
    let id = track.id.as_ref().map_or_else(
        || TrackId::new(String::new()),
        |id| TrackId::new(id.id().to_string()),
    );

    let album = track
        .album
        .as_ref()
        .map(convert_simplified_album)
        .or_else(|| parent_album.cloned())
        .unwrap_or_else(|| Album {
            id: AlbumId::new(String::new()),
            name: String::new(),
            artists: vec![],
            images: vec![],
        });

    Track {
        id,
        name: track.name.clone(),
        artists: track
            .artists
            .iter()
            .map(convert_simplified_artist)
            .collect(),
        album,
        duration: chrono_to_std(track.duration),
    }
}

pub(crate) fn convert_simplified_playlist(playlist: &SimplifiedPlaylist) -> Playlist {
    Playlist {
        id: PlaylistId::new(playlist.id.id().to_string()),
        name: playlist.name.clone(),
        owner: playlist.owner.display_name.clone().unwrap_or_default(),
    }
}

pub(crate) fn convert_repeat_state(state: RepeatState) -> RepeatMode {
    match state {
        RepeatState::Off => RepeatMode::Off,
        RepeatState::Track => RepeatMode::Track,
        RepeatState::Context => RepeatMode::Context,
    }
}

pub(crate) fn repeat_mode_to_rspotify(mode: RepeatMode) -> RepeatState {
    match mode {
        RepeatMode::Off => RepeatState::Off,
        RepeatMode::Track => RepeatState::Track,
        RepeatMode::Context => RepeatState::Context,
    }
}

pub(crate) fn convert_play_state(ctx: &CurrentPlaybackContext) -> PlayState {
    let track = ctx.item.as_ref().and_then(|item| match item {
        PlayableItem::Track(t) => Some(convert_full_track(t)),
        PlayableItem::Episode(_) | PlayableItem::Unknown(_) => None,
    });

    let progress = ctx.progress.map(chrono_to_std).unwrap_or_default();

    PlayState {
        track,
        status: if ctx.is_playing {
            PlaybackStatus::Playing
        } else {
            PlaybackStatus::Paused
        },
        progress,
        shuffle: if ctx.shuffle_state {
            ShuffleState::On
        } else {
            ShuffleState::Off
        },
        repeat: convert_repeat_state(ctx.repeat_state),
        volume: Volume::new(
            ctx.device
                .volume_percent
                .and_then(|v| u8::try_from(v).ok())
                .unwrap_or(0),
        ),
    }
}

pub(crate) fn convert_device(device: &Device) -> DeviceInfo {
    DeviceInfo {
        id: DeviceId::new(device.id.as_deref().unwrap_or_default().to_string()),
        name: device.name.clone(),
        // rspotify::model::DeviceType is a foreign enum with many variants
        // we don't need to distinguish — map the known ones, catch-all the rest.
        device_type: match device._type {
            rspotify::model::DeviceType::Computer => DeviceType::Computer,
            rspotify::model::DeviceType::Smartphone => DeviceType::Smartphone,
            rspotify::model::DeviceType::Speaker => DeviceType::Speaker,
            _ => DeviceType::Other,
        },
        active: if device.is_active {
            ActiveState::Active
        } else {
            ActiveState::Inactive
        },
    }
}

fn chrono_to_std(d: chrono::Duration) -> Duration {
    Duration::from_millis(d.num_milliseconds().max(0).cast_unsigned())
}

#[cfg(test)]
mod tests {
    use sp_core::RepeatMode;

    use super::*;

    // RepeatState ↔ RepeatMode roundtrips

    #[test]
    fn convert_repeat_state_off() {
        assert_eq!(convert_repeat_state(RepeatState::Off), RepeatMode::Off);
    }

    #[test]
    fn convert_repeat_state_track() {
        assert_eq!(convert_repeat_state(RepeatState::Track), RepeatMode::Track);
    }

    #[test]
    fn convert_repeat_state_context() {
        assert_eq!(
            convert_repeat_state(RepeatState::Context),
            RepeatMode::Context
        );
    }

    #[test]
    fn repeat_mode_to_rspotify_off() {
        assert_eq!(repeat_mode_to_rspotify(RepeatMode::Off), RepeatState::Off);
    }

    #[test]
    fn repeat_mode_to_rspotify_track() {
        assert_eq!(
            repeat_mode_to_rspotify(RepeatMode::Track),
            RepeatState::Track
        );
    }

    #[test]
    fn repeat_mode_to_rspotify_context() {
        assert_eq!(
            repeat_mode_to_rspotify(RepeatMode::Context),
            RepeatState::Context
        );
    }

    #[test]
    fn repeat_mode_full_roundtrip() {
        for mode in [RepeatMode::Off, RepeatMode::Track, RepeatMode::Context] {
            let rspotify_state = repeat_mode_to_rspotify(mode);
            let back = convert_repeat_state(rspotify_state);
            assert_eq!(mode, back);
        }
    }

    // chrono_to_std

    #[test]
    fn chrono_to_std_positive() {
        let d = chrono::Duration::milliseconds(5000);
        assert_eq!(chrono_to_std(d), Duration::from_millis(5000));
    }

    #[test]
    fn chrono_to_std_zero() {
        let d = chrono::Duration::milliseconds(0);
        assert_eq!(chrono_to_std(d), Duration::ZERO);
    }

    #[test]
    fn chrono_to_std_negative_clamped_to_zero() {
        let d = chrono::Duration::milliseconds(-500);
        assert_eq!(chrono_to_std(d), Duration::ZERO);
    }

    // convert_device

    #[test]
    fn convert_device_computer() {
        let device: Device = serde_json::from_value(serde_json::json!({
            "id": "dev-1",
            "is_active": true,
            "is_private_session": false,
            "is_restricted": false,
            "name": "My Laptop",
            "type": "Computer",
            "volume_percent": 75,
            "supports_volume": true
        }))
        .unwrap();

        let info = convert_device(&device);
        assert_eq!(info.id, DeviceId::new("dev-1".to_string()));
        assert_eq!(info.name, "My Laptop");
        assert_eq!(info.device_type, DeviceType::Computer);
        assert_eq!(info.active, ActiveState::Active);
    }

    #[test]
    fn convert_device_smartphone() {
        let device: Device = serde_json::from_value(serde_json::json!({
            "id": "dev-2",
            "is_active": false,
            "is_private_session": false,
            "is_restricted": false,
            "name": "My Phone",
            "type": "Smartphone",
            "volume_percent": null,
            "supports_volume": true
        }))
        .unwrap();

        let info = convert_device(&device);
        assert_eq!(info.device_type, DeviceType::Smartphone);
        assert_eq!(info.active, ActiveState::Inactive);
    }

    #[test]
    fn convert_device_speaker() {
        let device: Device = serde_json::from_value(serde_json::json!({
            "id": "dev-3",
            "is_active": true,
            "is_private_session": false,
            "is_restricted": false,
            "name": "Kitchen Speaker",
            "type": "Speaker",
            "volume_percent": 50,
            "supports_volume": true
        }))
        .unwrap();

        let info = convert_device(&device);
        assert_eq!(info.device_type, DeviceType::Speaker);
    }

    #[test]
    fn convert_device_unknown_type_maps_to_other() {
        let device: Device = serde_json::from_value(serde_json::json!({
            "id": "dev-4",
            "is_active": false,
            "is_private_session": false,
            "is_restricted": false,
            "name": "Tablet",
            "type": "Tablet",
            "volume_percent": 30,
            "supports_volume": false
        }))
        .unwrap();

        let info = convert_device(&device);
        assert_eq!(info.device_type, DeviceType::Other);
    }

    #[test]
    fn convert_device_missing_id() {
        let device: Device = serde_json::from_value(serde_json::json!({
            "id": null,
            "is_active": false,
            "is_private_session": false,
            "is_restricted": false,
            "name": "Anonymous",
            "type": "Speaker",
            "volume_percent": null,
            "supports_volume": false
        }))
        .unwrap();

        let info = convert_device(&device);
        assert_eq!(info.id, DeviceId::new(String::new()));
    }
}
