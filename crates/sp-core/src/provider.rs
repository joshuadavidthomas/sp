use std::future::Future;

use crate::DeviceId;
use crate::DeviceInfo;
use crate::PlayState;
use crate::RepeatMode;
use crate::ShuffleState;
use crate::Track;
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
}

/// Browses and searches a music library.
pub trait MusicProvider: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;

    fn search(&self, query: &str) -> impl Future<Output = Result<Vec<Track>, Self::Error>> + Send;
    fn queue(&self) -> impl Future<Output = Result<Vec<Track>, Self::Error>> + Send;
}
