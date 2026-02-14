use anyhow::Context;
use anyhow::Result;
use sp_spotify::SpotifyAuth;

use crate::config::Config;
use crate::paths;

/// A music provider that the binary knows how to authenticate.
///
/// Each variant wraps the provider-specific auth handle. The `sp`
/// binary is the composition root — it's the only place that knows
/// which provider crates are compiled in.
///
/// When a new provider (Plex, Jellyfin, local files) is added,
/// add a variant here and wire it into the match arms.
pub enum Provider {
    Spotify(SpotifyAuth),
}

impl Provider {
    /// Human-readable name shown in CLI output.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Spotify(_) => "Spotify",
        }
    }

    pub async fn login(&self) -> Result<()> {
        match self {
            Self::Spotify(auth) => {
                auth.login().await.context("Spotify login failed")?;
                Ok(())
            }
        }
    }

    pub fn logout(&self) -> Result<()> {
        match self {
            Self::Spotify(auth) => {
                auth.logout().context("Spotify logout failed")?;
                Ok(())
            }
        }
    }

    pub fn username(&self) -> Option<String> {
        match self {
            Self::Spotify(auth) => auth.username(),
        }
    }
}

/// Build the list of all available providers.
///
/// Right now there's only Spotify. When more providers are added,
/// they get appended here (gated behind feature flags or config).
pub fn available(config: &Config) -> Result<Vec<Provider>> {
    let data_dir = paths::spotify_data_dir()?;
    let auth = SpotifyAuth::new(config.client_id.clone(), data_dir);

    Ok(vec![Provider::Spotify(auth)])
}
