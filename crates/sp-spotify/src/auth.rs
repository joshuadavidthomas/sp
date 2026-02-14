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

pub(crate) const REDIRECT_URI: &str = "http://127.0.0.1:8898/callback";

pub(crate) const SCOPES: &[&str] = &[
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
    /// Returns an **unconnected** session and the cached stored credentials.
    /// A temporary session is connected during the flow to exchange the OAuth
    /// token for reusable stored credentials, then shut down. The returned
    /// session is fresh so that [`Spirc::new`] can register listeners before
    /// connecting.
    ///
    /// # Errors
    ///
    /// Returns [`SpotifyError::OAuth`] if the flow fails, or
    /// [`SpotifyError::Librespot`] if the session connection fails.
    pub async fn login(&self) -> Result<(Session, Credentials), SpotifyError> {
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

        // Connect a temporary session to exchange the OAuth access token for
        // reusable stored credentials that get written to the cache.
        let cache = self.make_cache()?;
        let temp_session = Session::new(SessionConfig::default(), Some(cache));
        let oauth_credentials = Credentials::with_access_token(&token.access_token);

        temp_session.connect(oauth_credentials, true).await?;

        debug!("librespot session connected and credentials cached");

        temp_session.shutdown();

        // Persist the OAuth refresh token for rspotify token refreshes.
        self.save_refresh_token(&token.refresh_token)?;

        // Build a fresh unconnected session with the now-cached stored
        // credentials. Spirc::new() will connect it after registering
        // its message listeners.
        let cache = self.make_cache()?;
        let stored_credentials = cache.credentials().ok_or(SpotifyError::NotAuthenticated)?;
        let session = Session::new(SessionConfig::default(), Some(cache));

        Ok((session, stored_credentials))
    }

    /// Prepare a session from cached stored credentials (no browser needed).
    ///
    /// Returns an **unconnected** session and the cached credentials.
    /// The caller (typically [`Spirc::new`]) is responsible for calling
    /// `session.connect()` — Spirc must register its message listeners
    /// before the session connects.
    ///
    /// # Errors
    ///
    /// Returns [`SpotifyError::NotAuthenticated`] if no cached credentials exist,
    /// or [`SpotifyError::Io`] if the cache directory cannot be created.
    pub fn prepare_cached(&self) -> Result<(Session, Credentials), SpotifyError> {
        let cache = self.make_cache()?;
        let credentials = cache.credentials().ok_or(SpotifyError::NotAuthenticated)?;

        debug!(
            "found cached credentials for {:?}",
            credentials.username.as_deref().unwrap_or("<unknown>")
        );

        let session = Session::new(SessionConfig::default(), Some(cache));

        info!("librespot session prepared from cached credentials");
        Ok((session, credentials))
    }

    /// Remove cached credentials and refresh token.
    ///
    /// Uses synchronous file I/O — acceptable because the files are
    /// tiny (< 1 KB) and this runs at most once per session. Switch
    /// to `tokio::fs` if this ever becomes a hot path.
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

    /// The Spotify Developer app client ID.
    #[must_use]
    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    /// The data directory for this provider.
    #[must_use]
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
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

    /// Synchronous file I/O — same rationale as [`logout`](Self::logout).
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

#[cfg(test)]
mod tests {
    use super::*;

    fn test_auth(dir: &std::path::Path) -> SpotifyAuth {
        SpotifyAuth::new("test-client-id".to_string(), dir.to_path_buf())
    }

    #[test]
    fn refresh_token_returns_none_when_file_missing() {
        let dir = tempfile::tempdir().unwrap();
        let auth = test_auth(dir.path());
        assert!(auth.refresh_token().is_none());
    }

    #[test]
    fn refresh_token_reads_from_file() {
        let dir = tempfile::tempdir().unwrap();
        let token_path = dir.path().join("refresh_token");
        std::fs::write(&token_path, "my-refresh-token").unwrap();

        let auth = test_auth(dir.path());
        assert_eq!(auth.refresh_token().unwrap(), "my-refresh-token");
    }

    #[test]
    fn logout_removes_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let creds_path = dir.path().join("credentials.json");
        let token_path = dir.path().join("refresh_token");

        std::fs::write(&creds_path, r#"{"username":"test"}"#).unwrap();
        std::fs::write(&token_path, "some-token").unwrap();

        assert!(creds_path.exists());
        assert!(token_path.exists());

        let auth = test_auth(dir.path());
        auth.logout().unwrap();

        assert!(!creds_path.exists());
        assert!(!token_path.exists());
    }

    #[test]
    fn logout_succeeds_when_files_dont_exist() {
        let dir = tempfile::tempdir().unwrap();
        let auth = test_auth(dir.path());
        // Should not error even though no files exist
        auth.logout().unwrap();
    }

    #[test]
    fn username_returns_none_when_no_cached_credentials() {
        let dir = tempfile::tempdir().unwrap();
        let auth = test_auth(dir.path());
        assert!(auth.username().is_none());
    }
}
