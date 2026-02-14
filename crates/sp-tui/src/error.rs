use std::path::PathBuf;

/// Errors that can occur in the TUI layer.
#[derive(Debug, thiserror::Error)]
pub enum TuiError {
    /// Failed to connect to the daemon.
    #[error("failed to connect to daemon at {path}")]
    Connect {
        path: PathBuf,
        source: sp_client::ClientError,
    },

    /// Terminal I/O error.
    #[error("terminal error: {source}")]
    Terminal {
        #[source]
        source: std::io::Error,
    },
}
