/// Errors that can occur in the TUI layer.
#[derive(Debug, thiserror::Error)]
pub enum TuiError {
    /// Terminal I/O error.
    #[error("terminal error: {source}")]
    Terminal {
        #[source]
        source: std::io::Error,
    },
}
