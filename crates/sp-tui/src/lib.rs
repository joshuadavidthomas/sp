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
//! run(ScreenMode::Inline { ui_height: 10 })?;
//!
//! // Fullscreen mode — alternate screen buffer
//! run(ScreenMode::Alt)?;
//! ```

mod app;
mod error;
mod msg;

pub use crate::app::ActiveView;
pub use crate::app::TuiApp;
pub use crate::error::TuiError;
pub use crate::msg::Msg;

/// Default UI height in inline mode (rows).
const DEFAULT_INLINE_HEIGHT: u16 = 3;

/// Run the TUI with the given screen mode.
///
/// This is the main entry point. It creates a [`TuiApp`], wires it into
/// the ftui runtime, and blocks until the user quits.
///
/// # Errors
///
/// Returns [`TuiError::Terminal`] if terminal setup or the event loop fails.
pub fn run(screen_mode: ftui::ScreenMode) -> Result<(), TuiError> {
    let app = TuiApp::new();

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
pub fn run_inline() -> Result<(), TuiError> {
    run(ftui::ScreenMode::Inline {
        ui_height: DEFAULT_INLINE_HEIGHT,
    })
}
