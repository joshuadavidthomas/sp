use std::path::Path;
use std::path::PathBuf;

use librespot::core::Session;
use librespot::core::SessionConfig;
use librespot::core::authentication::Credentials;
use librespot::core::cache::Cache;
use librespot::oauth::OAuthClientBuilder;
use tracing::debug;
use tracing::info;

use crate::SpotifyError;

const REDIRECT_URI: &str = "http://127.0.0.1:8898/callback";

const SCOPES: &[&str] = &[
    "user-modify-playback-state",
    "user-read-playback-state",
    "user-read-currently-playing",
    "user-library-read",
    "user-library-modify",
    "playlist-read-private",
    "playlist-read-collaborative",
    "streaming",
];

/// Manages Spotify authentication, combining librespot-oauth for the initial
/// PKCE flow with librespot's credential caching for subsequent launches.
pub struct SpotifyAuth {
    client_id: String,
    data_dir: PathBuf,
}

impl SpotifyAuth {
    /// Create a new auth manager.
    ///
    /// `client_id` is the Spotify Developer app client ID.
    /// `data_dir` is typically `$XDG_DATA_HOME/sp/spotify/`.
    #[must_use]
    pub fn new(client_id: String, data_dir: PathBuf) -> Self {
        Self {
            client_id,
            data_dir,
        }
    }

    /// Run the OAuth PKCE flow: opens a browser, waits for the redirect,
    /// exchanges the code for tokens, and caches librespot stored credentials.
    ///
    /// # Errors
    ///
    /// Returns [`SpotifyError::OAuth`] if the flow fails, or
    /// [`SpotifyError::Librespot`] if the session connection fails.
    pub async fn login(&self) -> Result<Session, SpotifyError> {
        let oauth_client = OAuthClientBuilder::new(&self.client_id, REDIRECT_URI, SCOPES.to_vec())
            .open_in_browser()
            .build()
            .map_err(|e| SpotifyError::OAuth {
                reason: e.to_string(),
            })?;

        info!("starting OAuth PKCE flow — a browser window should open");

        let token =
            oauth_client
                .get_access_token_async()
                .await
                .map_err(|e| SpotifyError::OAuth {
                    reason: e.to_string(),
                })?;

        info!("OAuth token received, connecting librespot session");

        let cache = self.make_cache()?;
        let session = Session::new(SessionConfig::default(), Some(cache));
        let credentials = Credentials::with_access_token(&token.access_token);

        // Connect and store the resulting reusable credentials.
        session.connect(credentials, true).await?;

        debug!("librespot session connected and credentials cached");

        // Also persist the OAuth refresh token for rspotify token refreshes.
        self.save_refresh_token(&token.refresh_token)?;

        Ok(session)
    }

    /// Connect using cached stored credentials (no browser needed).
    ///
    /// # Errors
    ///
    /// Returns [`SpotifyError::NotAuthenticated`] if no cached credentials exist,
    /// or [`SpotifyError::Librespot`] if the connection fails.
    pub async fn connect_cached(&self) -> Result<Session, SpotifyError> {
        let cache = self.make_cache()?;
        let credentials = cache.credentials().ok_or(SpotifyError::NotAuthenticated)?;

        debug!(
            "found cached credentials for {:?}",
            credentials.username.as_deref().unwrap_or("<unknown>")
        );

        let session = Session::new(SessionConfig::default(), Some(cache));
        session.connect(credentials, true).await?;

        info!("librespot session connected from cached credentials");
        Ok(session)
    }

    /// Remove cached credentials and refresh token.
    ///
    /// # Errors
    ///
    /// Returns [`SpotifyError::Io`] if the files cannot be deleted.
    pub fn logout(&self) -> Result<(), SpotifyError> {
        let creds_path = self.data_dir.join("credentials.json");
        let token_path = self.data_dir.join("refresh_token");

        if creds_path.exists() {
            std::fs::remove_file(&creds_path)?;
            debug!("removed {}", creds_path.display());
        }

        if token_path.exists() {
            std::fs::remove_file(&token_path)?;
            debug!("removed {}", token_path.display());
        }

        info!("logged out — cached credentials removed");
        Ok(())
    }

    /// Return the cached username, if authenticated.
    #[must_use]
    pub fn username(&self) -> Option<String> {
        let cache = self.make_cache().ok()?;
        let creds = cache.credentials()?;
        creds.username
    }

    /// Load the cached OAuth refresh token, if present.
    #[must_use]
    pub fn refresh_token(&self) -> Option<String> {
        let path = self.data_dir.join("refresh_token");
        std::fs::read_to_string(path).ok()
    }

    fn make_cache(&self) -> Result<Cache, SpotifyError> {
        let creds_dir = &self.data_dir;
        let volume_dir = &self.data_dir;
        let audio_dir = self.data_dir.join("audio");

        Cache::new(
            Some(creds_dir),
            Some(volume_dir),
            Some(&audio_dir),
            Some(50_000_000), // 50 MB audio cache
        )
        .map_err(Into::into)
    }

    fn save_refresh_token(&self, token: &str) -> Result<(), SpotifyError> {
        let path = self.data_dir.join("refresh_token");
        ensure_dir(path.parent().expect("refresh_token has a parent dir"))?;
        std::fs::write(&path, token)?;

        // Restrict permissions on Unix.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        }

        Ok(())
    }
}

fn ensure_dir(path: &Path) -> Result<(), SpotifyError> {
    if !path.exists() {
        std::fs::create_dir_all(path)?;
    }
    Ok(())
}
