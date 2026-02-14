use sp_server::ServerError;
use sp_spotify::SpotifyError;

#[derive(Debug, thiserror::Error)]
pub enum DaemonError {
    #[error("server error: {0}")]
    Server(#[from] ServerError),

    #[error("spotify error: {0}")]
    Spotify(#[from] SpotifyError),
}
