//! Conversions between rspotify/librespot types and sp-core domain types.

use std::time::Duration;

use rspotify::model::CurrentPlaybackContext;
use rspotify::model::Device;
use rspotify::model::FullTrack;
use rspotify::model::PlayableItem;
use rspotify::model::RepeatState;
use rspotify::model::SimplifiedAlbum;
use rspotify::model::SimplifiedArtist;
use sp_core::Album;
use sp_core::AlbumId;
use sp_core::Artist;
use sp_core::ArtistId;
use sp_core::DeviceInfo;
use sp_core::DeviceType;
use sp_core::PlayState;
use sp_core::RepeatMode;
use sp_core::Track;
use sp_core::TrackId;

pub(crate) fn convert_full_track(track: &FullTrack) -> Track {
    let id = track.id.as_ref().map_or_else(
        || TrackId::new(String::new()),
        |id| TrackId::new(id.to_string()),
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
        |id| ArtistId::new(id.to_string()),
    );

    Artist {
        id,
        name: artist.name.clone(),
    }
}

fn convert_simplified_album(album: &SimplifiedAlbum) -> Album {
    let id = album.id.as_ref().map_or_else(
        || AlbumId::new(String::new()),
        |id| AlbumId::new(id.to_string()),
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
        playing: ctx.is_playing,
        progress,
        shuffle: ctx.shuffle_state,
        repeat: convert_repeat_state(ctx.repeat_state),
        volume: ctx
            .device
            .volume_percent
            .and_then(|v| u8::try_from(v).ok())
            .unwrap_or(0),
    }
}

pub(crate) fn convert_device(device: &Device) -> DeviceInfo {
    DeviceInfo {
        id: device.id.as_deref().unwrap_or_default().to_string(),
        name: device.name.clone(),
        device_type: match device._type {
            rspotify::model::DeviceType::Computer => DeviceType::Computer,
            rspotify::model::DeviceType::Smartphone => DeviceType::Smartphone,
            rspotify::model::DeviceType::Speaker => DeviceType::Speaker,
            _ => DeviceType::Other,
        },
        active: device.is_active,
    }
}

fn chrono_to_std(d: chrono::Duration) -> Duration {
    Duration::from_millis(d.num_milliseconds().max(0).cast_unsigned())
}
