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
//! use sp_tui::run_fullscreen;
//!
//! run_fullscreen(socket_path)?;
//! ```

mod album_art;
mod app;
mod big_text;
mod bridge;
mod error;
mod fmt;
mod layout;
mod msg;
mod now_playing_bar;
mod now_playing_view;
mod subscription;
mod theme;
mod widgets;

use std::path::PathBuf;

pub use crate::app::ActiveView;
pub use crate::app::TuiApp;
pub use crate::error::TuiError;
pub use crate::msg::Msg;
pub use crate::theme::Theme;
pub use crate::theme::ThemeName;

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
/// `config_dir` is the directory for persisting theme preference (e.g.
/// `~/.config/sp/`). Pass `None` to disable persistence.
///
/// # Errors
///
/// Returns [`TuiError::Terminal`] if terminal setup or the event loop fails.
pub fn run(
    screen_mode: ftui::ScreenMode,
    socket_path: PathBuf,
    config_dir: Option<PathBuf>,
) -> Result<(), TuiError> {
    let initial_theme = config_dir
        .as_deref()
        .and_then(load_theme_preference)
        .unwrap_or_default();

    // Create a multi-thread tokio runtime for async sp-client operations.
    // Cmd::task closures and subscriptions call Handle::block_on() from
    // background threads, which requires a multi-thread runtime.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|source| TuiError::Terminal { source })?;

    let app = TuiApp::new(
        socket_path,
        runtime.handle().clone(),
        initial_theme,
        config_dir,
    );

    // The spectrum visualizer changes ~800 cells per update, which makes
    // the terminal present phase (diff + escape-sequence emission) the
    // dominant cost — our view() code takes <100µs but the present phase
    // can spike above 16ms on slower terminals.  The ftui demo showcase
    // itself uses a 200ms budget for animated VFX to avoid false
    // degradation.  We use a 50ms budget: generous enough to avoid
    // flipping to ASCII borders, tight enough to detect real problems.
    let budget = ftui::render::budget::FrameBudgetConfig {
        total: std::time::Duration::from_millis(50),
        allow_frame_skip: false,
        ..ftui::render::budget::FrameBudgetConfig::default()
    };

    ftui::App::new(app)
        .screen_mode(screen_mode)
        .with_budget(budget)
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
pub fn run_inline(socket_path: PathBuf, config_dir: Option<PathBuf>) -> Result<(), TuiError> {
    run(
        ftui::ScreenMode::Inline {
            ui_height: DEFAULT_INLINE_HEIGHT,
        },
        socket_path,
        config_dir,
    )
}

/// Run the TUI in fullscreen (alternate screen buffer) mode.
///
/// # Errors
///
/// Returns [`TuiError::Terminal`] if terminal setup or the event loop fails.
pub fn run_fullscreen(socket_path: PathBuf, config_dir: Option<PathBuf>) -> Result<(), TuiError> {
    run(ftui::ScreenMode::AltScreen, socket_path, config_dir)
}

/// Load the persisted theme preference from the config directory.
///
/// Reads `{config_dir}/theme` and parses the contents as a theme name.
/// Returns `None` if the file doesn't exist or contains an unrecognized name.
fn load_theme_preference(config_dir: &std::path::Path) -> Option<ThemeName> {
    let path = config_dir.join("theme");
    let contents = std::fs::read_to_string(path).ok()?;
    ThemeName::from_config_str(contents.trim())
}
