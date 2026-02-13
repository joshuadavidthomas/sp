use std::sync::Arc;
use std::time::Duration;

use librespot::connect::ConnectConfig;
use librespot::connect::Spirc;
use librespot::core::Session;
use librespot::playback::audio_backend;
use librespot::playback::config::AudioFormat;
use librespot::playback::config::PlayerConfig;
use librespot::playback::mixer;
use librespot::playback::mixer::Mixer;
use librespot::playback::mixer::MixerConfig;
use librespot::playback::player::Player;
use rspotify::AuthCodePkceSpotify;
use rspotify::Token;
use rspotify::model::AdditionalType;
use rspotify::model::PlayableItem;
use rspotify::model::SearchType;
use rspotify::prelude::BaseClient;
use rspotify::prelude::OAuthClient;
use sp_core::AuthProvider;
use sp_core::AuthStatus;
use sp_core::DeviceInfo;
use sp_core::MusicProvider;
use sp_core::PlayState;
use sp_core::PlaybackProvider;
use sp_core::RepeatMode;
use sp_core::Track;
use tokio::sync::Mutex;
use tracing::debug;
use tracing::info;

use crate::SpotifyError;
use crate::auth::SpotifyAuth;
use crate::convert;

/// Configuration for the Spotify provider.
#[derive(Debug, Clone)]
pub struct SpotifyConfig {
    pub device_name: String,
    pub audio_backend: Option<String>,
    pub bitrate: librespot::playback::config::Bitrate,
}

impl Default for SpotifyConfig {
    fn default() -> Self {
        Self {
            device_name: "sptui".to_string(),
            audio_backend: None,
            bitrate: librespot::playback::config::Bitrate::Bitrate160,
        }
    }
}

/// Top-level Spotify provider. Owns auth, the librespot session/player/spirc,
/// and the rspotify Web API client.
pub struct SpotifyProvider {
    auth: SpotifyAuth,
    config: SpotifyConfig,
    inner: Mutex<Option<SpotifyRuntime>>,
}

/// Runtime state created after authentication.
struct SpotifyRuntime {
    session: Session,
    _player: Arc<Player>,
    spirc: Spirc,
    rspotify: AuthCodePkceSpotify,
    _mixer: Arc<dyn Mixer>,
}

impl SpotifyProvider {
    /// Create a new provider. Nothing is connected yet — call
    /// [`AuthProvider::login`] or [`SpotifyProvider::start`] first.
    #[must_use]
    pub fn new(auth: SpotifyAuth, config: SpotifyConfig) -> Self {
        Self {
            auth,
            config,
            inner: Mutex::new(None),
        }
    }

    /// Start the full playback stack using cached credentials.
    ///
    /// 1. Connect the librespot session with cached credentials.
    /// 2. Create the audio player and mixer.
    /// 3. Register as a Spotify Connect device (Spirc).
    ///
    /// # Errors
    ///
    /// Returns [`SpotifyError`] if credentials are missing or
    /// any component fails to initialize.
    pub async fn start(&self) -> Result<(), SpotifyError> {
        let session = self.auth.connect_cached().await?;
        self.init_runtime(session).await
    }

    async fn init_runtime(&self, session: Session) -> Result<(), SpotifyError> {
        let backend_name = self.config.audio_backend.clone();
        let sink_builder = audio_backend::find(backend_name.clone())
            .ok_or(SpotifyError::NoAudioBackend { name: backend_name })?;

        let mixer_fn = mixer::find(None).ok_or_else(|| SpotifyError::Mixer {
            reason: "no mixer available".to_string(),
        })?;

        let mixer_instance = mixer_fn(MixerConfig::default()).map_err(|e| SpotifyError::Mixer {
            reason: e.to_string(),
        })?;

        let player_config = PlayerConfig {
            bitrate: self.config.bitrate,
            gapless: true,
            ..PlayerConfig::default()
        };

        let volume_getter = mixer_instance.get_soft_volume();
        let player = Player::new(player_config, session.clone(), volume_getter, move || {
            sink_builder(None, AudioFormat::default())
        });

        let connect_config = ConnectConfig {
            name: self.config.device_name.clone(),
            ..ConnectConfig::default()
        };

        let credentials = session
            .cache()
            .and_then(|c| c.credentials())
            .ok_or(SpotifyError::NotAuthenticated)?;

        let (spirc, spirc_task) = Spirc::new(
            connect_config,
            session.clone(),
            credentials,
            player.clone(),
            mixer_instance.clone(),
        )
        .await?;

        tokio::spawn(spirc_task);
        info!(
            "Spotify Connect device '{}' registered",
            self.config.device_name
        );

        let rspotify = self.make_rspotify_client(&session).await?;

        let mut guard = self.inner.lock().await;
        *guard = Some(SpotifyRuntime {
            session,
            _player: player,
            spirc,
            rspotify,
            _mixer: mixer_instance,
        });

        Ok(())
    }

    async fn make_rspotify_client(
        &self,
        session: &Session,
    ) -> Result<AuthCodePkceSpotify, SpotifyError> {
        let scopes = "user-read-playback-state,user-modify-playback-state,user-read-currently-playing,user-library-read,playlist-read-private,playlist-read-collaborative";
        let tp = session.token_provider();
        let token_data = tp
            .get_token(scopes)
            .await
            .map_err(|e| SpotifyError::WebApi {
                reason: format!("failed to get token from librespot: {e}"),
            })?;

        let expires_secs = token_data.expires_in.as_secs().cast_signed();

        let token = Token {
            access_token: token_data.access_token.clone(),
            expires_in: chrono::Duration::seconds(expires_secs),
            expires_at: None,
            refresh_token: self.auth.refresh_token(),
            scopes: token_data.scopes.iter().map(ToString::to_string).collect(),
        };

        let client = AuthCodePkceSpotify::from_token(token);
        debug!("rspotify client initialized");
        Ok(client)
    }

    #[allow(clippy::needless_pass_by_value)] // used as map_err callback
    fn web_api_err(e: rspotify::ClientError) -> SpotifyError {
        SpotifyError::WebApi {
            reason: e.to_string(),
        }
    }
}

impl AuthProvider for SpotifyProvider {
    type Error = SpotifyError;

    async fn login(&self) -> Result<(), Self::Error> {
        let session = self.auth.login().await?;
        self.init_runtime(session).await
    }

    async fn logout(&self) -> Result<(), Self::Error> {
        let mut guard = self.inner.lock().await;
        if let Some(rt) = guard.take() {
            let _ = rt.spirc.shutdown();
            rt.session.shutdown();
        }
        self.auth.logout()
    }

    async fn status(&self) -> Result<AuthStatus, Self::Error> {
        match self.auth.username() {
            Some(username) => Ok(AuthStatus::Authenticated { username }),
            None => Ok(AuthStatus::NotAuthenticated),
        }
    }
}

impl PlaybackProvider for SpotifyProvider {
    type Error = SpotifyError;

    async fn play(&self) -> Result<(), Self::Error> {
        let guard = self.inner.lock().await;
        let rt = guard.as_ref().ok_or(SpotifyError::NotAuthenticated)?;
        rt.rspotify
            .resume_playback(None, None)
            .await
            .map_err(Self::web_api_err)
    }

    async fn pause(&self) -> Result<(), Self::Error> {
        let guard = self.inner.lock().await;
        let rt = guard.as_ref().ok_or(SpotifyError::NotAuthenticated)?;
        rt.rspotify
            .pause_playback(None)
            .await
            .map_err(Self::web_api_err)
    }

    async fn next(&self) -> Result<(), Self::Error> {
        let guard = self.inner.lock().await;
        let rt = guard.as_ref().ok_or(SpotifyError::NotAuthenticated)?;
        rt.rspotify
            .next_track(None)
            .await
            .map_err(Self::web_api_err)
    }

    async fn previous(&self) -> Result<(), Self::Error> {
        let guard = self.inner.lock().await;
        let rt = guard.as_ref().ok_or(SpotifyError::NotAuthenticated)?;
        rt.rspotify
            .previous_track(None)
            .await
            .map_err(Self::web_api_err)
    }

    async fn seek(&self, position: Duration) -> Result<(), Self::Error> {
        let guard = self.inner.lock().await;
        let rt = guard.as_ref().ok_or(SpotifyError::NotAuthenticated)?;
        let chrono_pos =
            chrono::Duration::milliseconds(i64::try_from(position.as_millis()).unwrap_or(i64::MAX));
        rt.rspotify
            .seek_track(chrono_pos, None)
            .await
            .map_err(Self::web_api_err)
    }

    async fn set_volume(&self, volume: u8) -> Result<(), Self::Error> {
        let guard = self.inner.lock().await;
        let rt = guard.as_ref().ok_or(SpotifyError::NotAuthenticated)?;
        rt.rspotify
            .volume(volume, None)
            .await
            .map_err(Self::web_api_err)
    }

    async fn set_shuffle(&self, shuffle: bool) -> Result<(), Self::Error> {
        let guard = self.inner.lock().await;
        let rt = guard.as_ref().ok_or(SpotifyError::NotAuthenticated)?;
        rt.rspotify
            .shuffle(shuffle, None)
            .await
            .map_err(Self::web_api_err)
    }

    async fn set_repeat(&self, mode: RepeatMode) -> Result<(), Self::Error> {
        let guard = self.inner.lock().await;
        let rt = guard.as_ref().ok_or(SpotifyError::NotAuthenticated)?;
        rt.rspotify
            .repeat(convert::repeat_mode_to_rspotify(mode), None)
            .await
            .map_err(Self::web_api_err)
    }

    async fn state(&self) -> Result<PlayState, Self::Error> {
        let guard = self.inner.lock().await;
        let rt = guard.as_ref().ok_or(SpotifyError::NotAuthenticated)?;

        let additional = [AdditionalType::Track];
        let ctx = rt
            .rspotify
            .current_playback(None, Some(&additional))
            .await
            .map_err(Self::web_api_err)?;

        match ctx {
            Some(state) => Ok(convert::convert_play_state(&state)),
            None => Ok(PlayState {
                track: None,
                playing: false,
                progress: Duration::ZERO,
                shuffle: false,
                repeat: RepeatMode::Off,
                volume: 0,
            }),
        }
    }

    async fn devices(&self) -> Result<Vec<DeviceInfo>, Self::Error> {
        let guard = self.inner.lock().await;
        let rt = guard.as_ref().ok_or(SpotifyError::NotAuthenticated)?;
        let devs = rt.rspotify.device().await.map_err(Self::web_api_err)?;
        Ok(devs.iter().map(convert::convert_device).collect())
    }

    async fn transfer(&self, device_id: &str) -> Result<(), Self::Error> {
        let guard = self.inner.lock().await;
        let rt = guard.as_ref().ok_or(SpotifyError::NotAuthenticated)?;
        rt.rspotify
            .transfer_playback(device_id, Some(true))
            .await
            .map_err(Self::web_api_err)
    }
}

impl MusicProvider for SpotifyProvider {
    type Error = SpotifyError;

    async fn search(&self, query: &str) -> Result<Vec<Track>, Self::Error> {
        let guard = self.inner.lock().await;
        let rt = guard.as_ref().ok_or(SpotifyError::NotAuthenticated)?;

        let results = rt
            .rspotify
            .search(query, SearchType::Track, None, None, Some(20), None)
            .await
            .map_err(Self::web_api_err)?;

        if let rspotify::model::SearchResult::Tracks(page) = results {
            Ok(page.items.iter().map(convert::convert_full_track).collect())
        } else {
            Ok(Vec::new())
        }
    }

    async fn queue(&self) -> Result<Vec<Track>, Self::Error> {
        let guard = self.inner.lock().await;
        let rt = guard.as_ref().ok_or(SpotifyError::NotAuthenticated)?;

        let q = rt
            .rspotify
            .current_user_queue()
            .await
            .map_err(Self::web_api_err)?;

        Ok(q.queue
            .iter()
            .filter_map(|item| match item {
                PlayableItem::Track(t) => Some(convert::convert_full_track(t)),
                PlayableItem::Episode(_) | PlayableItem::Unknown(_) => None,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_default_device_name() {
        let config = SpotifyConfig::default();
        assert_eq!(config.device_name, "sptui");
    }

    #[test]
    fn config_default_no_audio_backend() {
        let config = SpotifyConfig::default();
        assert!(config.audio_backend.is_none());
    }

    #[test]
    fn config_default_bitrate() {
        let config = SpotifyConfig::default();
        assert!(matches!(
            config.bitrate,
            librespot::playback::config::Bitrate::Bitrate160
        ));
    }
}
