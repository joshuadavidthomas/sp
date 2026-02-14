use std::path::PathBuf;

use sp_spotify::SpotifyConfig;

/// Configuration for starting a Spotify-backed daemon.
///
/// Plain DTO with public fields — validation of user-provided values
/// happens at the application config boundary (`Config::load`) before
/// this struct is constructed. If invariants are needed later (e.g.,
/// non-empty `client_id`), add a constructor and make fields private.
pub struct DaemonConfig {
    /// Path for the Unix domain socket.
    pub socket_path: PathBuf,
    /// Path for the PID file.
    pub pid_path: PathBuf,
    /// Spotify application client ID.
    pub client_id: String,
    /// Directory for storing Spotify credentials and cache.
    pub data_dir: PathBuf,
    /// Spotify provider configuration (device name, audio backend, bitrate).
    pub spotify: SpotifyConfig,
}
