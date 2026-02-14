use std::path::PathBuf;
use std::time::Duration;

use ftui::Cmd;
use ftui::Event;
use ftui::Frame;
use ftui::KeyCode;
use ftui::Model;
use ftui::Modifiers;
use ftui::PackedRgba;
use ftui::Style;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::runtime::subscription::Subscription;
use ftui::widgets::StatefulWidget;
use ftui::widgets::Widget;
use ftui::widgets::input::TextInput;
use ftui::widgets::list::List;
use ftui::widgets::list::ListItem;
use ftui::widgets::list::ListState;
use ftui::widgets::paragraph::Paragraph;
use sp_core::DeviceInfo;
use sp_core::PlayState;
use sp_core::PlaybackStatus;
use sp_core::RepeatMode;
use sp_core::ShuffleState;
use sp_core::Track;
use sp_core::Volume;
use sp_protocol::Request;
use tokio::runtime::Handle;

use crate::bridge::DaemonBridge;
use crate::msg::Msg;
use crate::subscription::DaemonEventSub;

/// Which top-level view the TUI is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveView {
    /// Now-playing screen with track info, progress, and controls.
    NowPlaying,
    /// Search with text input and results.
    Search,
    /// Device picker — switch playback target.
    Devices,
}

/// Volume adjustment step per key press.
const VOLUME_STEP: u8 = 5;

/// Application state for the TUI.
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
    /// Search text input.
    search_input: TextInput,
    /// Whether the search input is focused (accepting keystrokes).
    search_focused: bool,
    /// Search results from the last query.
    search_results: Vec<Track>,
    /// List selection state for search results.
    search_list_state: ListState,
    /// Available playback devices.
    devices: Vec<DeviceInfo>,
    /// List selection state for device picker.
    device_list_state: ListState,
}

impl TuiApp {
    /// Create a new TUI app connected to the daemon at `socket_path`.
    #[must_use]
    pub fn new(socket_path: PathBuf, handle: Handle) -> Self {
        Self {
            playback: None,
            view: ActiveView::NowPlaying,
            error: None,
            term_width: 80,
            term_height: 24,
            bridge: DaemonBridge::new(socket_path, handle),
            search_input: TextInput::new().with_placeholder("Search…"),
            search_focused: false,
            search_results: Vec::new(),
            search_list_state: ListState::default(),
            devices: Vec::new(),
            device_list_state: ListState::default(),
        }
    }

    fn apply_state(&mut self, state: PlayState) {
        self.playback = Some(state);
        self.error = None;
    }

    fn next_repeat(current: RepeatMode) -> RepeatMode {
        match current {
            RepeatMode::Off => RepeatMode::Context,
            RepeatMode::Context => RepeatMode::Track,
            RepeatMode::Track => RepeatMode::Off,
        }
    }

    fn volume_up(current: Volume) -> Volume {
        Volume::new(current.get().saturating_add(VOLUME_STEP))
    }

    fn volume_down(current: Volume) -> Volume {
        Volume::new(current.get().saturating_sub(VOLUME_STEP))
    }

    /// Submit the current search query.
    fn submit_search(&mut self) -> Cmd<Msg> {
        let query = self.search_input.value().trim().to_string();
        if query.is_empty() {
            return Cmd::none();
        }
        self.search_focused = false;
        self.bridge.cmd_search(query)
    }

    /// Play the currently selected search result.
    fn play_selected(&mut self) -> Cmd<Msg> {
        if let Some(idx) = self.search_list_state.selected()
            && let Some(track) = self.search_results.get(idx)
        {
            return self.bridge.cmd_play_track(track.id.clone());
        }
        Cmd::none()
    }
}

impl Model for TuiApp {
    type Message = Msg;

    fn init(&mut self) -> Cmd<Msg> {
        self.bridge.cmd_get_state()
    }

    fn update(&mut self, msg: Msg) -> Cmd<Msg> {
        match msg {
            Msg::RawEvent(ref event) => self.dispatch_event(event),
            msg => self.update_action(msg),
        }
    }

    fn view(&self, frame: &mut Frame) {
        let area = Rect::new(0, 0, frame.width(), frame.height());

        match self.view {
            ActiveView::NowPlaying => self.view_now_playing(area, frame),
            ActiveView::Search => self.view_search(area, frame),
            ActiveView::Devices => self.view_devices(area, frame),
        }
    }

    fn subscriptions(&self) -> Vec<Box<dyn Subscription<Msg>>> {
        vec![Box::new(DaemonEventSub::new(self.bridge.clone()))]
    }
}

impl TuiApp {
    /// Interpret a raw terminal event based on current view and focus state.
    fn dispatch_event(&mut self, event: &Event) -> Cmd<Msg> {
        if self.search_focused {
            return self.dispatch_search_focused(event);
        }

        match event {
            Event::Key(k) if k.is_char('c') && k.modifiers.contains(Modifiers::CTRL) => Cmd::quit(),
            Event::Key(k) if k.code == KeyCode::Escape => self.update_action(Msg::GoNowPlaying),
            Event::Key(k) if k.is_char('/') => self.update_action(Msg::OpenSearch),
            Event::Key(k) if k.is_char('d') => self.update_action(Msg::OpenDevices),
            Event::Key(k) if k.is_char('q') => self.update_action(Msg::Quit),
            Event::Key(k)
                if k.is_char(' ')
                    && (self.view == ActiveView::Search || self.view == ActiveView::Devices) =>
            {
                self.update_action(Msg::Select)
            }
            Event::Key(k) if k.is_char(' ') => self.update_action(Msg::TogglePlayPause),
            Event::Key(k) if k.is_char('n') => self.update_action(Msg::NextTrack),
            Event::Key(k) if k.is_char('p') => self.update_action(Msg::PrevTrack),
            Event::Key(k) if k.is_char('+') || k.is_char('=') => self.update_action(Msg::VolumeUp),
            Event::Key(k) if k.is_char('-') => self.update_action(Msg::VolumeDown),
            Event::Key(k) if k.is_char('s') => self.update_action(Msg::ToggleShuffle),
            Event::Key(k) if k.is_char('r') => self.update_action(Msg::CycleRepeat),
            Event::Key(k) if k.is_char('j') || k.code == KeyCode::Down => {
                self.update_action(Msg::SelectNext)
            }
            Event::Key(k) if k.is_char('k') || k.code == KeyCode::Up => {
                self.update_action(Msg::SelectPrev)
            }
            Event::Key(k) if k.code == KeyCode::Enter => self.update_action(Msg::Select),
            _ => Cmd::none(),
        }
    }

    /// When search input is focused, Esc/Enter have special meaning;
    /// all other keys go to the `TextInput` widget.
    fn dispatch_search_focused(&mut self, event: &Event) -> Cmd<Msg> {
        match event {
            Event::Key(k) if k.is_char('c') && k.modifiers.contains(Modifiers::CTRL) => Cmd::quit(),
            Event::Key(k) if k.code == KeyCode::Escape => {
                self.search_focused = false;
                self.search_input.set_focused(false);
                Cmd::none()
            }
            Event::Key(k) if k.code == KeyCode::Enter => self.submit_search(),
            _ => {
                self.search_input.handle_event(event);
                Cmd::none()
            }
        }
    }

    /// Handle an already-interpreted action message.
    fn update_action(&mut self, msg: Msg) -> Cmd<Msg> {
        match msg {
            Msg::Quit if self.view == ActiveView::Search || self.view == ActiveView::Devices => {
                self.view = ActiveView::NowPlaying;
                Cmd::none()
            }
            Msg::Quit => Cmd::quit(),

            Msg::OpenSearch => {
                self.view = ActiveView::Search;
                self.search_focused = true;
                self.search_input.set_focused(true);
                Cmd::none()
            }
            Msg::OpenDevices => {
                self.view = ActiveView::Devices;
                self.bridge.cmd_get_devices()
            }
            Msg::GoNowPlaying => {
                self.view = ActiveView::NowPlaying;
                self.search_focused = false;
                self.search_input.set_focused(false);
                Cmd::none()
            }

            Msg::SelectNext if self.view == ActiveView::Search => {
                self.move_search_selection(1);
                Cmd::none()
            }
            Msg::SelectPrev if self.view == ActiveView::Search => {
                self.move_search_selection(-1);
                Cmd::none()
            }
            Msg::Select if self.view == ActiveView::Search => self.play_selected(),

            Msg::SelectNext if self.view == ActiveView::Devices => {
                self.move_device_selection(1);
                Cmd::none()
            }
            Msg::SelectPrev if self.view == ActiveView::Devices => {
                self.move_device_selection(-1);
                Cmd::none()
            }
            Msg::Select if self.view == ActiveView::Devices => self.transfer_to_selected(),

            Msg::TogglePlayPause => self.update_playback_toggle(),
            Msg::NextTrack => self.bridge.cmd_fire_and_forget(Request::Next),
            Msg::PrevTrack => self.bridge.cmd_fire_and_forget(Request::Previous),
            Msg::VolumeUp => self.update_volume(true),
            Msg::VolumeDown => self.update_volume(false),
            Msg::ToggleShuffle => self.update_shuffle(),
            Msg::CycleRepeat => self.update_repeat(),

            msg => self.update_common(msg),
        }
    }

    fn update_common(&mut self, msg: Msg) -> Cmd<Msg> {
        match msg {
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
            Msg::SearchResults(tracks) => {
                self.search_results = tracks;
                self.search_focused = false;
                self.search_input.set_focused(false);
                if self.search_results.is_empty() {
                    self.search_list_state.select(None);
                } else {
                    self.search_list_state.select(Some(0));
                }
                Cmd::none()
            }
            Msg::GotDevices(devices) => {
                self.devices = devices;
                if self.devices.is_empty() {
                    self.device_list_state.select(None);
                } else {
                    self.device_list_state.select(Some(0));
                }
                Cmd::none()
            }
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
            _ => Cmd::none(),
        }
    }

    fn move_list_selection(state: &mut ListState, len: usize, direction: i32) {
        if len == 0 {
            return;
        }
        let cur = state.selected().unwrap_or(0);
        let next = if direction > 0 {
            if cur + 1 >= len { 0 } else { cur + 1 }
        } else if cur == 0 {
            len - 1
        } else {
            cur - 1
        };
        state.select(Some(next));
    }

    fn move_search_selection(&mut self, direction: i32) {
        let len = self.search_results.len();
        Self::move_list_selection(&mut self.search_list_state, len, direction);
    }

    fn move_device_selection(&mut self, direction: i32) {
        let len = self.devices.len();
        Self::move_list_selection(&mut self.device_list_state, len, direction);
    }

    fn transfer_to_selected(&mut self) -> Cmd<Msg> {
        if let Some(idx) = self.device_list_state.selected()
            && let Some(device) = self.devices.get(idx)
        {
            let cmd = self.bridge.cmd_transfer(device.id.clone());
            self.view = ActiveView::NowPlaying;
            return cmd;
        }
        Cmd::none()
    }

    fn update_playback_toggle(&mut self) -> Cmd<Msg> {
        if let Some(ref mut state) = self.playback {
            state.status = match state.status {
                PlaybackStatus::Playing => PlaybackStatus::Paused,
                PlaybackStatus::Paused => PlaybackStatus::Playing,
            };
        }
        self.bridge.cmd_fire_and_forget(Request::PlayPause)
    }

    fn update_volume(&mut self, up: bool) -> Cmd<Msg> {
        if let Some(ref mut state) = self.playback {
            state.volume = if up {
                Self::volume_up(state.volume)
            } else {
                Self::volume_down(state.volume)
            };
        }
        let volume = self.playback.as_ref().map_or(Volume::new(50), |s| s.volume);
        self.bridge.cmd_set_volume(volume)
    }

    fn update_shuffle(&mut self) -> Cmd<Msg> {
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

    fn update_repeat(&mut self) -> Cmd<Msg> {
        let mode = if let Some(ref mut state) = self.playback {
            state.repeat = Self::next_repeat(state.repeat);
            state.repeat
        } else {
            RepeatMode::Off
        };
        self.bridge.cmd_fire_and_forget(Request::SetRepeat { mode })
    }

    fn view_now_playing(&self, area: Rect, frame: &mut Frame) {
        match self.playback {
            None => {
                let text = self.error.as_deref().unwrap_or("connecting…");
                Paragraph::new(text).render(area, frame);
            }
            Some(ref state) => {
                let chunks = Flex::vertical()
                    .constraints([
                        Constraint::Fixed(1), // track + artist
                        Constraint::Fixed(1), // progress
                        Constraint::Fixed(1), // status indicators
                        Constraint::Min(0),   // spacer
                        Constraint::Fixed(1), // help line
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
                    ShuffleState::On => " 🔀",
                    ShuffleState::Off => "",
                };
                let repeat = match state.repeat {
                    RepeatMode::Off => "",
                    RepeatMode::Track => " 🔂",
                    RepeatMode::Context => " 🔁",
                };
                let status_line = format!("{status_icon}  vol {}{shuffle}{repeat}", state.volume);
                Paragraph::new(status_line).render(chunks[2], frame);

                // Help line
                let help = "/ search  d devices  space play/pause  n next  p prev  +/- vol  q quit";
                Paragraph::new(help)
                    .style(Style::default().fg(PackedRgba::rgba(128, 128, 128, 255)))
                    .render(chunks[4], frame);

                // Error overlay
                if let Some(ref err) = self.error {
                    let err_area =
                        Rect::new(area.x, area.bottom().saturating_sub(2), area.width, 1);
                    Paragraph::new(format!("⚠ {err}"))
                        .style(Style::default().fg(PackedRgba::rgba(255, 100, 100, 255)))
                        .render(err_area, frame);
                }
            }
        }
    }

    fn view_search(&self, area: Rect, frame: &mut Frame) {
        let chunks = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // search input
                Constraint::Min(1),   // results list
                Constraint::Fixed(1), // now-playing status bar
                Constraint::Fixed(1), // help line
            ])
            .split(area);

        // Search input
        self.search_input.clone().render(chunks[0], frame);

        // Results list
        if self.search_results.is_empty() {
            let msg = if self.search_input.value().is_empty() {
                "Type a query and press Enter to search"
            } else {
                "No results"
            };
            Paragraph::new(msg)
                .style(Style::default().fg(PackedRgba::rgba(128, 128, 128, 255)))
                .render(chunks[1], frame);
        } else {
            let items: Vec<ListItem> = self
                .search_results
                .iter()
                .map(|track| {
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
                    let line = format!(
                        "{} — {} ({})",
                        track.name,
                        artists,
                        format_duration(track.duration)
                    );
                    ListItem::new(line)
                })
                .collect();

            let list = List::new(items)
                .highlight_style(Style::default().fg(PackedRgba::rgba(0, 255, 0, 255)))
                .highlight_symbol("▶ ");

            let mut state = self.search_list_state.clone();
            StatefulWidget::render(&list, chunks[1], frame, &mut state);
        }

        // Now-playing status bar
        if let Some(ref state) = self.playback {
            let icon = match state.status {
                PlaybackStatus::Playing => "▶",
                PlaybackStatus::Paused => "⏸",
            };
            let track_info = state
                .track
                .as_ref()
                .map_or("Nothing playing".to_string(), |t| {
                    let artists = if t.artists.is_empty() {
                        "Unknown".to_string()
                    } else {
                        t.artists
                            .iter()
                            .map(|a| a.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    format!("{} — {}", t.name, artists)
                });
            Paragraph::new(format!("{icon} {track_info}"))
                .style(Style::default().fg(PackedRgba::rgba(180, 180, 180, 255)))
                .render(chunks[2], frame);
        }

        // Help line
        let help = if self.search_focused {
            "Enter search  Esc cancel"
        } else {
            "/ search  j/k navigate  Enter play  Esc now playing  q quit"
        };
        Paragraph::new(help)
            .style(Style::default().fg(PackedRgba::rgba(128, 128, 128, 255)))
            .render(chunks[3], frame);

        // Error overlay
        if let Some(ref err) = self.error {
            let err_area = Rect::new(area.x, area.bottom().saturating_sub(2), area.width, 1);
            Paragraph::new(format!("⚠ {err}"))
                .style(Style::default().fg(PackedRgba::rgba(255, 100, 100, 255)))
                .render(err_area, frame);
        }
    }

    fn view_devices(&self, area: Rect, frame: &mut Frame) {
        let chunks = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // title
                Constraint::Min(1),   // device list
                Constraint::Fixed(1), // help line
            ])
            .split(area);

        Paragraph::new("Playback Devices").render(chunks[0], frame);

        if self.devices.is_empty() {
            Paragraph::new("No devices found")
                .style(Style::default().fg(PackedRgba::rgba(128, 128, 128, 255)))
                .render(chunks[1], frame);
        } else {
            let items: Vec<ListItem> = self
                .devices
                .iter()
                .map(|dev| {
                    let active = if dev.active.is_active() {
                        " [active]"
                    } else {
                        ""
                    };
                    let line = format!(
                        "{} ({}){active}",
                        dev.name,
                        format_device_type(dev.device_type),
                    );
                    ListItem::new(line)
                })
                .collect();

            let list = List::new(items)
                .highlight_style(Style::default().fg(PackedRgba::rgba(0, 255, 0, 255)))
                .highlight_symbol("▶ ");

            let mut state = self.device_list_state.clone();
            StatefulWidget::render(&list, chunks[1], frame, &mut state);
        }

        let help = "j/k navigate  Enter/Space transfer  Esc back  q back";
        Paragraph::new(help)
            .style(Style::default().fg(PackedRgba::rgba(128, 128, 128, 255)))
            .render(chunks[2], frame);
    }
}

fn format_device_type(dt: sp_core::DeviceType) -> &'static str {
    match dt {
        sp_core::DeviceType::Computer => "Computer",
        sp_core::DeviceType::Smartphone => "Smartphone",
        sp_core::DeviceType::Speaker => "Speaker",
        sp_core::DeviceType::Other => "Other",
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
    use sp_core::TrackId;

    use super::*;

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
    fn quit_from_search_goes_to_now_playing() {
        let mut app = test_app();
        app.view = ActiveView::Search;
        let cmd = app.update(Msg::Quit);
        assert!(matches!(cmd, Cmd::None));
        assert_eq!(app.view, ActiveView::NowPlaying);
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
    fn volume_up_increases_by_step() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());
        app.update(Msg::VolumeUp);
        assert_eq!(app.playback.as_ref().unwrap().volume.get(), 80);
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
    fn open_search_switches_view() {
        let mut app = test_app();
        app.update(Msg::OpenSearch);
        assert_eq!(app.view, ActiveView::Search);
        assert!(app.search_focused);
    }

    #[test]
    fn search_results_populates_list() {
        let mut app = test_app();
        app.view = ActiveView::Search;
        let tracks = vec![sample_track()];
        app.update(Msg::SearchResults(tracks.clone()));
        assert_eq!(app.search_results.len(), 1);
        assert_eq!(app.search_list_state.selected(), Some(0));
    }

    #[test]
    fn select_next_wraps_around() {
        let mut app = test_app();
        app.view = ActiveView::Search;
        app.search_results = vec![sample_track(), sample_track()];
        app.search_list_state.select(Some(1));
        app.update(Msg::SelectNext);
        assert_eq!(app.search_list_state.selected(), Some(0));
    }

    #[test]
    fn select_prev_wraps_around() {
        let mut app = test_app();
        app.view = ActiveView::Search;
        app.search_results = vec![sample_track(), sample_track()];
        app.search_list_state.select(Some(0));
        app.update(Msg::SelectPrev);
        assert_eq!(app.search_list_state.selected(), Some(1));
    }

    #[test]
    fn format_duration_formats_correctly() {
        assert_eq!(format_duration(Duration::from_secs(0)), "0:00");
        assert_eq!(format_duration(Duration::from_secs(5)), "0:05");
        assert_eq!(format_duration(Duration::from_secs(65)), "1:05");
        assert_eq!(format_duration(Duration::from_secs(3661)), "61:01");
    }

    #[test]
    fn init_returns_task_command() {
        let mut app = test_app();
        let cmd = app.init();
        assert!(matches!(cmd, Cmd::Task(..)));
    }
}
