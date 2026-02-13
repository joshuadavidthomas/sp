use serde::Deserialize;
use serde::Serialize;
use sp_core::DeviceInfo;
use sp_core::PlayState;
use sp_core::Track;

/// Daemon-to-client response payloads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum Response {
    Ok,
    Pong,
    State(PlayState),
    Devices(Vec<DeviceInfo>),
    SearchResults(Vec<Track>),
    Queue(Vec<Track>),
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
    DeviceNotFound { device_id: String },

    #[error("internal error: {reason}")]
    Internal { reason: String },
}
