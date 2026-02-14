/// Errors produced by the Spotify provider.
///
/// Several variants carry `{ reason: String }` because the underlying
/// errors from rspotify and librespot are opaque strings or complex
/// foreign types we don't want in our public API. When concrete
/// recovery patterns emerge (e.g., retry on rate limit, re-auth on
/// token expiry), replace the relevant String variants with structured
/// data that callers can match on programmatically.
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

    #[error("{}", format_no_audio_backend(name.as_deref()))]
    NoAudioBackend { name: Option<String> },

    #[error("mixer error: {reason}")]
    Mixer { reason: String },

    #[error("nothing is playing — start playback from Spotify on any device, then try again")]
    NoPlayback,

    #[error("io error: {source}")]
    Io {
        #[from]
        source: std::io::Error,
    },
}

fn format_no_audio_backend(name: Option<&str>) -> String {
    match name {
        Some(n) => format!("no audio backend found: {n}"),
        None => "no audio backend found".to_string(),
    }
}

impl From<librespot::core::Error> for SpotifyError {
    fn from(source: librespot::core::Error) -> Self {
        Self::Librespot { source }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_not_authenticated() {
        let err = SpotifyError::NotAuthenticated;
        assert_eq!(
            err.to_string(),
            "not authenticated — run `sp auth login` first"
        );
    }

    #[test]
    fn display_auth_failed() {
        let err = SpotifyError::AuthFailed {
            reason: "bad credentials".to_string(),
        };
        assert_eq!(err.to_string(), "authentication failed: bad credentials");
    }

    #[test]
    fn display_oauth() {
        let err = SpotifyError::OAuth {
            reason: "timeout".to_string(),
        };
        assert_eq!(err.to_string(), "oauth error: timeout");
    }

    #[test]
    fn display_web_api() {
        let err = SpotifyError::WebApi {
            reason: "rate limited".to_string(),
        };
        assert_eq!(err.to_string(), "web API error: rate limited");
    }

    #[test]
    fn display_no_audio_backend_named() {
        let err = SpotifyError::NoAudioBackend {
            name: Some("jack".to_string()),
        };
        assert_eq!(err.to_string(), "no audio backend found: jack");
    }

    #[test]
    fn display_no_audio_backend_none() {
        let err = SpotifyError::NoAudioBackend { name: None };
        assert_eq!(err.to_string(), "no audio backend found");
    }

    #[test]
    fn display_mixer() {
        let err = SpotifyError::Mixer {
            reason: "no mixer available".to_string(),
        };
        assert_eq!(err.to_string(), "mixer error: no mixer available");
    }

    #[test]
    fn display_no_playback() {
        let err = SpotifyError::NoPlayback;
        assert_eq!(
            err.to_string(),
            "nothing is playing — start playback from Spotify on any device, then try again"
        );
    }

    #[test]
    fn display_io() {
        let io_err = std::io::Error::new(std::io::ErrorKind::NotFound, "file gone");
        let err = SpotifyError::Io { source: io_err };
        assert_eq!(err.to_string(), "io error: file gone");
    }

    #[test]
    fn io_error_converts_via_from() {
        let io_err = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        let err: SpotifyError = io_err.into();
        assert!(matches!(err, SpotifyError::Io { .. }));
    }

    #[test]
    fn librespot_error_converts_via_from() {
        let librespot_err = librespot::core::Error::new(
            librespot::core::error::ErrorKind::Unauthenticated,
            "session expired",
        );
        let err: SpotifyError = librespot_err.into();
        assert!(matches!(err, SpotifyError::Librespot { .. }));
        assert!(err.to_string().contains("session expired"));
    }
}
