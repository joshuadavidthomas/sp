use std::path::PathBuf;

/// Errors produced by the server during startup.
#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error("failed to bind socket at {path}: {source}")]
    SocketBind {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("pid file error at {path}: {source}")]
    PidFile {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("server already running (pid {pid})")]
    AlreadyRunning { pid: u32 },
}
