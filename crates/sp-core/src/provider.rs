use std::future::Future;
use std::sync::Arc;

use crate::Album;
use crate::AlbumId;
use crate::ArtistId;
use crate::DeviceId;
use crate::DeviceInfo;
use crate::PlayState;
use crate::Playlist;
use crate::PlaylistId;
use crate::RepeatMode;
use crate::SearchResults;
use crate::ShuffleState;
use crate::Track;
use crate::TrackId;
use crate::Volume;

/// Authentication status returned by [`AuthProvider::status`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthStatus {
    Authenticated { username: String },
    NotAuthenticated,
}

/// Handles authentication with a music service.
pub trait AuthProvider: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;

    fn login(&self) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn logout(&self) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn status(&self) -> impl Future<Output = Result<AuthStatus, Self::Error>> + Send;
}

/// Controls playback on a music service.
pub trait PlaybackProvider: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;

    fn play(&self) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn pause(&self) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn next(&self) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn previous(&self) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn seek(
        &self,
        position: std::time::Duration,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn set_volume(&self, volume: Volume) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn set_shuffle(
        &self,
        shuffle: ShuffleState,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn set_repeat(&self, mode: RepeatMode) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn state(&self) -> impl Future<Output = Result<PlayState, Self::Error>> + Send;
    fn devices(&self) -> impl Future<Output = Result<Vec<DeviceInfo>, Self::Error>> + Send;
    fn transfer(
        &self,
        device_id: &DeviceId,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn play_track(
        &self,
        track_id: &TrackId,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
}

/// Browses and searches a music library.
pub trait MusicProvider: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;

    fn search(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<SearchResults, Self::Error>> + Send;
    fn queue(&self) -> impl Future<Output = Result<Vec<Track>, Self::Error>> + Send;
}

/// Accesses a user's saved library — tracks, albums, playlists, and artist browsing.
pub trait LibraryProvider: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;

    /// Fetch a page of saved tracks.
    ///
    /// Returns `(tracks, total_count)`.
    fn saved_tracks(
        &self,
        offset: u32,
        limit: u32,
    ) -> impl Future<Output = Result<(Vec<Track>, u32), Self::Error>> + Send;

    /// Fetch a page of saved albums.
    ///
    /// Returns `(albums, total_count)`.
    fn saved_albums(
        &self,
        offset: u32,
        limit: u32,
    ) -> impl Future<Output = Result<(Vec<Album>, u32), Self::Error>> + Send;

    /// Fetch the tracks on an album.
    fn album_tracks(
        &self,
        album_id: &AlbumId,
    ) -> impl Future<Output = Result<Vec<Track>, Self::Error>> + Send;

    /// Fetch an artist's albums.
    fn artist_albums(
        &self,
        artist_id: &ArtistId,
    ) -> impl Future<Output = Result<Vec<Album>, Self::Error>> + Send;

    /// Fetch a page of the user's saved playlists.
    ///
    /// Returns `(playlists, total_count)`.
    fn saved_playlists(
        &self,
        offset: u32,
        limit: u32,
    ) -> impl Future<Output = Result<(Vec<Playlist>, u32), Self::Error>> + Send;

    /// Fetch the tracks in a playlist.
    fn playlist_tracks(
        &self,
        playlist_id: &PlaylistId,
    ) -> impl Future<Output = Result<Vec<Track>, Self::Error>> + Send;
}

// Blanket impls for Arc<P> — allows providers wrapped in Arc to be
// used directly with Server, Daemon, and handler functions.

impl<P: PlaybackProvider> PlaybackProvider for Arc<P> {
    type Error = P::Error;

    fn play(&self) -> impl Future<Output = Result<(), Self::Error>> + Send {
        (**self).play()
    }

    fn pause(&self) -> impl Future<Output = Result<(), Self::Error>> + Send {
        (**self).pause()
    }

    fn next(&self) -> impl Future<Output = Result<(), Self::Error>> + Send {
        (**self).next()
    }

    fn previous(&self) -> impl Future<Output = Result<(), Self::Error>> + Send {
        (**self).previous()
    }

    fn seek(
        &self,
        position: std::time::Duration,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send {
        (**self).seek(position)
    }

    fn set_volume(&self, volume: Volume) -> impl Future<Output = Result<(), Self::Error>> + Send {
        (**self).set_volume(volume)
    }

    fn set_shuffle(
        &self,
        shuffle: ShuffleState,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send {
        (**self).set_shuffle(shuffle)
    }

    fn set_repeat(&self, mode: RepeatMode) -> impl Future<Output = Result<(), Self::Error>> + Send {
        (**self).set_repeat(mode)
    }

    fn state(&self) -> impl Future<Output = Result<PlayState, Self::Error>> + Send {
        (**self).state()
    }

    fn devices(&self) -> impl Future<Output = Result<Vec<DeviceInfo>, Self::Error>> + Send {
        (**self).devices()
    }

    fn transfer(
        &self,
        device_id: &DeviceId,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send {
        (**self).transfer(device_id)
    }

    fn play_track(
        &self,
        track_id: &TrackId,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send {
        (**self).play_track(track_id)
    }
}

impl<P: MusicProvider> MusicProvider for Arc<P> {
    type Error = P::Error;

    fn search(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<SearchResults, Self::Error>> + Send {
        (**self).search(query)
    }

    fn queue(&self) -> impl Future<Output = Result<Vec<Track>, Self::Error>> + Send {
        (**self).queue()
    }
}

impl<P: LibraryProvider> LibraryProvider for Arc<P> {
    type Error = P::Error;

    fn saved_tracks(
        &self,
        offset: u32,
        limit: u32,
    ) -> impl Future<Output = Result<(Vec<Track>, u32), Self::Error>> + Send {
        (**self).saved_tracks(offset, limit)
    }

    fn saved_albums(
        &self,
        offset: u32,
        limit: u32,
    ) -> impl Future<Output = Result<(Vec<Album>, u32), Self::Error>> + Send {
        (**self).saved_albums(offset, limit)
    }

    fn album_tracks(
        &self,
        album_id: &AlbumId,
    ) -> impl Future<Output = Result<Vec<Track>, Self::Error>> + Send {
        (**self).album_tracks(album_id)
    }

    fn artist_albums(
        &self,
        artist_id: &ArtistId,
    ) -> impl Future<Output = Result<Vec<Album>, Self::Error>> + Send {
        (**self).artist_albums(artist_id)
    }

    fn saved_playlists(
        &self,
        offset: u32,
        limit: u32,
    ) -> impl Future<Output = Result<(Vec<Playlist>, u32), Self::Error>> + Send {
        (**self).saved_playlists(offset, limit)
    }

    fn playlist_tracks(
        &self,
        playlist_id: &PlaylistId,
    ) -> impl Future<Output = Result<Vec<Track>, Self::Error>> + Send {
        (**self).playlist_tracks(playlist_id)
    }
}
