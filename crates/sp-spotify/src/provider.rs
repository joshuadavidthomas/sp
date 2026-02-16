use std::sync::Arc;
use std::sync::Mutex as StdMutex;
use std::time::Duration;

use librespot::connect::ConnectConfig;
use librespot::connect::Spirc;
use librespot::core::Session;
use librespot::core::authentication::Credentials;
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
use sp_core::Album;
use sp_core::AlbumId;
use sp_core::ArtistId;
use sp_core::AuthProvider;
use sp_core::AuthStatus;
use sp_core::DeviceId;
use sp_core::DeviceInfo;
use sp_core::LibraryProvider;
use sp_core::MusicProvider;
use sp_core::PlayState;
use sp_core::PlaybackProvider;
use sp_core::PlaybackStatus;
use sp_core::Playlist;
use sp_core::PlaylistId;
use sp_core::RepeatMode;
use sp_core::SearchResults;
use sp_core::ShuffleState;
use sp_core::Track;
use sp_core::TrackId;
use sp_core::Volume;
use sp_spectrum::RingBuffer;
use tokio::sync::Mutex;
use tracing::debug;
use tracing::info;

use crate::SpotifyError;
use crate::auth::SpotifyAuth;
use crate::convert;
use crate::sink::AnalysisSink;

/// Configuration for the Spotify provider.
///
/// Plain DTO with sensible defaults via [`Default`]. Validation of
/// user-provided values (e.g., from config files) happens at the
/// application config boundary before this struct is built. If
/// invariants are needed later, add a constructor and make fields
/// private.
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

/// Default ring buffer capacity: enough for several FFT windows of mono
/// samples (4 × 2048 = 8192). Librespot delivers stereo at 44.1 kHz, which
/// is downmixed to mono before pushing, so this holds ~186 ms of audio.
const RING_BUFFER_CAPACITY: usize = 8192;

/// Top-level Spotify provider. Owns auth, the librespot session/player/spirc,
/// and the rspotify Web API client.
pub struct SpotifyProvider {
    auth: SpotifyAuth,
    config: SpotifyConfig,
    inner: Mutex<Option<SpotifyRuntime>>,
    /// Shared ring buffer for spectrum analysis. Audio samples are pushed
    /// by [`AnalysisSink`] on the librespot audio thread; the daemon's
    /// spectrum task reads from it periodically.
    ring: Arc<StdMutex<RingBuffer>>,
}

/// Runtime state created after authentication.
struct SpotifyRuntime {
    session: Session,
    _player: Arc<Player>,
    spirc: Spirc,
    rspotify: AuthCodePkceSpotify,
    _mixer: Arc<dyn Mixer>,
    /// Our own Spirc device's ID (if discovered).
    self_device_id: Option<String>,
    /// The device currently targeted by playback commands. Defaults to
    /// our own Spirc device, but switches when the user transfers to
    /// another device.
    target_device_id: Option<String>,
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
            ring: Arc::new(StdMutex::new(RingBuffer::new(RING_BUFFER_CAPACITY))),
        }
    }

    /// Get a handle to the shared ring buffer for spectrum analysis.
    ///
    /// The daemon's spectrum task clones this handle to periodically read
    /// the latest audio samples and run FFT analysis.
    #[must_use]
    pub fn ring_buffer(&self) -> Arc<StdMutex<RingBuffer>> {
        Arc::clone(&self.ring)
    }

    /// Start the full playback stack using cached credentials.
    ///
    /// 1. Prepare an unconnected librespot session with cached credentials.
    /// 2. Create the audio player and mixer.
    /// 3. Register as a Spotify Connect device (Spirc), which connects the session.
    ///
    /// # Errors
    ///
    /// Returns [`SpotifyError`] if credentials are missing or
    /// any component fails to initialize.
    pub async fn start(&self) -> Result<(), SpotifyError> {
        let (session, credentials) = self.auth.prepare_cached()?;
        self.init_runtime(session, credentials).await
    }

    async fn init_runtime(
        &self,
        session: Session,
        credentials: Credentials,
    ) -> Result<(), SpotifyError> {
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
        let sink_volume_getter = mixer_instance.get_soft_volume();
        let ring = Arc::clone(&self.ring);
        let player = Player::new(player_config, session.clone(), volume_getter, move || {
            let inner = sink_builder(None, AudioFormat::default());
            Box::new(AnalysisSink::new(
                inner,
                Arc::clone(&ring),
                Some(sink_volume_getter),
            )) as Box<dyn librespot::playback::audio_backend::Sink>
        });

        let connect_config = ConnectConfig {
            name: self.config.device_name.clone(),
            ..ConnectConfig::default()
        };

        // Spirc::new() registers message listeners and then connects the
        // session itself. The session must be unconnected here — librespot's
        // Session uses a OnceLock for the connection channel, so calling
        // session.connect() twice on the same Session panics/errors.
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

        let rspotify = self.make_rspotify_client()?;

        // Discover our own device ID by polling the devices endpoint.
        // Spirc registration is async — the device may take a moment to appear.
        let device_id = self
            .discover_self_device_id(&rspotify, &self.config.device_name)
            .await;

        if let Some(ref id) = device_id {
            info!("discovered local device id: {id}");
            // Transfer playback to ourselves so all commands target
            // the local player from the start.
            if let Err(e) = rspotify
                .transfer_playback(id, Some(false))
                .await
                .map_err(Self::web_api_err)
            {
                debug!("initial transfer to self failed (ok if nothing is playing): {e}");
            }
        } else {
            debug!(
                "could not discover local device '{}' — playback commands \
                 will target the currently active Spotify device",
                self.config.device_name
            );
        }

        let mut guard = self.inner.lock().await;
        *guard = Some(SpotifyRuntime {
            session,
            _player: player,
            spirc,
            rspotify,
            _mixer: mixer_instance,
            self_device_id: device_id.clone(),
            target_device_id: device_id,
        });

        Ok(())
    }

    fn make_rspotify_client(&self) -> Result<AuthCodePkceSpotify, SpotifyError> {
        use crate::auth::REDIRECT_URI;
        use crate::auth::SCOPES;

        let refresh_token = self
            .auth
            .refresh_token()
            .ok_or(SpotifyError::NotAuthenticated)?;

        let creds = rspotify::Credentials::new_pkce(self.auth.client_id());

        let scopes = SCOPES.iter().map(|&s| String::from(s)).collect();

        let oauth = rspotify::OAuth {
            redirect_uri: REDIRECT_URI.to_string(),
            scopes,
            ..Default::default()
        };

        // Start with an expired token so rspotify refreshes on first use.
        // The refresh_token is the only thing that matters here.
        let token = Token {
            access_token: String::new(),
            expires_in: chrono::Duration::zero(),
            expires_at: Some(chrono::Utc::now() - chrono::Duration::hours(1)),
            refresh_token: Some(refresh_token),
            scopes: oauth.scopes.clone(),
        };

        // Persist new refresh tokens after each token refresh (PKCE
        // refresh tokens are single-use — each refresh returns a new one).
        let data_dir = self.auth.data_dir().to_path_buf();
        let callback = rspotify::TokenCallback(Box::new(move |token: Token| {
            if let Some(new_refresh) = &token.refresh_token {
                let path = data_dir.join("refresh_token");
                std::fs::write(&path, new_refresh).map_err(|e| {
                    rspotify::CallbackError::CustomizedError(format!(
                        "failed to persist refresh token: {e}"
                    ))
                })?;

                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
                        .map_err(|e| {
                            rspotify::CallbackError::CustomizedError(format!(
                                "failed to set refresh token permissions: {e}"
                            ))
                        })?;
                }
            }
            Ok(())
        }));

        let config = rspotify::Config {
            token_callback_fn: Arc::new(Some(callback)),
            ..Default::default()
        };

        let client = AuthCodePkceSpotify::from_token_with_config(token, creds, oauth, config);
        debug!("rspotify client initialized with OAuth refresh token");
        Ok(client)
    }

    /// Clone the rspotify client from the runtime, dropping the lock
    /// before any `.await` calls. This avoids holding the mutex across
    /// async I/O operations.
    /// Poll the Spotify devices endpoint until our Spirc device appears.
    ///
    /// Spirc registration is asynchronous — the device may take a few
    /// seconds to show up in the API. Retries up to 5 times with 1-second
    /// delays.
    async fn discover_self_device_id(
        &self,
        client: &AuthCodePkceSpotify,
        device_name: &str,
    ) -> Option<String> {
        for attempt in 1..=5 {
            tokio::time::sleep(Duration::from_secs(1)).await;
            match client.device().await {
                Ok(devices) => {
                    if let Some(dev) = devices.iter().find(|d| d.name == device_name) {
                        return dev.id.clone();
                    }
                    debug!(
                        "attempt {attempt}/5: device '{device_name}' not yet visible \
                         ({} devices found)",
                        devices.len()
                    );
                }
                Err(e) => {
                    debug!("attempt {attempt}/5: device list request failed: {e}");
                }
            }
        }
        None
    }

    /// Get the device ID to pass to Web API calls.
    ///
    /// Returns the currently targeted device — our own Spirc device by
    /// default, or whatever device the user last transferred to.
    async fn target_device_id(&self) -> Option<String> {
        let guard = self.inner.lock().await;
        guard.as_ref().and_then(|rt| rt.target_device_id.clone())
    }

    /// Check whether the current target device is our own Spirc device.
    ///
    /// When true, playback commands can go through the local Spirc
    /// instead of the Web API for lower latency.
    async fn is_targeting_self(&self) -> bool {
        let guard = self.inner.lock().await;
        match guard.as_ref() {
            Some(rt) => rt.target_device_id == rt.self_device_id,
            None => false,
        }
    }

    async fn rspotify_client(&self) -> Result<AuthCodePkceSpotify, SpotifyError> {
        let guard = self.inner.lock().await;
        let rt = guard.as_ref().ok_or(SpotifyError::NotAuthenticated)?;
        Ok(rt.rspotify.clone())
        // guard dropped here — lock released before any web API calls
    }

    #[allow(clippy::needless_pass_by_value)] // used as map_err callback
    fn web_api_err(e: rspotify::ClientError) -> SpotifyError {
        if is_not_found(&e) {
            return SpotifyError::NoPlayback;
        }
        SpotifyError::WebApi {
            reason: e.to_string(),
        }
    }
}

impl AuthProvider for SpotifyProvider {
    type Error = SpotifyError;

    async fn login(&self) -> Result<(), Self::Error> {
        let (session, credentials) = self.auth.login().await?;
        self.init_runtime(session, credentials).await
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
        let client = self.rspotify_client().await?;
        let dev = self.target_device_id().await;
        client
            .resume_playback(dev.as_deref(), None)
            .await
            .map_err(Self::web_api_err)
    }

    async fn pause(&self) -> Result<(), Self::Error> {
        let client = self.rspotify_client().await?;
        let dev = self.target_device_id().await;
        client
            .pause_playback(dev.as_deref())
            .await
            .map_err(Self::web_api_err)
    }

    async fn next(&self) -> Result<(), Self::Error> {
        let client = self.rspotify_client().await?;
        let dev = self.target_device_id().await;
        client
            .next_track(dev.as_deref())
            .await
            .map_err(Self::web_api_err)
    }

    async fn previous(&self) -> Result<(), Self::Error> {
        let client = self.rspotify_client().await?;
        let dev = self.target_device_id().await;
        client
            .previous_track(dev.as_deref())
            .await
            .map_err(Self::web_api_err)
    }

    async fn seek(&self, position: Duration) -> Result<(), Self::Error> {
        let client = self.rspotify_client().await?;
        let dev = self.target_device_id().await;
        let chrono_pos =
            chrono::Duration::milliseconds(i64::try_from(position.as_millis()).unwrap_or(i64::MAX));
        client
            .seek_track(chrono_pos, dev.as_deref())
            .await
            .map_err(Self::web_api_err)
    }

    async fn set_volume(&self, volume: Volume) -> Result<(), Self::Error> {
        if self.is_targeting_self().await {
            // Use Spirc for instant local volume — sets the software mixer
            // immediately and syncs with Spotify through the Connect protocol.
            // No Web API round trip required.
            let spirc_volume = volume_to_spirc(volume);
            let guard = self.inner.lock().await;
            let rt = guard.as_ref().ok_or(SpotifyError::NotAuthenticated)?;
            rt.spirc
                .set_volume(spirc_volume)
                .map_err(|e| SpotifyError::Librespot { source: e })?;
            Ok(())
        } else {
            // Targeting a remote device — must use the Web API.
            let client = self.rspotify_client().await?;
            let dev = self.target_device_id().await;
            client
                .volume(volume.get(), dev.as_deref())
                .await
                .map_err(Self::web_api_err)
        }
    }

    async fn set_shuffle(&self, shuffle: ShuffleState) -> Result<(), Self::Error> {
        let client = self.rspotify_client().await?;
        let dev = self.target_device_id().await;
        client
            .shuffle(shuffle.is_on(), dev.as_deref())
            .await
            .map_err(Self::web_api_err)
    }

    async fn set_repeat(&self, mode: RepeatMode) -> Result<(), Self::Error> {
        let client = self.rspotify_client().await?;
        let dev = self.target_device_id().await;
        client
            .repeat(convert::repeat_mode_to_rspotify(mode), dev.as_deref())
            .await
            .map_err(Self::web_api_err)
    }

    async fn state(&self) -> Result<PlayState, Self::Error> {
        let client = self.rspotify_client().await?;

        let additional = [AdditionalType::Track];
        let ctx = client
            .current_playback(None, Some(&additional))
            .await
            .map_err(Self::web_api_err)?;

        match ctx {
            Some(state) => Ok(convert::convert_play_state(&state)),
            None => Ok(PlayState {
                track: None,
                status: PlaybackStatus::Paused,
                progress: Duration::ZERO,
                shuffle: ShuffleState::Off,
                repeat: RepeatMode::Off,
                volume: Volume::new(0),
            }),
        }
    }

    async fn devices(&self) -> Result<Vec<DeviceInfo>, Self::Error> {
        let client = self.rspotify_client().await?;
        let devs = client.device().await.map_err(Self::web_api_err)?;
        Ok(devs.iter().map(convert::convert_device).collect())
    }

    async fn transfer(&self, device_id: &DeviceId) -> Result<(), Self::Error> {
        let client = self.rspotify_client().await?;
        client
            .transfer_playback(device_id.as_str(), Some(true))
            .await
            .map_err(Self::web_api_err)?;

        // Update target so subsequent commands go to the new device.
        let mut guard = self.inner.lock().await;
        if let Some(ref mut rt) = *guard {
            rt.target_device_id = Some(device_id.as_str().to_string());
        }
        Ok(())
    }

    async fn play_track(&self, track_id: &TrackId) -> Result<(), Self::Error> {
        let client = self.rspotify_client().await?;
        let dev = self.target_device_id().await;
        let id = rspotify::model::TrackId::from_id(track_id.as_str()).map_err(|e| {
            SpotifyError::WebApi {
                reason: format!("invalid track id: {e}"),
            }
        })?;
        client
            .start_uris_playback(
                [rspotify::model::PlayableId::Track(id)],
                dev.as_deref(),
                None,
                None,
            )
            .await
            .map_err(Self::web_api_err)
    }
}

impl MusicProvider for SpotifyProvider {
    type Error = SpotifyError;

    async fn search(&self, query: &str) -> Result<SearchResults, Self::Error> {
        let client = self.rspotify_client().await?;

        let results = client
            .search_multiple(
                query,
                [
                    SearchType::Track,
                    SearchType::Album,
                    SearchType::Artist,
                    SearchType::Playlist,
                ],
                None,
                None,
                Some(20),
                None,
            )
            .await
            .map_err(Self::web_api_err)?;

        let tracks = results
            .tracks
            .map(|page| page.items.iter().map(convert::convert_full_track).collect())
            .unwrap_or_default();

        let albums = results
            .albums
            .map(|page| {
                page.items
                    .iter()
                    .map(convert::convert_simplified_album)
                    .collect()
            })
            .unwrap_or_default();

        let artists = results
            .artists
            .map(|page| {
                page.items
                    .iter()
                    .map(convert::convert_full_artist)
                    .collect()
            })
            .unwrap_or_default();

        let playlists = results
            .playlists
            .map(|page| {
                page.items
                    .iter()
                    .map(convert::convert_simplified_playlist)
                    .collect()
            })
            .unwrap_or_default();

        Ok(SearchResults {
            tracks,
            albums,
            artists,
            playlists,
        })
    }

    async fn queue(&self) -> Result<Vec<Track>, Self::Error> {
        let client = self.rspotify_client().await?;

        let q = client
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

impl LibraryProvider for SpotifyProvider {
    type Error = SpotifyError;

    async fn saved_tracks(
        &self,
        offset: u32,
        limit: u32,
    ) -> Result<(Vec<Track>, u32), Self::Error> {
        let client = self.rspotify_client().await?;
        let page = client
            .current_user_saved_tracks_manual(None, Some(limit), Some(offset))
            .await
            .map_err(Self::web_api_err)?;

        let tracks = page
            .items
            .iter()
            .map(|saved| convert::convert_full_track(&saved.track))
            .collect();

        Ok((tracks, page.total))
    }

    async fn saved_albums(
        &self,
        offset: u32,
        limit: u32,
    ) -> Result<(Vec<Album>, u32), Self::Error> {
        let client = self.rspotify_client().await?;
        let page = client
            .current_user_saved_albums_manual(None, Some(limit), Some(offset))
            .await
            .map_err(Self::web_api_err)?;

        let albums = page
            .items
            .iter()
            .map(|saved| convert::convert_full_album(&saved.album))
            .collect();

        Ok((albums, page.total))
    }

    async fn album_tracks(&self, album_id: &AlbumId) -> Result<Vec<Track>, Self::Error> {
        let client = self.rspotify_client().await?;
        let rspotify_id = rspotify::model::AlbumId::from_id(album_id.as_str()).map_err(|e| {
            SpotifyError::WebApi {
                reason: format!("invalid album id: {e}"),
            }
        })?;

        // Fetch the album to get metadata for the parent album context.
        let full_album = client
            .album(rspotify_id.clone(), None)
            .await
            .map_err(Self::web_api_err)?;
        let parent_album = convert::convert_full_album(&full_album);

        // Collect all pages of tracks (albums can have 50+ tracks).
        let mut all_tracks = Vec::new();
        let mut offset = 0u32;
        loop {
            let page = client
                .album_track_manual(rspotify_id.clone(), None, Some(50), Some(offset))
                .await
                .map_err(Self::web_api_err)?;

            all_tracks.extend(
                page.items
                    .iter()
                    .map(|t| convert::convert_simplified_track(t, Some(&parent_album))),
            );

            if page.next.is_none() || all_tracks.len() >= page.total as usize {
                break;
            }
            offset += page.limit;
        }

        Ok(all_tracks)
    }

    async fn artist_albums(&self, artist_id: &ArtistId) -> Result<Vec<Album>, Self::Error> {
        let client = self.rspotify_client().await?;
        let rspotify_id = rspotify::model::ArtistId::from_id(artist_id.as_str()).map_err(|e| {
            SpotifyError::WebApi {
                reason: format!("invalid artist id: {e}"),
            }
        })?;

        // Fetch all pages of albums.
        let mut all_albums = Vec::new();
        let mut offset = 0u32;
        loop {
            let page = client
                .artist_albums_manual(
                    rspotify_id.clone(),
                    [
                        rspotify::model::AlbumType::Album,
                        rspotify::model::AlbumType::Single,
                    ],
                    None,
                    Some(50),
                    Some(offset),
                )
                .await
                .map_err(Self::web_api_err)?;

            all_albums.extend(page.items.iter().map(convert::convert_simplified_album));

            if page.next.is_none() || all_albums.len() >= page.total as usize {
                break;
            }
            offset += page.limit;
        }

        Ok(all_albums)
    }

    async fn saved_playlists(
        &self,
        offset: u32,
        limit: u32,
    ) -> Result<(Vec<Playlist>, u32), Self::Error> {
        let client = self.rspotify_client().await?;
        let page = client
            .current_user_playlists_manual(Some(limit), Some(offset))
            .await
            .map_err(Self::web_api_err)?;

        let playlists = page
            .items
            .iter()
            .map(convert::convert_simplified_playlist)
            .collect();

        Ok((playlists, page.total))
    }

    async fn playlist_tracks(&self, playlist_id: &PlaylistId) -> Result<Vec<Track>, Self::Error> {
        let client = self.rspotify_client().await?;
        let rspotify_id =
            rspotify::model::PlaylistId::from_id(playlist_id.as_str()).map_err(|e| {
                SpotifyError::WebApi {
                    reason: format!("invalid playlist id: {e}"),
                }
            })?;

        let mut all_tracks = Vec::new();
        let mut offset = 0u32;
        loop {
            let page = client
                .playlist_items_manual(rspotify_id.clone(), None, None, Some(100), Some(offset))
                .await
                .map_err(Self::web_api_err)?;

            all_tracks.extend(page.items.iter().filter_map(|item| match &item.track {
                Some(rspotify::model::PlayableItem::Track(t)) => {
                    Some(convert::convert_full_track(t))
                }
                _ => None,
            }));

            if page.next.is_none() || all_tracks.len() >= page.total as usize {
                break;
            }
            offset += page.limit;
        }

        Ok(all_tracks)
    }
}

/// Convert our 0–100 `Volume` to librespot's 0–65535 Spirc volume scale.
///
/// Maps each percentage to the midpoint of its corresponding range in
/// the u16 space so that Spotify's floor-division back to 0–100 always
/// recovers the original value. Without this, almost every value drops
/// by 1% when round-tripped through the API.
#[allow(
    clippy::cast_possible_truncation,
    reason = "value is clamped to u16 range"
)]
fn volume_to_spirc(volume: Volume) -> u16 {
    let v = u32::from(volume.get());
    if v >= 100 {
        return u16::MAX;
    }
    // Midpoint of the range [v*65535/100, (v+1)*65535/100):
    //   65535 * (2v + 1) / 200
    (u32::from(u16::MAX) * (2 * v + 1) / 200) as u16
}

/// Check whether an rspotify error is an HTTP 404.
///
/// Spotify returns 404 when there's no active playback session (e.g.,
/// nothing is playing on any device). We map this to
/// [`SpotifyError::NoPlayback`] for a friendlier message.
fn is_not_found(e: &rspotify::ClientError) -> bool {
    if let rspotify::ClientError::Http(http_err) = e
        && let rspotify::http::HttpError::StatusCode(response) = http_err.as_ref()
    {
        return response.status().as_u16() == 404;
    }
    false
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

    #[test]
    fn volume_to_spirc_boundaries() {
        // 0% maps to the midpoint of the first band, not 0
        let zero = volume_to_spirc(Volume::new(0));
        assert!(zero < 656, "0% should be in first band, got {zero}");
        assert_eq!(volume_to_spirc(Volume::new(100)), u16::MAX);
    }

    #[test]
    fn volume_to_spirc_midpoint() {
        let half = volume_to_spirc(Volume::new(50));
        // 50% should be near u16::MAX / 2
        assert!((i32::from(half) - 32767).unsigned_abs() <= 400);
    }

    #[test]
    fn volume_to_spirc_roundtrips_all_values() {
        // Every percentage must survive floor-division back to 0-100,
        // which is how Spotify's API reports volume_percent.
        for pct in 0..=100u8 {
            let spirc = volume_to_spirc(Volume::new(pct));
            let back = (u32::from(spirc) * 100 / u32::from(u16::MAX)) as u8;
            assert_eq!(back, pct, "volume {pct}% -> spirc {spirc} -> back {back}%");
        }
    }
}
