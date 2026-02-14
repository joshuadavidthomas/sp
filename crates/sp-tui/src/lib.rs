//! TUI layer for sptui — views, keybindings, and layout.
//!
//! This crate implements the terminal user interface using ftui's Elm
//! architecture. [`TuiApp`] is the central model struct that holds playback
//! state and implements [`ftui::Model`]. The TUI communicates with the daemon
//! exclusively through [`sp_client::Client`].
//!
//! # Entry point
//!
//! ```ignore
//! use sp_tui::run;
//!
//! // Inline mode (default) — preserves scrollback
//! run(ScreenMode::Inline { ui_height: 10 }, socket_path)?;
//!
//! // Fullscreen mode — alternate screen buffer
//! run(ScreenMode::Alt, socket_path)?;
//! ```

mod app;
mod bridge;
mod error;
mod msg;
mod subscription;

use std::path::PathBuf;

pub use crate::app::ActiveView;
pub use crate::app::TuiApp;
pub use crate::error::TuiError;
pub use crate::msg::Msg;

/// Default UI height in inline mode (rows).
pub const DEFAULT_INLINE_HEIGHT: u16 = 3;

/// Run the TUI with the given screen mode.
///
/// This is the main entry point. It creates a tokio runtime for async
/// daemon communication, builds a [`TuiApp`], wires it into the ftui
/// runtime, and blocks until the user quits.
///
/// The `socket_path` is the Unix domain socket where the daemon listens
/// (typically `$XDG_RUNTIME_DIR/sp.sock`).
///
/// # Errors
///
/// Returns [`TuiError::Terminal`] if terminal setup or the event loop fails.
pub fn run(screen_mode: ftui::ScreenMode, socket_path: PathBuf) -> Result<(), TuiError> {
    // Create a multi-thread tokio runtime for async sp-client operations.
    // Cmd::task closures and subscriptions call Handle::block_on() from
    // background threads, which requires a multi-thread runtime.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|source| TuiError::Terminal { source })?;

    let app = TuiApp::new(socket_path, runtime.handle().clone());

    ftui::App::new(app)
        .screen_mode(screen_mode)
        .run()
        .map_err(|source| TuiError::Terminal { source })
}

/// Run the TUI in inline mode with the default height.
///
/// Convenience wrapper around [`run`] for the common case.
///
/// # Errors
///
/// Returns [`TuiError::Terminal`] if terminal setup or the event loop fails.
pub fn run_inline(socket_path: PathBuf) -> Result<(), TuiError> {
    run(
        ftui::ScreenMode::Inline {
            ui_height: DEFAULT_INLINE_HEIGHT,
        },
        socket_path,
    )
}

/// Run the TUI in fullscreen (alternate screen buffer) mode.
///
/// # Errors
///
/// Returns [`TuiError::Terminal`] if terminal setup or the event loop fails.
pub fn run_fullscreen(socket_path: PathBuf) -> Result<(), TuiError> {
    run(ftui::ScreenMode::AltScreen, socket_path)
}
