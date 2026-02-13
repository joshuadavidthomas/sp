/// Errors produced by the Spotify provider.
#[derive(Debug, thiserror::Error)]
pub enum SpotifyError {
    #[error("not authenticated — run `sp auth login` first")]
    NotAuthenticated,

    #[error("authentication failed: {reason}")]
    AuthFailed { reason: String },

    #[error("librespot error: {source}")]
    Librespot {
        #[source]
        source: librespot::core::Error,
    },

    #[error("oauth error: {reason}")]
    OAuth { reason: String },

    #[error("web API error: {reason}")]
    WebApi { reason: String },

    #[error("no audio backend found for {name:?}")]
    NoAudioBackend { name: Option<String> },

    #[error("mixer error: {reason}")]
    Mixer { reason: String },

    #[error("playback not active")]
    NoPlayback,

    #[error("io error: {source}")]
    Io {
        #[from]
        source: std::io::Error,
    },
}

impl From<librespot::core::Error> for SpotifyError {
    fn from(source: librespot::core::Error) -> Self {
        Self::Librespot { source }
    }
}
