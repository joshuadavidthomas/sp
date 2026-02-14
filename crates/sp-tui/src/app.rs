use std::path::PathBuf;
use std::time::Duration;

use ftui::Cmd;
use ftui::Frame;
use ftui::Model;
use ftui::PackedRgba;
use ftui::Style;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::runtime::subscription::Subscription;
use ftui::widgets::Widget;
use ftui::widgets::paragraph::Paragraph;
use sp_core::PlayState;
use sp_core::PlaybackStatus;
use sp_core::RepeatMode;
use sp_core::ShuffleState;
use sp_core::Volume;
use sp_protocol::Request;
use tokio::runtime::Handle;

use crate::bridge::DaemonBridge;
use crate::msg::Msg;
use crate::subscription::DaemonEventSub;

/// Which top-level view the TUI is showing.
///
/// Phase 3 only uses `NowPlaying`. The remaining variants are
/// placeholders for Phase 4 (search, queue, library, playlists).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveView {
    /// Now-playing screen with track info, progress, and controls.
    NowPlaying,
    /// Search results (Phase 4).
    Search,
    /// Playback queue (Phase 4).
    Queue,
    /// Saved library (Phase 4).
    Library,
    /// Playlist browser (Phase 4).
    Playlists,
}

/// Volume adjustment step per key press.
const VOLUME_STEP: u8 = 5;

/// Application state for the TUI.
///
/// Holds everything the `view()` function needs to render and everything
/// `update()` needs to process messages. Daemon communication flows
/// through [`DaemonBridge`] via ftui commands and subscriptions.
pub struct TuiApp {
    /// Current playback state from the daemon, if known.
    playback: Option<PlayState>,
    /// Which view is active.
    view: ActiveView,
    /// Last error message to display (cleared on next successful command).
    error: Option<String>,
    /// Terminal dimensions.
    term_width: u16,
    term_height: u16,
    /// Bridge for daemon communication.
    bridge: DaemonBridge,
}

impl TuiApp {
    /// Create a new TUI app connected to the daemon at `socket_path`.
    ///
    /// The `handle` must be a tokio multi-thread runtime handle that
    /// outlives the TUI session (background tasks use `handle.block_on`).
    #[must_use]
    pub fn new(socket_path: PathBuf, handle: Handle) -> Self {
        Self {
            playback: None,
            view: ActiveView::NowPlaying,
            error: None,
            term_width: 80,
            term_height: 24,
            bridge: DaemonBridge::new(socket_path, handle),
        }
    }

    /// Apply a received playback state.
    fn apply_state(&mut self, state: PlayState) {
        self.playback = Some(state);
        self.error = None;
    }

    /// Compute the next repeat mode in the cycle.
    fn next_repeat(current: RepeatMode) -> RepeatMode {
        match current {
            RepeatMode::Off => RepeatMode::Context,
            RepeatMode::Context => RepeatMode::Track,
            RepeatMode::Track => RepeatMode::Off,
        }
    }

    /// Compute the next volume after an increase.
    fn volume_up(current: Volume) -> Volume {
        Volume::new(current.get().saturating_add(VOLUME_STEP))
    }

    /// Compute the next volume after a decrease.
    fn volume_down(current: Volume) -> Volume {
        Volume::new(current.get().saturating_sub(VOLUME_STEP))
    }
}

impl Model for TuiApp {
    type Message = Msg;

    fn init(&mut self) -> Cmd<Msg> {
        // Fetch initial playback state from the daemon.
        self.bridge.cmd_get_state()
    }

    fn update(&mut self, msg: Msg) -> Cmd<Msg> {
        match msg {
            Msg::Quit => Cmd::quit(),

            Msg::TogglePlayPause => {
                if let Some(ref mut state) = self.playback {
                    state.status = match state.status {
                        PlaybackStatus::Playing => PlaybackStatus::Paused,
                        PlaybackStatus::Paused => PlaybackStatus::Playing,
                    };
                }
                self.bridge.cmd_fire_and_forget(Request::PlayPause)
            }
            Msg::NextTrack => self.bridge.cmd_fire_and_forget(Request::Next),
            Msg::PrevTrack => self.bridge.cmd_fire_and_forget(Request::Previous),
            Msg::VolumeUp => {
                if let Some(ref mut state) = self.playback {
                    state.volume = Self::volume_up(state.volume);
                }
                let volume = self.playback.as_ref().map_or(Volume::new(50), |s| s.volume);
                self.bridge.cmd_set_volume(volume)
            }
            Msg::VolumeDown => {
                if let Some(ref mut state) = self.playback {
                    state.volume = Self::volume_down(state.volume);
                }
                let volume = self.playback.as_ref().map_or(Volume::new(50), |s| s.volume);
                self.bridge.cmd_set_volume(volume)
            }
            Msg::ToggleShuffle => {
                let shuffle = if let Some(ref mut state) = self.playback {
                    state.shuffle = match state.shuffle {
                        ShuffleState::Off => ShuffleState::On,
                        ShuffleState::On => ShuffleState::Off,
                    };
                    state.shuffle
                } else {
                    ShuffleState::Off
                };
                self.bridge
                    .cmd_fire_and_forget(Request::SetShuffle { shuffle })
            }
            Msg::CycleRepeat => {
                let mode = if let Some(ref mut state) = self.playback {
                    state.repeat = Self::next_repeat(state.repeat);
                    state.repeat
                } else {
                    RepeatMode::Off
                };
                self.bridge.cmd_fire_and_forget(Request::SetRepeat { mode })
            }

            // Daemon events and command results that carry state
            Msg::StateChanged(state) | Msg::GotState(state) => {
                self.apply_state(*state);
                Cmd::none()
            }
            Msg::DaemonShutdown => {
                self.error = Some("daemon shut down".to_string());
                self.playback = None;
                Cmd::none()
            }
            Msg::CommandOk => {
                self.error = None;
                Cmd::none()
            }
            Msg::CommandFailed(reason) => {
                self.error = Some(reason);
                Cmd::none()
            }

            // Progress tick — advance progress bar locally
            Msg::Tick => {
                if let Some(ref mut state) = self.playback
                    && state.status.is_playing()
                {
                    state.progress += Duration::from_secs(1);
                }
                Cmd::none()
            }

            Msg::Resized { width, height } => {
                self.term_width = width;
                self.term_height = height;
                Cmd::none()
            }

            Msg::Ignored => Cmd::none(),
        }
    }

    fn view(&self, frame: &mut Frame) {
        let area = Rect::new(0, 0, frame.width(), frame.height());

        match self.view {
            ActiveView::NowPlaying => self.view_now_playing(area, frame),
            ActiveView::Search
            | ActiveView::Queue
            | ActiveView::Library
            | ActiveView::Playlists => {
                // Phase 4 placeholder
                let label = format!("{:?} — coming soon", self.view);
                Paragraph::new(label).render(area, frame);
            }
        }
    }

    fn subscriptions(&self) -> Vec<Box<dyn Subscription<Msg>>> {
        vec![Box::new(DaemonEventSub::new(self.bridge.clone()))]
    }
}

impl TuiApp {
    /// Render the now-playing view.
    fn view_now_playing(&self, area: Rect, frame: &mut Frame) {
        match self.playback {
            None => {
                let text = self.error.as_deref().unwrap_or("connecting…");
                Paragraph::new(text).render(area, frame);
            }
            Some(ref state) => {
                // Layout: track info | progress | status line
                let chunks = Flex::vertical()
                    .constraints([
                        Constraint::Fixed(1), // track + artist
                        Constraint::Fixed(1), // progress
                        Constraint::Fixed(1), // status indicators
                    ])
                    .split(area);

                // Track info
                let track_line = match state.track {
                    Some(ref track) => {
                        let artists = if track.artists.is_empty() {
                            "Unknown Artist".to_string()
                        } else {
                            track
                                .artists
                                .iter()
                                .map(|a| a.name.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        };
                        format!("{} — {}", track.name, artists)
                    }
                    None => "No track".to_string(),
                };
                Paragraph::new(track_line).render(chunks[0], frame);

                // Progress
                let elapsed = format_duration(state.progress);
                let total = state
                    .track
                    .as_ref()
                    .map_or_else(|| "--:--".to_string(), |t| format_duration(t.duration));
                let progress_line = format!("{elapsed} / {total}");
                Paragraph::new(progress_line).render(chunks[1], frame);

                // Status indicators
                let status_icon = match state.status {
                    PlaybackStatus::Playing => "▶",
                    PlaybackStatus::Paused => "⏸",
                };
                let shuffle = match state.shuffle {
                    ShuffleState::On => "🔀",
                    ShuffleState::Off => "",
                };
                let repeat = match state.repeat {
                    RepeatMode::Off => "",
                    RepeatMode::Track => "🔂",
                    RepeatMode::Context => "🔁",
                };
                let status_line = format!("{status_icon}  vol {}{shuffle}{repeat}", state.volume);
                // Add spacing between non-empty indicators
                let status_line = status_line
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join("  ");
                Paragraph::new(status_line).render(chunks[2], frame);

                // Error overlay (if any)
                if let Some(ref err) = self.error {
                    let err_text = format!("⚠ {err}");
                    // Render at bottom of the area
                    let err_area =
                        Rect::new(area.x, area.bottom().saturating_sub(1), area.width, 1);
                    Paragraph::new(err_text)
                        .style(Style::default().fg(PackedRgba::rgba(255, 100, 100, 255)))
                        .render(err_area, frame);
                }
            }
        }
    }
}

/// Format a `Duration` as `m:ss`.
fn format_duration(d: Duration) -> String {
    let total_secs = d.as_secs();
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins}:{secs:02}")
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use sp_core::Album;
    use sp_core::AlbumId;
    use sp_core::Artist;
    use sp_core::ArtistId;
    use sp_core::Track;
    use sp_core::TrackId;

    use super::*;

    /// Shared tokio runtime for tests. The runtime stays alive for the
    /// duration of the test suite. Cmd::task closures are never executed
    /// in these tests — we only test state transitions.
    static TEST_RUNTIME: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap()
    });

    fn test_app() -> TuiApp {
        TuiApp::new(
            PathBuf::from("/tmp/sp-test.sock"),
            TEST_RUNTIME.handle().clone(),
        )
    }

    fn sample_track() -> Track {
        Track {
            id: TrackId::new("t1".to_string()),
            name: "Test Song".to_string(),
            artists: vec![Artist {
                id: ArtistId::new("a1".to_string()),
                name: "Test Artist".to_string(),
            }],
            album: Album {
                id: AlbumId::new("al1".to_string()),
                name: "Test Album".to_string(),
                artists: vec![],
                images: vec![],
            },
            duration: Duration::from_secs(210),
        }
    }

    fn sample_play_state() -> PlayState {
        PlayState {
            track: Some(sample_track()),
            status: PlaybackStatus::Playing,
            progress: Duration::from_secs(45),
            shuffle: ShuffleState::Off,
            repeat: RepeatMode::Off,
            volume: Volume::new(75),
        }
    }

    #[test]
    fn new_app_has_no_playback() {
        let app = test_app();
        assert!(app.playback.is_none());
        assert_eq!(app.view, ActiveView::NowPlaying);
        assert!(app.error.is_none());
    }

    #[test]
    fn update_quit_returns_quit_cmd() {
        let mut app = test_app();
        let cmd = app.update(Msg::Quit);
        assert!(matches!(cmd, Cmd::Quit));
    }

    #[test]
    fn toggle_play_pause_flips_status() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());

        app.update(Msg::TogglePlayPause);
        assert_eq!(
            app.playback.as_ref().unwrap().status,
            PlaybackStatus::Paused
        );

        app.update(Msg::TogglePlayPause);
        assert_eq!(
            app.playback.as_ref().unwrap().status,
            PlaybackStatus::Playing
        );
    }

    #[test]
    fn toggle_play_pause_without_playback_is_noop() {
        let mut app = test_app();
        app.update(Msg::TogglePlayPause);
        assert!(app.playback.is_none());
    }

    #[test]
    fn volume_up_increases_by_step() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());

        app.update(Msg::VolumeUp);
        assert_eq!(app.playback.as_ref().unwrap().volume.get(), 80);
    }

    #[test]
    fn volume_down_decreases_by_step() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());

        app.update(Msg::VolumeDown);
        assert_eq!(app.playback.as_ref().unwrap().volume.get(), 70);
    }

    #[test]
    fn volume_clamps_at_100() {
        let mut app = test_app();
        let mut state = sample_play_state();
        state.volume = Volume::new(98);
        app.playback = Some(state);

        app.update(Msg::VolumeUp);
        assert_eq!(app.playback.as_ref().unwrap().volume.get(), 100);
    }

    #[test]
    fn volume_clamps_at_0() {
        let mut app = test_app();
        let mut state = sample_play_state();
        state.volume = Volume::new(2);
        app.playback = Some(state);

        app.update(Msg::VolumeDown);
        assert_eq!(app.playback.as_ref().unwrap().volume.get(), 0);
    }

    #[test]
    fn toggle_shuffle() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());

        app.update(Msg::ToggleShuffle);
        assert_eq!(app.playback.as_ref().unwrap().shuffle, ShuffleState::On);

        app.update(Msg::ToggleShuffle);
        assert_eq!(app.playback.as_ref().unwrap().shuffle, ShuffleState::Off);
    }

    #[test]
    fn cycle_repeat_mode() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());

        app.update(Msg::CycleRepeat);
        assert_eq!(app.playback.as_ref().unwrap().repeat, RepeatMode::Context);

        app.update(Msg::CycleRepeat);
        assert_eq!(app.playback.as_ref().unwrap().repeat, RepeatMode::Track);

        app.update(Msg::CycleRepeat);
        assert_eq!(app.playback.as_ref().unwrap().repeat, RepeatMode::Off);
    }

    #[test]
    fn state_changed_updates_playback() {
        let mut app = test_app();
        let state = sample_play_state();
        app.update(Msg::StateChanged(Box::new(state.clone())));

        assert!(app.playback.is_some());
        assert_eq!(app.playback.as_ref().unwrap().volume, state.volume);
    }

    #[test]
    fn state_changed_clears_error() {
        let mut app = test_app();
        app.error = Some("some error".to_string());
        app.update(Msg::StateChanged(Box::new(sample_play_state())));

        assert!(app.error.is_none());
    }

    #[test]
    fn daemon_shutdown_clears_playback() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());
        app.update(Msg::DaemonShutdown);

        assert!(app.playback.is_none());
        assert!(app.error.is_some());
    }

    #[test]
    fn command_failed_sets_error() {
        let mut app = test_app();
        app.update(Msg::CommandFailed("oops".to_string()));
        assert_eq!(app.error.as_deref(), Some("oops"));
    }

    #[test]
    fn command_ok_clears_error() {
        let mut app = test_app();
        app.error = Some("old error".to_string());
        app.update(Msg::CommandOk);
        assert!(app.error.is_none());
    }

    #[test]
    fn tick_advances_progress_when_playing() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());

        app.update(Msg::Tick);
        assert_eq!(
            app.playback.as_ref().unwrap().progress,
            Duration::from_secs(46)
        );
    }

    #[test]
    fn tick_does_not_advance_when_paused() {
        let mut app = test_app();
        let mut state = sample_play_state();
        state.status = PlaybackStatus::Paused;
        app.playback = Some(state);

        app.update(Msg::Tick);
        assert_eq!(
            app.playback.as_ref().unwrap().progress,
            Duration::from_secs(45)
        );
    }

    #[test]
    fn resize_updates_dimensions() {
        let mut app = test_app();
        app.update(Msg::Resized {
            width: 120,
            height: 40,
        });
        assert_eq!(app.term_width, 120);
        assert_eq!(app.term_height, 40);
    }

    #[test]
    fn format_duration_formats_correctly() {
        assert_eq!(format_duration(Duration::from_secs(0)), "0:00");
        assert_eq!(format_duration(Duration::from_secs(5)), "0:05");
        assert_eq!(format_duration(Duration::from_secs(65)), "1:05");
        assert_eq!(format_duration(Duration::from_secs(3661)), "61:01");
    }

    #[test]
    fn repeat_mode_cycles_correctly() {
        assert_eq!(TuiApp::next_repeat(RepeatMode::Off), RepeatMode::Context);
        assert_eq!(TuiApp::next_repeat(RepeatMode::Context), RepeatMode::Track);
        assert_eq!(TuiApp::next_repeat(RepeatMode::Track), RepeatMode::Off);
    }

    #[test]
    fn init_returns_get_state_command() {
        let mut app = test_app();
        let cmd = app.init();
        // init() should return a Task command (get initial state)
        assert!(matches!(cmd, Cmd::Task(..)));
    }

    #[test]
    fn user_actions_return_task_commands() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());

        assert!(matches!(app.update(Msg::TogglePlayPause), Cmd::Task(..)));
        assert!(matches!(app.update(Msg::NextTrack), Cmd::Task(..)));
        assert!(matches!(app.update(Msg::PrevTrack), Cmd::Task(..)));
        assert!(matches!(app.update(Msg::VolumeUp), Cmd::Task(..)));
        assert!(matches!(app.update(Msg::VolumeDown), Cmd::Task(..)));
        assert!(matches!(app.update(Msg::ToggleShuffle), Cmd::Task(..)));
        assert!(matches!(app.update(Msg::CycleRepeat), Cmd::Task(..)));
    }

    #[test]
    fn daemon_events_return_none_cmd() {
        let mut app = test_app();

        assert!(matches!(
            app.update(Msg::StateChanged(Box::new(sample_play_state()))),
            Cmd::None
        ));
        assert!(matches!(app.update(Msg::CommandOk), Cmd::None));
        assert!(matches!(
            app.update(Msg::CommandFailed("err".to_string())),
            Cmd::None
        ));
        assert!(matches!(app.update(Msg::DaemonShutdown), Cmd::None));
        assert!(matches!(app.update(Msg::Tick), Cmd::None));
        assert!(matches!(app.update(Msg::Ignored), Cmd::None));
    }
}
