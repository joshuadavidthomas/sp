use std::path::PathBuf;

use anyhow::Context;
use anyhow::Result;

/// Resolved runtime paths for the daemon.
pub struct RuntimePaths {
    /// Unix domain socket path (e.g. `$XDG_RUNTIME_DIR/sp.sock`).
    pub socket: PathBuf,
    /// PID file path (e.g. `$XDG_RUNTIME_DIR/sp.pid`).
    pub pid: PathBuf,
}

impl RuntimePaths {
    /// Resolve runtime paths from `$XDG_RUNTIME_DIR`.
    ///
    /// # Errors
    ///
    /// Returns an error if no runtime directory can be determined.
    pub fn resolve() -> Result<Self> {
        let runtime_dir = dirs::runtime_dir()
            .context("could not determine XDG_RUNTIME_DIR — is $XDG_RUNTIME_DIR set?")?;

        Ok(Self {
            socket: runtime_dir.join("sp.sock"),
            pid: runtime_dir.join("sp.pid"),
        })
    }
}

/// Resolve the data directory for Spotify credentials and cache.
///
/// Returns `$XDG_DATA_HOME/sp/spotify/` (typically `~/.local/share/sp/spotify/`).
///
/// # Errors
///
/// Returns an error if no data directory can be determined.
pub fn spotify_data_dir() -> Result<PathBuf> {
    let data_dir =
        dirs::data_dir().context("could not determine data directory — is $HOME set?")?;
    Ok(data_dir.join("sp").join("spotify"))
}

/// Path to the config directory (`$XDG_CONFIG_HOME/sp/`).
pub fn config_dir() -> Result<PathBuf> {
    let base =
        dirs::config_dir().context("could not determine config directory — is $HOME set?")?;
    Ok(base.join("sp"))
}

/// Path to the config file (`$XDG_CONFIG_HOME/sp/config.toml`).
pub fn config_path() -> Result<PathBuf> {
    Ok(config_dir()?.join("config.toml"))
}
