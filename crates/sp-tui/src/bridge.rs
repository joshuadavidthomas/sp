use std::path::PathBuf;

use ftui::Cmd;
use sp_client::Client;
use sp_core::AlbumId;
use sp_core::ArtistId;
use sp_core::DeviceId;
use sp_core::PlayState;
use sp_core::PlaylistId;
use sp_core::TrackId;
use sp_core::Volume;
use sp_protocol::Request;
use sp_protocol::Response;
use tokio::runtime::Handle;

use crate::msg::Msg;
use crate::widgets::album_art;
use crate::widgets::album_art::fetch;

/// Bridge between ftui's synchronous event loop and the async sp-client.
///
/// Holds a tokio runtime handle and the daemon socket path. Clonable for
/// use in [`Cmd::task`] closures and subscriptions.
///
/// Each request creates a short-lived client connection. Unix socket
/// connections are cheap (~microseconds), and the daemon supports
/// multiple concurrent clients. The event subscription maintains
/// its own persistent connection separately.
#[derive(Clone)]
pub struct DaemonBridge {
    pub(crate) socket_path: PathBuf,
    pub(crate) handle: Handle,
}

impl DaemonBridge {
    /// Create a new bridge with the given socket path and tokio handle.
    pub fn new(socket_path: PathBuf, handle: Handle) -> Self {
        Self {
            socket_path,
            handle,
        }
    }

    /// Send a request to the daemon, blocking the calling thread.
    ///
    /// Creates a short-lived client connection, sends the request,
    /// and returns the response.
    fn request(&self, request: Request) -> Result<Response, sp_client::ClientError> {
        self.handle.block_on(async {
            let client = Client::connect(&self.socket_path).await?;
            client.request(request).await
        })
    }

    /// Fetch current playback state from the daemon.
    fn get_state(&self) -> Result<PlayState, String> {
        match self.request(Request::GetState) {
            Ok(Response::State(state)) => Ok(state),
            Ok(other) => Err(format!("unexpected response: {other:?}")),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Create a command that fetches the current playback state.
    pub fn cmd_get_state(&self) -> Cmd<Msg> {
        let bridge = self.clone();
        Cmd::task(move || match bridge.get_state() {
            Ok(state) => Msg::GotState(Box::new(state)),
            Err(e) => Msg::CommandFailed(e),
        })
    }

    /// Create a command that sends a fire-and-forget request to the daemon.
    ///
    /// Returns [`Msg::CommandOk`] on success, [`Msg::CommandFailed`] on error.
    pub fn cmd_fire_and_forget(&self, request: Request) -> Cmd<Msg> {
        let bridge = self.clone();
        Cmd::task(move || match bridge.request(request) {
            Ok(_) => Msg::CommandOk,
            Err(e) => Msg::CommandFailed(e.to_string()),
        })
    }

    /// Create a command to set the volume.
    pub fn cmd_set_volume(&self, volume: Volume) -> Cmd<Msg> {
        self.cmd_fire_and_forget(Request::SetVolume { volume })
    }

    /// Create a command that searches for tracks, albums, artists, and playlists.
    pub fn cmd_search(&self, query: String) -> Cmd<Msg> {
        let bridge = self.clone();
        Cmd::task(move || match bridge.request(Request::Search { query }) {
            Ok(Response::SearchResults(results)) => Msg::SearchResults(results),
            Ok(other) => Msg::CommandFailed(format!("unexpected response: {other:?}")),
            Err(e) => Msg::CommandFailed(e.to_string()),
        })
    }

    /// Create a command that plays a specific track by ID.
    pub fn cmd_play_track(&self, track_id: TrackId) -> Cmd<Msg> {
        self.cmd_fire_and_forget(Request::PlayTrack { track_id })
    }

    /// Create a command that fetches available playback devices.
    pub fn cmd_get_devices(&self) -> Cmd<Msg> {
        let bridge = self.clone();
        Cmd::task(move || match bridge.request(Request::GetDevices) {
            Ok(Response::Devices(devices)) => Msg::GotDevices(devices),
            Ok(other) => Msg::CommandFailed(format!("unexpected response: {other:?}")),
            Err(e) => Msg::CommandFailed(e.to_string()),
        })
    }

    /// Create a command that transfers playback to a device.
    pub fn cmd_transfer(&self, device_id: DeviceId) -> Cmd<Msg> {
        self.cmd_fire_and_forget(Request::Transfer { device_id })
    }

    /// Create a command that fetches the current playback queue.
    pub fn cmd_get_queue(&self) -> Cmd<Msg> {
        let bridge = self.clone();
        Cmd::task(move || match bridge.request(Request::GetQueue) {
            Ok(Response::Queue(tracks)) => Msg::GotQueue(tracks),
            Ok(other) => Msg::CommandFailed(format!("unexpected response: {other:?}")),
            Err(e) => Msg::CommandFailed(e.to_string()),
        })
    }

    /// Create a command that fetches saved tracks from the user's library.
    pub fn cmd_get_saved_tracks(&self, offset: u32, limit: u32) -> Cmd<Msg> {
        let bridge = self.clone();
        Cmd::task(
            move || match bridge.request(Request::GetSavedTracks { offset, limit }) {
                Ok(Response::SavedTracks { tracks, total }) => {
                    Msg::GotSavedTracks { tracks, total }
                }
                Ok(other) => Msg::CommandFailed(format!("unexpected response: {other:?}")),
                Err(e) => Msg::CommandFailed(e.to_string()),
            },
        )
    }

    /// Create a command that fetches saved albums from the user's library.
    pub fn cmd_get_saved_albums(&self, offset: u32, limit: u32) -> Cmd<Msg> {
        let bridge = self.clone();
        Cmd::task(
            move || match bridge.request(Request::GetSavedAlbums { offset, limit }) {
                Ok(Response::SavedAlbums { albums, total }) => {
                    Msg::GotSavedAlbums { albums, total }
                }
                Ok(other) => Msg::CommandFailed(format!("unexpected response: {other:?}")),
                Err(e) => Msg::CommandFailed(e.to_string()),
            },
        )
    }

    /// Create a command that fetches tracks for an album.
    pub fn cmd_get_album_tracks(&self, album_id: AlbumId) -> Cmd<Msg> {
        let bridge = self.clone();
        Cmd::task(
            move || match bridge.request(Request::GetAlbumTracks { album_id }) {
                Ok(Response::AlbumTracks(tracks)) => Msg::GotAlbumTracks(tracks),
                Ok(other) => Msg::CommandFailed(format!("unexpected response: {other:?}")),
                Err(e) => Msg::CommandFailed(e.to_string()),
            },
        )
    }

    /// Create a command that fetches albums for an artist.
    pub fn cmd_get_artist_albums(&self, artist_id: ArtistId) -> Cmd<Msg> {
        let bridge = self.clone();
        Cmd::task(
            move || match bridge.request(Request::GetArtistAlbums { artist_id }) {
                Ok(Response::ArtistAlbums(albums)) => Msg::GotArtistAlbums(albums),
                Ok(other) => Msg::CommandFailed(format!("unexpected response: {other:?}")),
                Err(e) => Msg::CommandFailed(e.to_string()),
            },
        )
    }

    /// Create a command that fetches saved playlists from the user's library.
    pub fn cmd_get_saved_playlists(&self, offset: u32, limit: u32) -> Cmd<Msg> {
        let bridge = self.clone();
        Cmd::task(
            move || match bridge.request(Request::GetSavedPlaylists { offset, limit }) {
                Ok(Response::SavedPlaylists { playlists, total }) => {
                    Msg::GotSavedPlaylists { playlists, total }
                }
                Ok(other) => Msg::CommandFailed(format!("unexpected response: {other:?}")),
                Err(e) => Msg::CommandFailed(e.to_string()),
            },
        )
    }

    /// Create a command that fetches tracks for a playlist.
    pub fn cmd_get_playlist_tracks(&self, playlist_id: PlaylistId) -> Cmd<Msg> {
        let bridge = self.clone();
        Cmd::task(
            move || match bridge.request(Request::GetPlaylistTracks { playlist_id }) {
                Ok(Response::PlaylistTracks(tracks)) => Msg::GotPlaylistTracks(tracks),
                Ok(other) => Msg::CommandFailed(format!("unexpected response: {other:?}")),
                Err(e) => Msg::CommandFailed(e.to_string()),
            },
        )
    }

    /// Create a command that fetches album art from a public CDN URL.
    ///
    /// Runs on a background thread. Returns [`Msg::AlbumArtLoaded`] on
    /// success, or silently drops the result on failure (art is optional).
    pub fn cmd_fetch_album_art(
        album_id: AlbumId,
        images: Vec<String>,
        cache_dir: Option<PathBuf>,
    ) -> Cmd<Msg> {
        Cmd::task(move || {
            let Some(url) = fetch::pick_image_url(&images) else {
                return Msg::CommandOk;
            };

            // Check disk cache first
            if let Some(ref dir) = cache_dir
                && let Some(art) = album_art::cache::load(dir, url)
            {
                return Msg::AlbumArtLoaded {
                    album_id,
                    art: Box::new(art),
                };
            }

            // Build a one-shot blocking HTTP client
            let client = match reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .build()
            {
                Ok(c) => c,
                Err(e) => {
                    tracing::debug!("failed to build HTTP client for album art: {e}");
                    return Msg::CommandOk;
                }
            };

            match fetch::fetch_album_art(url, &client) {
                Ok(art) => {
                    // Write to disk cache
                    if let Some(ref dir) = cache_dir {
                        album_art::cache::store(dir, url, &art);
                    }
                    Msg::AlbumArtLoaded {
                        album_id,
                        art: Box::new(art),
                    }
                }
                Err(e) => {
                    tracing::debug!("album art fetch failed: {e}");
                    Msg::CommandOk
                }
            }
        })
    }
}
