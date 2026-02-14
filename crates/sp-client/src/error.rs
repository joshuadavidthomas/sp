use std::path::PathBuf;

/// Errors produced by the client.
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("failed to connect to daemon at {path}: {source}")]
    Connect {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("connection closed")]
    Disconnected,

    #[error("request timed out after {timeout:?}")]
    Timeout { timeout: std::time::Duration },

    #[error("failed to serialize message: {source}")]
    Serialize {
        #[source]
        source: sp_protocol::MessageError,
    },

    #[error("server error: {0}")]
    Server(#[from] sp_protocol::ResponseError),
}
