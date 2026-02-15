use std::future::Future;
use std::sync::Arc;

use crate::DeviceId;
use crate::DeviceInfo;
use crate::PlayState;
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
