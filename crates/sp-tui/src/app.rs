use std::path::PathBuf;
use std::time::Duration;

use ftui::Cmd;
use ftui::Event;
use ftui::Frame;
use ftui::KeyCode;
use ftui::Model;
use ftui::Modifiers;
use ftui::Style;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::runtime::subscription::Subscription;
use ftui::text::Line;
use ftui::text::Span;
use ftui::widgets::StatefulWidget;
use ftui::widgets::Widget;
use ftui::widgets::block::Block;
use ftui::widgets::borders::BorderType;
use ftui::widgets::borders::Borders;
use ftui::widgets::input::TextInput;
use ftui::widgets::list::List;
use ftui::widgets::list::ListItem;
use ftui::widgets::list::ListState;
use ftui::widgets::paragraph::Paragraph;
use ftui::widgets::progress::ProgressBar;
use ftui_extras::canvas::Canvas;
use ftui_extras::canvas::Mode;
use ftui_extras::canvas::Painter;
use sp_core::DeviceInfo;
use sp_core::PlayState;
use sp_core::PlaybackStatus;
use sp_core::RepeatMode;
use sp_core::SearchResults;
use sp_core::ShuffleState;
use sp_core::Track;
use sp_core::TrackId;
use sp_core::Volume;
use sp_protocol::Request;
use tokio::runtime::Handle;

use crate::bridge::DaemonBridge;
use crate::msg::Msg;
use crate::subscription::DaemonEventSub;
use crate::theme;

/// Which top-level view the TUI is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveView {
    /// Now-playing screen with track info, progress, and controls.
    NowPlaying,
    /// Search with text input and results.
    Search,
    /// Device picker — switch playback target.
    Devices,
    /// Queue — upcoming tracks.
    Queue,
}

/// An entry in the flattened search result list.
///
/// Search results are displayed as a single scrollable list with section
/// headers separating tracks, albums, artists, and playlists. Each entry
/// is either a header (not selectable) or a result item.
#[derive(Debug, Clone)]
enum SearchEntry {
    /// Section header (e.g., "Tracks", "Albums").
    Header(String),
    /// A track result. Stores the track ID for playback.
    Track { display: String, track_id: TrackId },
    /// An album result.
    Album { display: String },
    /// An artist result.
    Artist { display: String },
    /// A playlist result.
    Playlist { display: String },
}

impl SearchEntry {
    fn is_header(&self) -> bool {
        matches!(self, Self::Header(_))
    }
}

/// Volume adjustment step per key press.
const VOLUME_STEP: u8 = 5;
/// Delay before auto-search fires after the last keystroke.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(400);

/// Application state for the TUI.
pub struct TuiApp {
    /// Current playback state from the daemon, if known.
    playback: Option<PlayState>,
    /// Which view is active.
    view: ActiveView,
    /// Last error message to display (cleared on next successful command).
    error: Option<String>,
    /// Bridge for daemon communication.
    bridge: DaemonBridge,
    /// Search text input.
    search_input: TextInput,
    /// Whether the search input is focused (accepting keystrokes).
    search_focused: bool,
    /// Search results from the last query.
    search_results: SearchResults,
    /// Flattened search entries for display (headers + items).
    search_entries: Vec<SearchEntry>,
    /// List selection state for search results.
    search_list_state: ListState,
    /// Available playback devices.
    devices: Vec<DeviceInfo>,
    /// List selection state for device picker.
    device_list_state: ListState,
    /// Upcoming tracks in the playback queue.
    queue_tracks: Vec<Track>,
    /// List selection state for queue view.
    queue_list_state: ListState,
    /// Tick counter for animation.
    tick: u64,
    /// Simulated spectrum data (32 frequency bands).
    spectrum: Vec<f64>,
    /// Monotonic counter incremented each time the search input changes.
    /// A debounced search fires only if its generation still matches.
    search_generation: u64,
    /// The query string that was last actually submitted to the daemon,
    /// so we don't re-search the same text.
    last_searched_query: String,
}

impl TuiApp {
    /// Create a new TUI app connected to the daemon at `socket_path`.
    #[must_use]
    pub fn new(socket_path: PathBuf, handle: Handle) -> Self {
        Self {
            playback: None,
            view: ActiveView::NowPlaying,
            error: None,
            bridge: DaemonBridge::new(socket_path, handle),
            search_input: TextInput::new(),
            search_focused: false,
            search_results: SearchResults::default(),
            search_entries: Vec::new(),
            search_list_state: ListState::default(),
            devices: Vec::new(),
            device_list_state: ListState::default(),
            queue_tracks: Vec::new(),
            queue_list_state: ListState::default(),
            tick: 0,
            spectrum: vec![0.0; 32],
            search_generation: 0,
            last_searched_query: String::new(),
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

    /// Submit the current search query immediately (Enter key).
    fn submit_search(&mut self) -> Cmd<Msg> {
        let query = self.search_input.value().trim().to_string();
        if query.is_empty() {
            return Cmd::none();
        }
        self.search_focused = false;
        self.search_input.set_focused(false);
        self.last_searched_query.clone_from(&query);
        self.bridge.cmd_search(query)
    }

    /// Start a debounce timer for auto-search. Each keystroke bumps the
    /// generation; only the latest timer will match and fire.
    fn schedule_debounced_search(&mut self) -> Cmd<Msg> {
        self.search_generation += 1;
        let generation = self.search_generation;
        let query = self.search_input.value().trim().to_string();
        if query.is_empty() || query == self.last_searched_query {
            return Cmd::none();
        }
        Cmd::task(move || {
            std::thread::sleep(SEARCH_DEBOUNCE);
            Msg::DebouncedSearch { generation, query }
        })
    }

    /// Build the flattened entry list from grouped search results.
    fn rebuild_search_entries(&mut self) {
        self.search_entries.clear();

        if !self.search_results.tracks.is_empty() {
            self.search_entries.push(SearchEntry::Header(format!(
                "Tracks ({})",
                self.search_results.tracks.len()
            )));
            for track in &self.search_results.tracks {
                let artists = format_artists(&track.artists);
                let dur = format_duration(track.duration);
                self.search_entries.push(SearchEntry::Track {
                    display: format!("{} — {} ({})", track.name, artists, dur),
                    track_id: track.id.clone(),
                });
            }
        }

        if !self.search_results.albums.is_empty() {
            self.search_entries.push(SearchEntry::Header(format!(
                "Albums ({})",
                self.search_results.albums.len()
            )));
            for album in &self.search_results.albums {
                let display = if album.artists.is_empty() {
                    album.name.clone()
                } else {
                    format!("{} — {}", album.name, format_artists(&album.artists))
                };
                self.search_entries.push(SearchEntry::Album { display });
            }
        }

        if !self.search_results.artists.is_empty() {
            self.search_entries.push(SearchEntry::Header(format!(
                "Artists ({})",
                self.search_results.artists.len()
            )));
            for artist in &self.search_results.artists {
                self.search_entries.push(SearchEntry::Artist {
                    display: artist.name.clone(),
                });
            }
        }

        if !self.search_results.playlists.is_empty() {
            self.search_entries.push(SearchEntry::Header(format!(
                "Playlists ({})",
                self.search_results.playlists.len()
            )));
            for playlist in &self.search_results.playlists {
                self.search_entries.push(SearchEntry::Playlist {
                    display: format!("{} — {}", playlist.name, playlist.owner),
                });
            }
        }
    }

    /// Find the first selectable (non-header) entry index.
    fn first_selectable_entry(&self) -> Option<usize> {
        self.search_entries.iter().position(|e| !e.is_header())
    }

    /// Play the currently selected search result.
    fn play_selected(&mut self) -> Cmd<Msg> {
        if let Some(idx) = self.search_list_state.selected()
            && let Some(SearchEntry::Track { track_id, .. }) = self.search_entries.get(idx)
        {
            return self.bridge.cmd_play_track(track_id.clone());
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
        let show_cursor = self.view == ActiveView::Search && self.search_focused;
        frame.set_cursor_visible(show_cursor);

        let area = Rect::new(0, 0, frame.width(), frame.height());

        match self.view {
            ActiveView::NowPlaying => self.view_now_playing(area, frame),
            ActiveView::Search => self.view_search(area, frame),
            ActiveView::Devices => self.view_devices(area, frame),
            ActiveView::Queue => self.view_queue(area, frame),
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
            Event::Key(k) if k.is_char('u') => self.update_action(Msg::OpenQueue),
            Event::Key(k) if k.is_char('q') => self.update_action(Msg::Quit),
            Event::Key(k)
                if k.is_char(' ')
                    && matches!(
                        self.view,
                        ActiveView::Search | ActiveView::Devices | ActiveView::Queue
                    ) =>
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
                let before = self.search_input.value().to_string();
                self.search_input.handle_event(event);
                let after = self.search_input.value().to_string();
                if before == after {
                    Cmd::none()
                } else {
                    self.schedule_debounced_search()
                }
            }
        }
    }

    /// Handle an already-interpreted action message.
    fn update_action(&mut self, msg: Msg) -> Cmd<Msg> {
        match msg {
            Msg::Quit
                if matches!(
                    self.view,
                    ActiveView::Search | ActiveView::Devices | ActiveView::Queue
                ) =>
            {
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
            Msg::OpenQueue => {
                self.view = ActiveView::Queue;
                self.bridge.cmd_get_queue()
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

            Msg::SelectNext if self.view == ActiveView::Queue => {
                self.move_queue_selection(1);
                Cmd::none()
            }
            Msg::SelectPrev if self.view == ActiveView::Queue => {
                self.move_queue_selection(-1);
                Cmd::none()
            }
            Msg::Select if self.view == ActiveView::Queue => self.play_selected_queue_track(),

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
            Msg::DebouncedSearch { generation, query } => {
                if generation == self.search_generation && query != self.last_searched_query {
                    self.last_searched_query.clone_from(&query);
                    self.bridge.cmd_search(query)
                } else {
                    Cmd::none()
                }
            }
            Msg::SearchResults(results) => {
                self.search_results = results;
                self.rebuild_search_entries();
                self.search_list_state.select(self.first_selectable_entry());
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
            Msg::GotQueue(tracks) => {
                self.queue_tracks = tracks;
                if self.queue_tracks.is_empty() {
                    self.queue_list_state.select(None);
                } else {
                    self.queue_list_state.select(Some(0));
                }
                Cmd::none()
            }
            Msg::Tick => {
                self.tick += 1;
                if let Some(ref mut state) = self.playback
                    && state.status.is_playing()
                {
                    state.progress += Duration::from_secs(1);
                    self.update_spectrum();
                } else {
                    // Decay spectrum when paused
                    for v in &mut self.spectrum {
                        *v *= 0.85;
                    }
                }
                Cmd::none()
            }
            _ => Cmd::none(),
        }
    }

    fn move_search_selection(&mut self, direction: i32) {
        let len = self.search_entries.len();
        if len == 0 {
            return;
        }
        let cur = self.search_list_state.selected().unwrap_or(0);
        // Move in the given direction, skipping header entries.
        let mut next = cur;
        for _ in 0..len {
            next = if direction > 0 {
                if next + 1 >= len { 0 } else { next + 1 }
            } else if next == 0 {
                len - 1
            } else {
                next - 1
            };
            if !self.search_entries[next].is_header() {
                break;
            }
        }
        self.search_list_state.select(Some(next));
    }

    fn move_device_selection(&mut self, direction: i32) {
        let len = self.devices.len();
        move_list_selection(&mut self.device_list_state, len, direction);
    }

    fn move_queue_selection(&mut self, direction: i32) {
        let len = self.queue_tracks.len();
        move_list_selection(&mut self.queue_list_state, len, direction);
    }

    fn play_selected_queue_track(&mut self) -> Cmd<Msg> {
        if let Some(idx) = self.queue_list_state.selected()
            && let Some(track) = self.queue_tracks.get(idx)
        {
            return self.bridge.cmd_play_track(track.id.clone());
        }
        Cmd::none()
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

    /// Advance the simulated spectrum visualizer.
    fn update_spectrum(&mut self) {
        // Wrap tick to stay within f64 mantissa precision (u32 range).
        let phase = (self.tick % 100_000) as u32;
        let t = f64::from(phase) * 0.15;
        let len = u32::try_from(self.spectrum.len()).unwrap_or(u32::MAX);
        for (i, v) in self.spectrum.iter_mut().enumerate() {
            let idx = u32::try_from(i).unwrap_or(u32::MAX);
            let freq = f64::from(idx) / f64::from(len);
            let wave1 = (t + freq * 6.0).sin() * 0.4 + 0.4;
            let wave2 = (t * 1.3 + freq * 10.0).cos() * 0.3 + 0.3;
            let wave3 = (t * 0.7 + freq * 3.0).sin() * 0.2;
            let target = (wave1 + wave2 + wave3).clamp(0.0, 1.0);
            // Smooth toward target with fast attack, slow decay
            if target > *v {
                *v += (target - *v) * 0.6;
            } else {
                *v += (target - *v) * 0.15;
            }
        }
    }

    fn view_now_playing(&self, area: Rect, frame: &mut Frame) {
        let outer = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .title(" Now Playing ")
            .style(theme::border());
        let inner = outer.inner(area);
        outer.render(area, frame);

        if inner.is_empty() {
            return;
        }

        match self.playback {
            None => {
                if let Some(ref err) = self.error {
                    Paragraph::new(format!("⚠ {err}"))
                        .style(theme::error())
                        .render(inner, frame);
                } else {
                    Paragraph::new("Connecting…")
                        .style(theme::muted())
                        .render(inner, frame);
                }
            }
            Some(ref state) => {
                let has_spectrum = state.status.is_playing() && inner.height > 10;
                let chunks = Flex::vertical()
                    .constraints(if has_spectrum {
                        vec![
                            Constraint::Fixed(3), // track info
                            Constraint::Fixed(1), // spacer
                            Constraint::Fixed(1), // progress bar
                            Constraint::Fixed(1), // time + status
                            Constraint::Fixed(1), // spacer
                            Constraint::Min(4),   // spectrum
                            Constraint::Fixed(1), // help
                        ]
                    } else {
                        vec![
                            Constraint::Fixed(3), // track info
                            Constraint::Fixed(1), // spacer
                            Constraint::Fixed(1), // progress bar
                            Constraint::Fixed(1), // time + status
                            Constraint::Min(0),   // spacer
                            Constraint::Fixed(0), // no spectrum
                            Constraint::Fixed(1), // help
                        ]
                    })
                    .split(inner);

                render_track_info(state, chunks[0], frame);

                // Progress bar
                let ratio = state.track.as_ref().map_or(0.0, |t| {
                    if t.duration.as_secs() == 0 {
                        0.0
                    } else {
                        state.progress.as_secs_f64() / t.duration.as_secs_f64()
                    }
                });
                let elapsed = format_duration(state.progress);
                let total = state
                    .track
                    .as_ref()
                    .map_or_else(|| "--:--".to_string(), |t| format_duration(t.duration));
                let label = format!("{elapsed} / {total}");
                ProgressBar::new()
                    .ratio(ratio.clamp(0.0, 1.0))
                    .label(&label)
                    .style(Style::new().fg(theme::BRIGHT))
                    .gauge_style(theme::progress_filled())
                    .render(chunks[2], frame);

                render_status_line(state, chunks[3], frame);

                if has_spectrum && chunks[5].height >= 2 {
                    self.render_spectrum(chunks[5], frame);
                }

                render_help_line(
                    "/ search  u queue  d devices  ␣ play/pause  n/p skip  +/- vol  s shfl  r rpt  q quit",
                    chunks[6],
                    frame,
                );

                self.render_error(inner, frame);
            }
        }
    }

    fn render_spectrum(&self, area: Rect, frame: &mut Frame) {
        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .style(Style::new().fg(theme::DIM));
        let inner = block.inner(area);
        block.render(area, frame);

        if inner.is_empty() {
            return;
        }

        let mut painter = Painter::for_area(inner, Mode::Braille);
        let (canvas_w, canvas_h) = painter.size();
        let bands = self.spectrum.len().max(1);
        let col_width = (usize::from(canvas_w) / bands).max(1);

        for (i, &val) in self.spectrum.iter().enumerate() {
            let height = f64_to_i32(val * f64::from(canvas_h), 0, i32::from(canvas_h));
            let x_start = i32::try_from(i.saturating_mul(col_width)).unwrap_or(i32::MAX);

            let frac = f64::from(u32::try_from(i).unwrap_or(u32::MAX))
                / f64::from(u32::try_from(bands).unwrap_or(1));
            let color = spectrum_color(frac);

            let col_w = i32::try_from(col_width).unwrap_or(i32::MAX);
            for dx in 0..col_w {
                let x_pos = x_start.saturating_add(dx);
                if x_pos >= i32::from(canvas_w) {
                    break;
                }
                let baseline = i32::from(canvas_h) - 1;
                for dy in 0..height {
                    painter.point_colored(x_pos, baseline - dy, color);
                }
            }
        }

        Canvas::from_painter(&painter)
            .style(Style::new().fg(theme::GREEN))
            .render(inner, frame);
    }

    fn view_search(&self, area: Rect, frame: &mut Frame) {
        let outer = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .title(" Search ")
            .style(if self.search_focused {
                theme::border_focused()
            } else {
                theme::border()
            });
        let inner = outer.inner(area);
        outer.render(area, frame);

        if inner.is_empty() {
            return;
        }

        let chunks = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // search input
                Constraint::Fixed(1), // spacer
                Constraint::Min(1),   // results
                Constraint::Fixed(1), // status bar
                Constraint::Fixed(1), // help
            ])
            .split(inner);

        let mut input = self.search_input.clone();
        input = input
            .with_style(Style::new().fg(theme::WHITE))
            .with_cursor_style(Style::new().fg(theme::GREEN))
            .with_placeholder("Search…")
            .with_placeholder_style(theme::muted());
        input.render(chunks[0], frame);

        if self.search_entries.is_empty() {
            let msg = if self.search_input.value().is_empty() {
                "Type to search"
            } else {
                "No results"
            };
            Paragraph::new(msg)
                .style(theme::muted())
                .render(chunks[2], frame);
        } else {
            let items: Vec<ListItem> = self
                .search_entries
                .iter()
                .map(|entry| match entry {
                    SearchEntry::Header(label) => {
                        ListItem::new(Line::from(Span::styled(label, theme::search_header())))
                    }
                    SearchEntry::Track { display, .. }
                    | SearchEntry::Album { display }
                    | SearchEntry::Artist { display }
                    | SearchEntry::Playlist { display } => ListItem::new(format!("  {display}")),
                })
                .collect();

            let list = List::new(items)
                .style(theme::list_normal())
                .highlight_style(theme::list_selected())
                .highlight_symbol("▶ ");

            let mut state = self.search_list_state.clone();
            StatefulWidget::render(&list, chunks[2], frame, &mut state);
        }

        self.render_mini_status(chunks[3], frame);

        let help = if self.search_focused {
            "Enter search  Esc cancel"
        } else {
            "/ search  j/k navigate  Enter/␣ play  Esc back  q back"
        };
        render_help_line(help, chunks[4], frame);
        self.render_error(inner, frame);
    }

    fn view_devices(&self, area: Rect, frame: &mut Frame) {
        let outer = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .title(" Devices ")
            .style(theme::border());
        let inner = outer.inner(area);
        outer.render(area, frame);

        if inner.is_empty() {
            return;
        }

        let chunks = Flex::vertical()
            .constraints([
                Constraint::Min(1),   // device list
                Constraint::Fixed(1), // status bar
                Constraint::Fixed(1), // help
            ])
            .split(inner);

        if self.devices.is_empty() {
            Paragraph::new("No devices found")
                .style(theme::muted())
                .render(chunks[0], frame);
        } else {
            let items: Vec<ListItem> = self
                .devices
                .iter()
                .map(|dev| {
                    let active = if dev.active.is_active() {
                        " ● active"
                    } else {
                        ""
                    };
                    ListItem::new(format!(
                        "{} ({}){active}",
                        dev.name,
                        format_device_type(dev.device_type),
                    ))
                })
                .collect();

            let list = List::new(items)
                .style(theme::list_normal())
                .highlight_style(theme::list_selected())
                .highlight_symbol("▶ ");

            let mut state = self.device_list_state.clone();
            StatefulWidget::render(&list, chunks[0], frame, &mut state);
        }

        self.render_mini_status(chunks[1], frame);
        render_help_line(
            "j/k navigate  Enter/␣ transfer  Esc back  q back",
            chunks[2],
            frame,
        );
        self.render_error(inner, frame);
    }

    fn view_queue(&self, area: Rect, frame: &mut Frame) {
        let outer = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .title(" Queue ")
            .style(theme::border());
        let inner = outer.inner(area);
        outer.render(area, frame);

        if inner.is_empty() {
            return;
        }

        let chunks = Flex::vertical()
            .constraints([
                Constraint::Min(1),   // track list
                Constraint::Fixed(1), // status bar
                Constraint::Fixed(1), // help
            ])
            .split(inner);

        if self.queue_tracks.is_empty() {
            Paragraph::new("Queue is empty")
                .style(theme::muted())
                .render(chunks[0], frame);
        } else {
            let items: Vec<ListItem> = self
                .queue_tracks
                .iter()
                .enumerate()
                .map(|(i, track)| {
                    let name = &track.name;
                    let artists = format_artists(&track.artists);
                    let dur = format_duration(track.duration);
                    let num = i + 1;
                    ListItem::new(format!("{num:>3}  {name} — {artists}  ({dur})"))
                })
                .collect();

            let list = List::new(items)
                .style(theme::list_normal())
                .highlight_style(theme::list_selected())
                .highlight_symbol("▶ ");

            let mut state = self.queue_list_state.clone();
            StatefulWidget::render(&list, chunks[0], frame, &mut state);
        }

        self.render_mini_status(chunks[1], frame);
        render_help_line(
            "j/k navigate  Enter/␣ play  Esc back  q back",
            chunks[2],
            frame,
        );
        self.render_error(inner, frame);
    }

    fn render_mini_status(&self, area: Rect, frame: &mut Frame) {
        if let Some(ref state) = self.playback {
            let (icon, style) = match state.status {
                PlaybackStatus::Playing => ("▶", theme::playing()),
                PlaybackStatus::Paused => ("⏸", theme::paused()),
            };
            let info = state
                .track
                .as_ref()
                .map_or("Nothing playing".to_string(), |t| {
                    let artists = format_artists(&t.artists);
                    format!("{} — {}", t.name, artists)
                });
            let line = Line::from_spans([
                Span::styled(icon, style),
                Span::raw(" "),
                Span::styled(info, theme::body()),
            ]);
            Paragraph::new(line).render(area, frame);
        }
    }

    fn render_error(&self, area: Rect, frame: &mut Frame) {
        if let Some(ref err) = self.error {
            let y = area.bottom().saturating_sub(2);
            if y >= area.y {
                let err_area = Rect::new(area.x, y, area.width, 1);
                Paragraph::new(format!("⚠ {err}"))
                    .style(theme::error())
                    .render(err_area, frame);
            }
        }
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

fn render_track_info(state: &PlayState, area: Rect, frame: &mut Frame) {
    let rows = Flex::vertical()
        .constraints([
            Constraint::Fixed(1),
            Constraint::Fixed(1),
            Constraint::Fixed(1),
        ])
        .split(area);

    match state.track {
        Some(ref track) => {
            let artists = format_artists(&track.artists);
            Paragraph::new(Line::from(Span::styled(&track.name, theme::track_name())))
                .render(rows[0], frame);
            Paragraph::new(Line::from(Span::styled(&artists, theme::artist())))
                .render(rows[1], frame);
            Paragraph::new(Line::from(Span::styled(&track.album.name, theme::album())))
                .render(rows[2], frame);
        }
        None => {
            Paragraph::new(Line::from(Span::styled("No track", theme::muted())))
                .render(rows[0], frame);
        }
    }
}

fn render_status_line(state: &PlayState, area: Rect, frame: &mut Frame) {
    let (icon, icon_style) = match state.status {
        PlaybackStatus::Playing => ("▶", theme::playing()),
        PlaybackStatus::Paused => ("⏸", theme::paused()),
    };

    let mut spans = vec![Span::styled(icon, icon_style), Span::raw("  ")];

    let vol_icon = if state.volume.get() == 0 {
        "🔇"
    } else if state.volume.get() < 30 {
        "🔈"
    } else if state.volume.get() < 70 {
        "🔉"
    } else {
        "🔊"
    };
    spans.push(Span::styled(
        format!("{vol_icon} {}", state.volume),
        theme::body(),
    ));

    if state.shuffle == ShuffleState::On {
        spans.push(Span::raw("  "));
        spans.push(Span::styled("🔀 on", theme::active_badge()));
    }

    match state.repeat {
        RepeatMode::Off => {}
        RepeatMode::Track => {
            spans.push(Span::raw("  "));
            spans.push(Span::styled("🔂 track", theme::active_badge()));
        }
        RepeatMode::Context => {
            spans.push(Span::raw("  "));
            spans.push(Span::styled("🔁 all", theme::active_badge()));
        }
    }

    let line = Line::from_spans(spans);
    Paragraph::new(line).render(area, frame);
}

fn render_help_line(text: &str, area: Rect, frame: &mut Frame) {
    Paragraph::new(text)
        .style(theme::help())
        .render(area, frame);
}

/// Clamp and round an `f64` into an `i32` range.
fn f64_to_i32(val: f64, min: i32, max: i32) -> i32 {
    let clamped = val.round().clamp(f64::from(min), f64::from(max));
    // After clamping to i32 range, the integer part fits.
    #[allow(clippy::cast_possible_truncation)]
    let result = clamped as i32;
    result
}

/// Interpolate between the spectrum low and high colors.
fn spectrum_color(frac: f64) -> ftui::PackedRgba {
    let inv = 1.0 - frac;
    let red = (f64::from(theme::SPEC_LOW.r()) * inv + f64::from(theme::SPEC_HIGH.r()) * frac)
        .round()
        .clamp(0.0, 255.0);
    let green = (f64::from(theme::SPEC_LOW.g()) * inv + f64::from(theme::SPEC_HIGH.g()) * frac)
        .round()
        .clamp(0.0, 255.0);
    let blue = (f64::from(theme::SPEC_LOW.b()) * inv + f64::from(theme::SPEC_HIGH.b()) * frac)
        .round()
        .clamp(0.0, 255.0);
    // SAFETY: clamped to 0..=255 above
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    ftui::PackedRgba::rgb(red as u8, green as u8, blue as u8)
}

fn format_artists(artists: &[sp_core::Artist]) -> String {
    if artists.is_empty() {
        return "Unknown Artist".to_string();
    }
    artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_device_type(dt: sp_core::DeviceType) -> &'static str {
    match dt {
        sp_core::DeviceType::Computer => "Computer",
        sp_core::DeviceType::Smartphone => "Smartphone",
        sp_core::DeviceType::Speaker => "Speaker",
        sp_core::DeviceType::Other => "Other",
    }
}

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
    use sp_core::Playlist;
    use sp_core::PlaylistId;
    use sp_core::Track;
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

    fn sample_search_results() -> SearchResults {
        SearchResults {
            tracks: vec![sample_track()],
            albums: vec![Album {
                id: AlbumId::new("al2".to_string()),
                name: "Result Album".to_string(),
                artists: vec![Artist {
                    id: ArtistId::new("a2".to_string()),
                    name: "Album Artist".to_string(),
                }],
                images: vec![],
            }],
            artists: vec![Artist {
                id: ArtistId::new("a3".to_string()),
                name: "Result Artist".to_string(),
            }],
            playlists: vec![Playlist {
                id: PlaylistId::new("pl1".to_string()),
                name: "Result Playlist".to_string(),
                owner: "owner".to_string(),
                tracks: vec![],
            }],
        }
    }

    #[test]
    fn search_results_populates_grouped_list() {
        let mut app = test_app();
        app.view = ActiveView::Search;
        app.update(Msg::SearchResults(sample_search_results()));
        assert_eq!(app.search_results.tracks.len(), 1);
        assert_eq!(app.search_results.albums.len(), 1);
        assert_eq!(app.search_results.artists.len(), 1);
        assert_eq!(app.search_results.playlists.len(), 1);
        // Entries: 4 headers + 4 items = 8
        assert_eq!(app.search_entries.len(), 8);
        // First selectable should be the first track (index 1, after the header)
        assert_eq!(app.search_list_state.selected(), Some(1));
    }

    #[test]
    fn search_selection_skips_headers() {
        let mut app = test_app();
        app.view = ActiveView::Search;
        app.update(Msg::SearchResults(sample_search_results()));
        // Start at index 1 (first track)
        assert_eq!(app.search_list_state.selected(), Some(1));
        // Move down — should skip the "Albums" header (index 2) and land on index 3
        app.update(Msg::SelectNext);
        assert_eq!(app.search_list_state.selected(), Some(3));
    }

    #[test]
    fn select_next_wraps_around() {
        let mut app = test_app();
        app.view = ActiveView::Search;
        let results = SearchResults {
            tracks: vec![sample_track(), sample_track()],
            albums: vec![],
            artists: vec![],
            playlists: vec![],
        };
        app.update(Msg::SearchResults(results));
        // Entries: 1 header + 2 tracks = 3
        // Select last track (index 2)
        app.search_list_state.select(Some(2));
        app.update(Msg::SelectNext);
        // Should wrap to first track (index 1, skipping header at 0)
        assert_eq!(app.search_list_state.selected(), Some(1));
    }

    #[test]
    fn select_prev_wraps_around() {
        let mut app = test_app();
        app.view = ActiveView::Search;
        let results = SearchResults {
            tracks: vec![sample_track(), sample_track()],
            albums: vec![],
            artists: vec![],
            playlists: vec![],
        };
        app.update(Msg::SearchResults(results));
        // Select first track (index 1)
        app.search_list_state.select(Some(1));
        app.update(Msg::SelectPrev);
        // Should wrap to last track (index 2, skipping header at 0)
        assert_eq!(app.search_list_state.selected(), Some(2));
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

    #[test]
    fn open_queue_switches_view() {
        let mut app = test_app();
        let cmd = app.update(Msg::OpenQueue);
        assert_eq!(app.view, ActiveView::Queue);
        // Should return a task to fetch the queue
        assert!(matches!(cmd, Cmd::Task(..)));
    }

    #[test]
    fn got_queue_populates_tracks() {
        let mut app = test_app();
        app.view = ActiveView::Queue;
        let tracks = vec![sample_track(), sample_track()];
        app.update(Msg::GotQueue(tracks));
        assert_eq!(app.queue_tracks.len(), 2);
        assert_eq!(app.queue_list_state.selected(), Some(0));
    }

    #[test]
    fn got_queue_empty_selects_none() {
        let mut app = test_app();
        app.view = ActiveView::Queue;
        app.update(Msg::GotQueue(vec![]));
        assert!(app.queue_tracks.is_empty());
        assert_eq!(app.queue_list_state.selected(), None);
    }

    #[test]
    fn queue_selection_navigates() {
        let mut app = test_app();
        app.view = ActiveView::Queue;
        app.queue_tracks = vec![sample_track(), sample_track(), sample_track()];
        app.queue_list_state.select(Some(0));

        app.update(Msg::SelectNext);
        assert_eq!(app.queue_list_state.selected(), Some(1));

        app.update(Msg::SelectNext);
        assert_eq!(app.queue_list_state.selected(), Some(2));

        // Wraps around
        app.update(Msg::SelectNext);
        assert_eq!(app.queue_list_state.selected(), Some(0));
    }

    #[test]
    fn queue_selection_navigates_up() {
        let mut app = test_app();
        app.view = ActiveView::Queue;
        app.queue_tracks = vec![sample_track(), sample_track(), sample_track()];
        app.queue_list_state.select(Some(0));

        // Wraps to end
        app.update(Msg::SelectPrev);
        assert_eq!(app.queue_list_state.selected(), Some(2));

        app.update(Msg::SelectPrev);
        assert_eq!(app.queue_list_state.selected(), Some(1));
    }

    #[test]
    fn quit_from_queue_goes_to_now_playing() {
        let mut app = test_app();
        app.view = ActiveView::Queue;
        let cmd = app.update(Msg::Quit);
        assert!(matches!(cmd, Cmd::None));
        assert_eq!(app.view, ActiveView::NowPlaying);
    }
}
