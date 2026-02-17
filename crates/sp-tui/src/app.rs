use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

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
use ftui_extras::canvas::CanvasRef;
use ftui_extras::canvas::Mode;
use ftui_extras::canvas::Painter;
use sp_core::Album;
use sp_core::AlbumId;
use sp_core::ArtistId;
use sp_core::DeviceInfo;
use sp_core::PlayState;
use sp_core::PlaybackStatus;
use sp_core::Playlist;
use sp_core::PlaylistId;
use sp_core::RepeatMode;
use sp_core::SearchResults;
use sp_core::ShuffleState;
use sp_core::Track;
use sp_core::TrackId;
use sp_core::Volume;
use sp_protocol::Request;
use tokio::runtime::Handle;

use crate::album_art;
use crate::album_art::ArtRenderer;
use crate::big_text;
use crate::bridge::DaemonBridge;
use crate::fmt::format_artists;
use crate::fmt::format_duration;
use crate::layout;
use crate::layout::LayoutMode;
use crate::msg::Msg;
use crate::now_playing_bar;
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
    /// Library — saved tracks, albums, playlists, and drill-down views.
    Library,
}

/// Which sub-view the library is showing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryView {
    /// The user's saved tracks.
    SavedTracks,
    /// The user's saved albums.
    SavedAlbums,
    /// The user's saved playlists.
    SavedPlaylists,
    /// An album's track listing.
    AlbumTracks {
        album_id: AlbumId,
        album_name: String,
    },
    /// An artist's discography.
    ArtistAlbums {
        artist_id: ArtistId,
        artist_name: String,
    },
    /// A playlist's track listing.
    PlaylistTracks {
        playlist_id: PlaylistId,
        playlist_name: String,
    },
}

/// An entry in the library breadcrumb trail for back-navigation.
#[derive(Debug, Clone)]
struct LibraryBreadcrumb {
    view: LibraryView,
    /// For list views, preserve which item was selected.
    selected: Option<usize>,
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

/// Cached debug telemetry — snapshotted once per tick in `update()`,
/// read by `view()` with zero allocations.
#[derive(Debug, Clone, Copy)]
struct DebugStats {
    fps: u32,
    /// Frame counter for the current 1-second window.
    frame_count: u32,
    /// When the current 1-second FPS window started.
    window_start: Instant,
    /// Budget snapshot fields (copied out to avoid cloning the String).
    has_budget: bool,
    frame_time_us: f64,
    budget_us: f64,
    pid_output: f64,
    e_value: f64,
    frame_idx: u64,
    decision: ftui::render::budget::BudgetDecision,
    in_warmup: bool,
}

impl Default for DebugStats {
    fn default() -> Self {
        Self {
            fps: 0,
            frame_count: 0,
            window_start: Instant::now(),
            has_budget: false,
            frame_time_us: 0.0,
            budget_us: 0.0,
            pid_output: 0.0,
            e_value: 0.0,
            frame_idx: 0,
            decision: ftui::render::budget::BudgetDecision::Hold,
            in_warmup: false,
        }
    }
}

impl DebugStats {
    /// Advance the FPS counter. Called once per tick from `update()`.
    ///
    /// Budget telemetry is snapshotted once per second (when the FPS
    /// window rolls), not every tick — `budget_snapshot()` clones
    /// through a `RwLock` and we don't want that 60×/sec.
    fn tick(&mut self) {
        let now = Instant::now();
        self.frame_count += 1;

        // Roll the 1-second window and snapshot budget data.
        if now.duration_since(self.window_start) >= Duration::from_secs(1) {
            self.fps = self.frame_count;
            self.frame_count = 0;
            self.window_start = now;

            // One clone per second is fine.
            if let Some(snap) = ftui::runtime::budget_snapshot() {
                self.has_budget = true;
                self.frame_time_us = snap.frame_time_us;
                self.budget_us = snap.budget_us;
                self.pid_output = snap.pid_output;
                self.e_value = snap.e_value;
                self.frame_idx = snap.frame_idx;
                self.decision = snap.decision;
                self.in_warmup = snap.in_warmup;
            }
        }
    }
}

/// Volume adjustment step per key press.
const VOLUME_STEP: u8 = 5;
/// Tick interval for animation and re-render (~60fps).
const TICK_INTERVAL: Duration = Duration::from_millis(16);
/// Delay before auto-search fires after the last keystroke.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(400);
/// Number of items to fetch per library page.
const LIBRARY_PAGE_SIZE: u32 = 50;
/// Number of frequency bands for the spectrum visualizer.
const NUM_SPECTRUM_BANDS: usize = 32;
/// Smoothing factor for spectrum decay (falling toward target).
/// Rising values use instant peak capture (no smoothing) so peaks appear
/// on the same frame the data arrives — only falling values trail off.
const SPECTRUM_DECAY: f64 = 0.12;
/// Per-tick multiplier during quiet moments in active playback.
const SPECTRUM_SILENCE_DECAY: f64 = 0.88;
/// Per-tick multiplier when playback is paused or stopped — slower than
/// the in-music decay so bars fade out gracefully (~1.5 s at 60 fps).
const SPECTRUM_PAUSE_DECAY: f64 = 0.96;
/// Delay before applying spectrum data to compensate for audio backend
/// latency. The spectrum analysis captures samples at write-time, but
/// `PulseAudio` (or ALSA/PipeWire) buffers those same samples for 20-60ms
/// before they reach the speakers. This delay holds spectrum updates so
/// peaks appear when you hear them, not before.
const SPECTRUM_LATENCY_COMPENSATION: Duration = Duration::from_millis(45);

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
    /// Config directory for persisting theme preference. `None` disables persistence.
    config_dir: Option<PathBuf>,
    /// Which built-in theme is active (for cycling and persistence).
    theme_name: theme::ThemeName,
    /// Active color theme.
    theme: theme::Theme,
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
    /// Current library sub-view.
    library_view: LibraryView,
    /// Navigation history for library drill-down.
    library_breadcrumb: Vec<LibraryBreadcrumb>,
    /// Saved tracks from the library.
    library_tracks: Vec<Track>,
    /// Total number of saved tracks (for pagination display).
    library_tracks_total: u32,
    /// Current offset into the saved tracks list.
    library_tracks_offset: u32,
    /// List selection state for library tracks.
    library_tracks_list_state: ListState,
    /// Saved albums from the library.
    library_albums: Vec<Album>,
    /// Total number of saved albums (for pagination display).
    library_albums_total: u32,
    /// Current offset into the saved albums list.
    library_albums_offset: u32,
    /// List selection state for library albums.
    library_albums_list_state: ListState,
    /// Saved playlists from the library.
    library_playlists: Vec<Playlist>,
    /// Total number of saved playlists (for pagination display).
    library_playlists_total: u32,
    /// Current offset into the saved playlists list.
    library_playlists_offset: u32,
    /// List selection state for library playlists.
    library_playlists_list_state: ListState,
    /// Monotonic instant when `playback` was last set by the server.
    /// Used to compute live display progress without mutating stored state.
    state_received_at: Option<Instant>,
    /// Tick counter for animation.
    tick: u64,
    /// Displayed spectrum values (smoothed toward `spectrum_target`).
    spectrum: Vec<f64>,
    /// Target spectrum values from the latest daemon `SpectrumUpdate`.
    /// The tick handler interpolates `spectrum` toward these values
    /// with instant peak capture and decay smoothing.
    spectrum_target: Vec<f64>,
    /// Pending spectrum updates waiting for latency compensation to expire.
    /// Each entry is `(received_at, bands)`. The tick handler drains entries
    /// older than [`SPECTRUM_LATENCY_COMPENSATION`] and applies the latest.
    spectrum_pending: VecDeque<(Instant, Vec<f32>)>,
    /// Pre-computed per-band colors for the spectrum visualizer.
    spectrum_colors: Vec<ftui::PackedRgba>,
    /// Reusable painter for the spectrum canvas, avoids per-frame allocation.
    /// Wrapped in `RefCell` because `view()` takes `&self` but the painter
    /// needs mutable access to clear and redraw.
    spectrum_painter: RefCell<Painter>,
    /// Reusable renderer for album art in the now-playing hero view.
    art_renderer: ArtRenderer,
    /// Monotonic counter incremented each time the search input changes.
    /// A debounced search fires only if its generation still matches.
    search_generation: u64,
    /// The query string that was last actually submitted to the daemon,
    /// so we don't re-search the same text.
    last_searched_query: String,
    /// Whether to show the debug overlay.
    show_debug: bool,
    /// Cached debug stats, updated once per tick (not per frame).
    debug_stats: DebugStats,
    /// Whether the theme picker overlay is visible.
    show_theme_picker: bool,
    /// Currently highlighted index in the theme picker list.
    theme_picker_selected: usize,
    /// Theme that was active before opening the picker (for Esc revert).
    theme_picker_original: theme::ThemeName,
}

impl TuiApp {
    /// Create a new TUI app connected to the daemon at `socket_path`.
    ///
    /// `initial_theme` sets the starting theme (loaded from config by the
    /// caller). `config_dir` is the directory where theme preference is
    /// persisted (e.g. `~/.config/sp/`). If `None`, theme changes are
    /// not persisted across sessions.
    #[must_use]
    pub fn new(
        socket_path: PathBuf,
        handle: Handle,
        initial_theme: theme::ThemeName,
        config_dir: Option<PathBuf>,
    ) -> Self {
        let theme_name = initial_theme;
        let theme = theme::Theme::from_name(theme_name);
        Self {
            playback: None,
            view: ActiveView::NowPlaying,
            error: None,
            bridge: DaemonBridge::new(socket_path, handle),
            config_dir,
            theme_name,
            theme,
            search_input: TextInput::new(),
            search_focused: false,
            search_results: SearchResults::default(),
            search_entries: Vec::new(),
            search_list_state: ListState::default(),
            devices: Vec::new(),
            device_list_state: ListState::default(),
            queue_tracks: Vec::new(),
            queue_list_state: ListState::default(),
            library_view: LibraryView::SavedTracks,
            library_breadcrumb: Vec::new(),
            library_tracks: Vec::new(),
            library_tracks_total: 0,
            library_tracks_offset: 0,
            library_tracks_list_state: ListState::default(),
            library_albums: Vec::new(),
            library_albums_total: 0,
            library_albums_offset: 0,
            library_albums_list_state: ListState::default(),
            library_playlists: Vec::new(),
            library_playlists_total: 0,
            library_playlists_offset: 0,
            library_playlists_list_state: ListState::default(),
            state_received_at: None,
            tick: 0,
            spectrum: vec![0.0; NUM_SPECTRUM_BANDS],
            spectrum_target: vec![0.0; NUM_SPECTRUM_BANDS],
            spectrum_pending: VecDeque::new(),
            #[allow(clippy::cast_precision_loss)] // 32 bands always fits in f64
            spectrum_colors: (0..NUM_SPECTRUM_BANDS)
                .map(|i| theme.spectrum_color(i as f64 / NUM_SPECTRUM_BANDS as f64))
                .collect(),
            spectrum_painter: RefCell::new(Painter::new(0, 0, Mode::Braille)),
            art_renderer: ArtRenderer::new(),
            search_generation: 0,
            last_searched_query: String::new(),
            show_debug: false,
            debug_stats: DebugStats::default(),
            show_theme_picker: false,
            theme_picker_selected: 0,
            theme_picker_original: theme_name,
        }
    }

    fn apply_state(&mut self, state: PlayState) {
        self.playback = Some(state);
        self.state_received_at = Some(Instant::now());
        self.error = None;
    }

    /// Compute display progress from the server's last-known state
    /// and the elapsed wall-clock time since it was received.
    ///
    /// This is the TUI's local clock — synchronized to the server
    /// (the timing authority) on every [`Event::StateChanged`]
    /// broadcast, and advancing at real-time rate between updates.
    fn display_progress(&self) -> Duration {
        let Some(ref state) = self.playback else {
            return Duration::ZERO;
        };
        if state.status.is_playing()
            && let Some(received_at) = self.state_received_at
        {
            return state.progress + received_at.elapsed();
        }
        state.progress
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
        Cmd::Batch(vec![self.bridge.cmd_get_state(), Cmd::Tick(TICK_INTERVAL)])
    }

    fn update(&mut self, msg: Msg) -> Cmd<Msg> {
        match msg {
            Msg::RawEvent(ref event) => self.dispatch_event(event),
            msg => self.update_action(msg),
        }
    }

    fn view(&self, frame: &mut Frame) {
        let area = Rect::new(0, 0, frame.width(), frame.height());

        // Graceful degradation for tiny terminals.
        if layout::is_too_small(area.width, area.height) {
            self.render_too_small(area, frame);
            frame.set_cursor_visible(false);
            return;
        }

        let mode = LayoutMode::from_width(area.width);
        let (content_area, bar_area) = layout::split_shell(area, mode);

        // Render the active content view (borderless).
        match self.view {
            ActiveView::NowPlaying => self.view_now_playing(content_area, frame),
            ActiveView::Search => self.view_search(content_area, frame),
            ActiveView::Devices => self.view_devices(content_area, frame),
            ActiveView::Queue => self.view_queue(content_area, frame),
            ActiveView::Library => self.view_library(content_area, frame),
        }

        // Persistent now-playing bar at the bottom of every view.
        now_playing_bar::render(
            self.playback.as_ref(),
            self.display_progress(),
            &self.theme,
            mode,
            bar_area,
            frame,
        );

        // Overlays render on top of everything (full area).
        if self.show_debug {
            self.render_debug_overlay(area, frame);
        }

        if self.show_theme_picker {
            self.render_theme_picker_overlay(area, frame);
        }

        // Keep the terminal cursor hidden. The TextInput widget renders its
        // own visual cursor via cell styling (reverse video / cursor color),
        // so the terminal's blinking cursor is unnecessary. Requesting it
        // causes artifacts: the runtime's altscreen presenter doesn't hide
        // the cursor before emitting diff runs, so the visible cursor jumps
        // across the screen as each run is written.
        frame.set_cursor_visible(false);
    }

    fn subscriptions(&self) -> Vec<Box<dyn Subscription<Msg>>> {
        vec![Box::new(DaemonEventSub::new(self.bridge.clone()))]
    }
}

impl TuiApp {
    /// Interpret a raw terminal event based on current view and focus state.
    fn dispatch_event(&mut self, event: &Event) -> Cmd<Msg> {
        // F1 toggles debug overlay regardless of focus state.
        if let Event::Key(k) = event
            && k.code == KeyCode::F(1)
        {
            return self.update_action(Msg::ToggleDebug);
        }

        if self.show_theme_picker {
            return self.dispatch_theme_picker(event);
        }

        if self.search_focused {
            return self.dispatch_search_focused(event);
        }

        match event {
            Event::Key(k) if k.is_char('c') && k.modifiers.contains(Modifiers::CTRL) => Cmd::quit(),
            Event::Key(k) if k.code == KeyCode::Escape => self.update_action(Msg::GoNowPlaying),
            Event::Key(k) if k.is_char('/') => self.update_action(Msg::OpenSearch),
            Event::Key(k) if k.is_char('d') => self.update_action(Msg::OpenDevices),
            Event::Key(k) if k.is_char('u') => self.update_action(Msg::OpenQueue),
            Event::Key(k) if k.is_char('l') => self.update_action(Msg::OpenLibrary),
            Event::Key(k) if k.is_char('q') => self.update_action(Msg::Quit),
            Event::Key(k)
                if k.is_char(' ')
                    && matches!(
                        self.view,
                        ActiveView::Search
                            | ActiveView::Devices
                            | ActiveView::Queue
                            | ActiveView::Library
                    ) =>
            {
                self.update_action(Msg::Select)
            }
            Event::Key(k) if k.code == KeyCode::Backspace && self.view == ActiveView::Library => {
                self.update_action(Msg::LibraryBack)
            }
            Event::Key(k) if k.is_char('h') && self.view == ActiveView::Library => {
                self.update_action(Msg::LibraryBack)
            }
            Event::Key(k) if k.is_char('1') && self.view == ActiveView::Library => {
                self.update_action(Msg::LibrarySavedTracks)
            }
            Event::Key(k) if k.is_char('2') && self.view == ActiveView::Library => {
                self.update_action(Msg::LibrarySavedAlbums)
            }
            Event::Key(k) if k.is_char('3') && self.view == ActiveView::Library => {
                self.update_action(Msg::LibrarySavedPlaylists)
            }
            Event::Key(k) if k.is_char(' ') => self.update_action(Msg::TogglePlayPause),
            Event::Key(k) if k.is_char('n') => self.update_action(Msg::NextTrack),
            Event::Key(k) if k.is_char('p') => self.update_action(Msg::PrevTrack),
            Event::Key(k) if k.is_char('+') || k.is_char('=') => self.update_action(Msg::VolumeUp),
            Event::Key(k) if k.is_char('-') => self.update_action(Msg::VolumeDown),
            Event::Key(k) if k.is_char('s') => self.update_action(Msg::ToggleShuffle),
            Event::Key(k) if k.is_char('r') => self.update_action(Msg::CycleRepeat),
            Event::Key(k) if k.is_char('t') => self.update_action(Msg::CycleTheme),
            Event::Key(k) if k.is_char('T') => self.update_action(Msg::OpenThemePicker),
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

    /// When search input is focused, Esc/Enter/Tab/arrows have special
    /// meaning; all other keys go to the `TextInput` widget.
    fn dispatch_search_focused(&mut self, event: &Event) -> Cmd<Msg> {
        match event {
            Event::Key(k) if k.is_char('c') && k.modifiers.contains(Modifiers::CTRL) => Cmd::quit(),
            Event::Key(k) if k.code == KeyCode::Escape => {
                self.search_focused = false;
                self.search_input.set_focused(false);
                Cmd::none()
            }
            Event::Key(k) if k.code == KeyCode::Enter => self.submit_search(),
            // Tab or arrow keys move focus from the input to the results list.
            Event::Key(k)
                if matches!(k.code, KeyCode::Tab | KeyCode::Down)
                    && !self.search_entries.is_empty() =>
            {
                self.search_focused = false;
                self.search_input.set_focused(false);
                Cmd::none()
            }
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

    /// Handle key events when the theme picker overlay is open.
    ///
    /// j/k navigate the list (with live preview), Enter confirms,
    /// Esc reverts to the theme that was active before opening.
    fn dispatch_theme_picker(&mut self, event: &Event) -> Cmd<Msg> {
        match event {
            Event::Key(k) if k.is_char('c') && k.modifiers.contains(Modifiers::CTRL) => Cmd::quit(),
            Event::Key(k) if k.code == KeyCode::Escape => {
                self.update_action(Msg::CloseThemePicker { confirm: false })
            }
            Event::Key(k) if k.code == KeyCode::Enter => {
                self.update_action(Msg::CloseThemePicker { confirm: true })
            }
            Event::Key(k) if k.is_char('j') || k.code == KeyCode::Down => {
                let len = theme::ThemeName::ALL.len();
                self.theme_picker_selected = (self.theme_picker_selected + 1) % len;
                self.apply_theme(theme::ThemeName::ALL[self.theme_picker_selected])
            }
            Event::Key(k) if k.is_char('k') || k.code == KeyCode::Up => {
                let len = theme::ThemeName::ALL.len();
                self.theme_picker_selected = (self.theme_picker_selected + len - 1) % len;
                self.apply_theme(theme::ThemeName::ALL[self.theme_picker_selected])
            }
            _ => Cmd::none(),
        }
    }

    /// Handle an already-interpreted action message.
    #[allow(clippy::too_many_lines)]
    fn update_action(&mut self, msg: Msg) -> Cmd<Msg> {
        match msg {
            Msg::Quit
                if matches!(
                    self.view,
                    ActiveView::Search
                        | ActiveView::Devices
                        | ActiveView::Queue
                        | ActiveView::Library
                ) =>
            {
                self.view = ActiveView::NowPlaying;
                Cmd::none()
            }
            Msg::Quit => Cmd::quit(),

            Msg::ToggleDebug => {
                self.show_debug = !self.show_debug;
                if self.show_debug {
                    self.debug_stats = DebugStats::default();
                }
                Cmd::none()
            }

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
            Msg::OpenLibrary
            | Msg::LibrarySavedTracks
            | Msg::LibrarySavedAlbums
            | Msg::LibrarySavedPlaylists
            | Msg::LibraryOpenAlbum { .. }
            | Msg::LibraryOpenArtist { .. }
            | Msg::LibraryOpenPlaylist { .. }
            | Msg::LibraryBack => self.update_library(msg),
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

            Msg::SelectNext if self.view == ActiveView::Library => {
                self.move_library_selection(1);
                self.maybe_load_more_library()
            }
            Msg::SelectPrev if self.view == ActiveView::Library => {
                self.move_library_selection(-1);
                Cmd::none()
            }
            Msg::Select if self.view == ActiveView::Library => self.activate_library_selection(),

            Msg::TogglePlayPause => self.update_playback_toggle(),
            Msg::NextTrack => self.bridge.cmd_fire_and_forget(Request::Next),
            Msg::PrevTrack => self.bridge.cmd_fire_and_forget(Request::Previous),
            Msg::VolumeUp => self.update_volume(true),
            Msg::VolumeDown => self.update_volume(false),
            Msg::ToggleShuffle => self.update_shuffle(),
            Msg::CycleRepeat => self.update_repeat(),
            Msg::CycleTheme => self.apply_and_persist_theme(self.theme_name.next()),
            Msg::OpenThemePicker => {
                self.theme_picker_original = self.theme_name;
                self.theme_picker_selected = theme::ThemeName::ALL
                    .iter()
                    .position(|&n| n == self.theme_name)
                    .unwrap_or(0);
                self.show_theme_picker = true;
                Cmd::none()
            }
            Msg::CloseThemePicker { confirm } => {
                self.show_theme_picker = false;
                if confirm {
                    // Keep the previewed theme and persist it.
                    self.persist_theme()
                } else {
                    // Revert to the original theme (no persist).
                    self.apply_theme(self.theme_picker_original)
                }
            }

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
                self.state_received_at = None;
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
            Msg::GotSavedTracks { .. }
            | Msg::GotSavedAlbums { .. }
            | Msg::GotAlbumTracks(_)
            | Msg::GotArtistAlbums(_)
            | Msg::GotSavedPlaylists { .. }
            | Msg::GotPlaylistTracks(_) => self.update_library_data(msg),
            Msg::SpectrumUpdate(data) => {
                if data.bands.is_empty() {
                    // Empty bands = silence / no audio. Apply immediately
                    // (nothing to synchronize with) and flush the queue.
                    self.spectrum_pending.clear();
                    self.apply_spectrum_update(&data.bands);
                } else {
                    self.spectrum_pending
                        .push_back((Instant::now(), data.bands));
                }
                Cmd::none()
            }
            Msg::Tick => {
                self.tick += 1;

                if self.show_debug {
                    self.debug_stats.tick();
                }

                self.drain_spectrum_pending();
                self.smooth_spectrum();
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

    fn update_library(&mut self, msg: Msg) -> Cmd<Msg> {
        match msg {
            Msg::OpenLibrary => {
                self.view = ActiveView::Library;
                self.library_breadcrumb.clear();
                self.library_view = LibraryView::SavedTracks;
                self.library_tracks_offset = 0;
                self.bridge.cmd_get_saved_tracks(0, LIBRARY_PAGE_SIZE)
            }
            Msg::LibrarySavedTracks => {
                self.library_breadcrumb.clear();
                self.library_view = LibraryView::SavedTracks;
                self.library_tracks_offset = 0;
                self.bridge.cmd_get_saved_tracks(0, LIBRARY_PAGE_SIZE)
            }
            Msg::LibrarySavedAlbums => {
                self.library_breadcrumb.clear();
                self.library_view = LibraryView::SavedAlbums;
                self.library_albums_offset = 0;
                self.bridge.cmd_get_saved_albums(0, LIBRARY_PAGE_SIZE)
            }
            Msg::LibrarySavedPlaylists => {
                self.library_breadcrumb.clear();
                self.library_view = LibraryView::SavedPlaylists;
                self.library_playlists_offset = 0;
                self.bridge.cmd_get_saved_playlists(0, LIBRARY_PAGE_SIZE)
            }
            Msg::LibraryOpenAlbum {
                album_id,
                album_name,
            } => {
                self.push_library_breadcrumb();
                self.library_view = LibraryView::AlbumTracks {
                    album_id: album_id.clone(),
                    album_name,
                };
                self.bridge.cmd_get_album_tracks(album_id)
            }
            Msg::LibraryOpenArtist {
                artist_id,
                artist_name,
            } => {
                self.push_library_breadcrumb();
                self.library_view = LibraryView::ArtistAlbums {
                    artist_id: artist_id.clone(),
                    artist_name,
                };
                self.bridge.cmd_get_artist_albums(artist_id)
            }
            Msg::LibraryOpenPlaylist {
                playlist_id,
                playlist_name,
            } => {
                self.push_library_breadcrumb();
                self.library_view = LibraryView::PlaylistTracks {
                    playlist_id: playlist_id.clone(),
                    playlist_name,
                };
                self.bridge.cmd_get_playlist_tracks(playlist_id)
            }
            Msg::LibraryBack => self.pop_library_breadcrumb(),
            _ => Cmd::none(),
        }
    }

    fn update_library_data(&mut self, msg: Msg) -> Cmd<Msg> {
        match msg {
            Msg::GotSavedTracks { tracks, total } => {
                if self.library_tracks_offset == 0 {
                    self.library_tracks = tracks;
                } else {
                    self.library_tracks.extend(tracks);
                }
                self.library_tracks_total = total;
                if self.library_tracks.is_empty() {
                    self.library_tracks_list_state.select(None);
                } else if self.library_tracks_list_state.selected().is_none() {
                    self.library_tracks_list_state.select(Some(0));
                }
            }
            Msg::GotSavedAlbums { albums, total } => {
                if self.library_albums_offset == 0 {
                    self.library_albums = albums;
                } else {
                    self.library_albums.extend(albums);
                }
                self.library_albums_total = total;
                if self.library_albums.is_empty() {
                    self.library_albums_list_state.select(None);
                } else if self.library_albums_list_state.selected().is_none() {
                    self.library_albums_list_state.select(Some(0));
                }
            }
            Msg::GotAlbumTracks(tracks) | Msg::GotPlaylistTracks(tracks) => {
                self.library_tracks = tracks;
                self.library_tracks_total = usize_to_u32(self.library_tracks.len());
                self.library_tracks_offset = 0;
                if self.library_tracks.is_empty() {
                    self.library_tracks_list_state.select(None);
                } else {
                    self.library_tracks_list_state.select(Some(0));
                }
            }
            Msg::GotArtistAlbums(albums) => {
                self.library_albums = albums;
                self.library_albums_total = usize_to_u32(self.library_albums.len());
                self.library_albums_offset = 0;
                if self.library_albums.is_empty() {
                    self.library_albums_list_state.select(None);
                } else {
                    self.library_albums_list_state.select(Some(0));
                }
            }
            Msg::GotSavedPlaylists { playlists, total } => {
                if self.library_playlists_offset == 0 {
                    self.library_playlists = playlists;
                } else {
                    self.library_playlists.extend(playlists);
                }
                self.library_playlists_total = total;
                if self.library_playlists.is_empty() {
                    self.library_playlists_list_state.select(None);
                } else if self.library_playlists_list_state.selected().is_none() {
                    self.library_playlists_list_state.select(Some(0));
                }
            }
            _ => {}
        }
        Cmd::none()
    }

    fn push_library_breadcrumb(&mut self) {
        let selected = match self.library_view {
            LibraryView::SavedTracks
            | LibraryView::AlbumTracks { .. }
            | LibraryView::PlaylistTracks { .. } => self.library_tracks_list_state.selected(),
            LibraryView::SavedAlbums | LibraryView::ArtistAlbums { .. } => {
                self.library_albums_list_state.selected()
            }
            LibraryView::SavedPlaylists => self.library_playlists_list_state.selected(),
        };
        self.library_breadcrumb.push(LibraryBreadcrumb {
            view: self.library_view.clone(),
            selected,
        });
    }

    fn pop_library_breadcrumb(&mut self) -> Cmd<Msg> {
        if let Some(crumb) = self.library_breadcrumb.pop() {
            match &crumb.view {
                LibraryView::SavedTracks => {
                    self.library_view = crumb.view;
                    self.library_tracks_list_state
                        .select(crumb.selected.or(Some(0)));
                    // Data is still loaded from the previous fetch.
                    Cmd::none()
                }
                LibraryView::SavedAlbums => {
                    self.library_view = crumb.view;
                    self.library_albums_list_state
                        .select(crumb.selected.or(Some(0)));
                    Cmd::none()
                }
                LibraryView::SavedPlaylists => {
                    self.library_view = crumb.view;
                    self.library_playlists_list_state
                        .select(crumb.selected.or(Some(0)));
                    Cmd::none()
                }
                LibraryView::AlbumTracks { album_id, .. } => {
                    let id = album_id.clone();
                    self.library_view = crumb.view;
                    self.bridge.cmd_get_album_tracks(id)
                }
                LibraryView::ArtistAlbums { artist_id, .. } => {
                    let id = artist_id.clone();
                    self.library_view = crumb.view;
                    self.bridge.cmd_get_artist_albums(id)
                }
                LibraryView::PlaylistTracks { playlist_id, .. } => {
                    let id = playlist_id.clone();
                    self.library_view = crumb.view;
                    self.bridge.cmd_get_playlist_tracks(id)
                }
            }
        } else {
            // At the top level — go back to now playing.
            self.view = ActiveView::NowPlaying;
            Cmd::none()
        }
    }

    fn move_library_selection(&mut self, direction: i32) {
        match self.library_view {
            LibraryView::SavedTracks
            | LibraryView::AlbumTracks { .. }
            | LibraryView::PlaylistTracks { .. } => {
                let len = self.library_tracks.len();
                move_list_selection(&mut self.library_tracks_list_state, len, direction);
            }
            LibraryView::SavedAlbums | LibraryView::ArtistAlbums { .. } => {
                let len = self.library_albums.len();
                move_list_selection(&mut self.library_albums_list_state, len, direction);
            }
            LibraryView::SavedPlaylists => {
                let len = self.library_playlists.len();
                move_list_selection(&mut self.library_playlists_list_state, len, direction);
            }
        }
    }

    fn maybe_load_more_library(&mut self) -> Cmd<Msg> {
        match self.library_view {
            LibraryView::SavedTracks => {
                let loaded = usize_to_u32(self.library_tracks.len());
                let selected = usize_to_u32(self.library_tracks_list_state.selected().unwrap_or(0));
                if loaded < self.library_tracks_total
                    && selected + 10 >= loaded
                    && self.library_tracks_offset < loaded
                {
                    self.library_tracks_offset = loaded;
                    return self.bridge.cmd_get_saved_tracks(loaded, LIBRARY_PAGE_SIZE);
                }
            }
            LibraryView::SavedAlbums => {
                let loaded = usize_to_u32(self.library_albums.len());
                let selected = usize_to_u32(self.library_albums_list_state.selected().unwrap_or(0));
                if loaded < self.library_albums_total
                    && selected + 10 >= loaded
                    && self.library_albums_offset < loaded
                {
                    self.library_albums_offset = loaded;
                    return self.bridge.cmd_get_saved_albums(loaded, LIBRARY_PAGE_SIZE);
                }
            }
            LibraryView::SavedPlaylists => {
                let loaded = usize_to_u32(self.library_playlists.len());
                let selected =
                    usize_to_u32(self.library_playlists_list_state.selected().unwrap_or(0));
                if loaded < self.library_playlists_total
                    && selected + 10 >= loaded
                    && self.library_playlists_offset < loaded
                {
                    self.library_playlists_offset = loaded;
                    return self
                        .bridge
                        .cmd_get_saved_playlists(loaded, LIBRARY_PAGE_SIZE);
                }
            }
            // Album tracks, artist albums, and playlist tracks are fully loaded in one request.
            LibraryView::AlbumTracks { .. }
            | LibraryView::ArtistAlbums { .. }
            | LibraryView::PlaylistTracks { .. } => {}
        }
        Cmd::none()
    }

    fn activate_library_selection(&mut self) -> Cmd<Msg> {
        match self.library_view {
            LibraryView::SavedTracks
            | LibraryView::AlbumTracks { .. }
            | LibraryView::PlaylistTracks { .. } => {
                // Play the selected track.
                if let Some(idx) = self.library_tracks_list_state.selected()
                    && let Some(track) = self.library_tracks.get(idx)
                {
                    return self.bridge.cmd_play_track(track.id.clone());
                }
            }
            LibraryView::SavedAlbums | LibraryView::ArtistAlbums { .. } => {
                // Drill into the selected album.
                if let Some(idx) = self.library_albums_list_state.selected()
                    && let Some(album) = self.library_albums.get(idx)
                {
                    return self.update_action(Msg::LibraryOpenAlbum {
                        album_id: album.id.clone(),
                        album_name: album.name.clone(),
                    });
                }
            }
            LibraryView::SavedPlaylists => {
                // Drill into the selected playlist.
                if let Some(idx) = self.library_playlists_list_state.selected()
                    && let Some(playlist) = self.library_playlists.get(idx)
                {
                    return self.update_action(Msg::LibraryOpenPlaylist {
                        playlist_id: playlist.id.clone(),
                        playlist_name: playlist.name.clone(),
                    });
                }
            }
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
        self.bridge.cmd_fire_and_forget(Request::PlayPause)
    }

    fn update_volume(&mut self, up: bool) -> Cmd<Msg> {
        let current = self.playback.as_ref().map_or(Volume::new(50), |s| s.volume);
        let volume = if up {
            Self::volume_up(current)
        } else {
            Self::volume_down(current)
        };
        // Optimistic update — show the new volume immediately without
        // waiting for the daemon round trip. The next StateChanged event
        // from the server will correct any mismatch.
        if let Some(ref mut state) = self.playback {
            state.volume = volume;
        }
        self.bridge.cmd_set_volume(volume)
    }

    fn update_shuffle(&mut self) -> Cmd<Msg> {
        let shuffle = self
            .playback
            .as_ref()
            .map_or(ShuffleState::Off, |s| match s.shuffle {
                ShuffleState::Off => ShuffleState::On,
                ShuffleState::On => ShuffleState::Off,
            });
        self.bridge
            .cmd_fire_and_forget(Request::SetShuffle { shuffle })
    }

    fn update_repeat(&mut self) -> Cmd<Msg> {
        let mode = self
            .playback
            .as_ref()
            .map_or(RepeatMode::Off, |s| Self::next_repeat(s.repeat));
        self.bridge.cmd_fire_and_forget(Request::SetRepeat { mode })
    }

    /// Switch to a new theme by name. Updates the palette, recomputes
    /// derived state (spectrum gradient), and takes effect immediately
    /// on the next frame — no restart required.
    ///
    /// Does **not** persist to disk — call [`persist_theme`](Self::persist_theme)
    /// separately when the user has committed to a choice.
    #[allow(clippy::cast_precision_loss)] // band count always fits in f64
    fn apply_theme(&mut self, name: theme::ThemeName) -> Cmd<Msg> {
        self.theme_name = name;
        self.theme = theme::Theme::from_name(name);
        // Recompute the spectrum gradient from the new palette.
        for (i, color) in self.spectrum_colors.iter_mut().enumerate() {
            *color = self
                .theme
                .spectrum_color(i as f64 / NUM_SPECTRUM_BANDS as f64);
        }
        Cmd::none()
    }

    /// Apply a theme and persist the choice to disk.
    fn apply_and_persist_theme(&mut self, name: theme::ThemeName) -> Cmd<Msg> {
        self.apply_theme(name);
        self.persist_theme()
    }

    /// Write the current theme name to the config directory (non-blocking).
    ///
    /// Writes `~/.config/sp/theme` containing the config-str representation.
    /// File I/O runs on a background thread via `Cmd::task`.
    fn persist_theme(&self) -> Cmd<Msg> {
        let Some(ref dir) = self.config_dir else {
            return Cmd::none();
        };
        let path = dir.join("theme");
        let value = self.theme_name.as_config_str().to_string();
        Cmd::task(move || {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&path, value);
            Msg::CommandOk
        })
    }

    /// Drain pending spectrum updates whose latency compensation has expired.
    ///
    /// Spectrum data arrives before the corresponding audio reaches the
    /// speakers (the analysis pipeline is faster than the audio backend's
    /// internal buffer). This method holds updates in a queue and only
    /// applies them after [`SPECTRUM_LATENCY_COMPENSATION`] has elapsed,
    /// so the visualizer peaks land when the sound is heard.
    fn drain_spectrum_pending(&mut self) {
        let now = Instant::now();
        let mut latest: Option<Vec<f32>> = None;

        // Drain all entries that have waited long enough.
        while self
            .spectrum_pending
            .front()
            .is_some_and(|(ts, _)| now.duration_since(*ts) >= SPECTRUM_LATENCY_COMPENSATION)
        {
            let (_, bands) = self.spectrum_pending.pop_front().expect("just checked");
            latest = Some(bands);
        }

        // Apply only the most recent expired entry (skip intermediate frames).
        if let Some(bands) = latest {
            self.apply_spectrum_update(&bands);
        }
    }

    /// Store new spectrum target values from a daemon `SpectrumUpdate`.
    ///
    /// Handles band count mismatches: if the daemon sends fewer bands than
    /// we display, the remaining targets are zeroed; if it sends more, the
    /// extras are ignored.
    fn apply_spectrum_update(&mut self, bands: &[f32]) {
        for (target, &val) in self.spectrum_target.iter_mut().zip(bands.iter()) {
            *target = f64::from(val).clamp(0.0, 1.0);
        }
        // Zero any trailing bands the daemon didn't provide.
        if bands.len() < self.spectrum_target.len() {
            for target in &mut self.spectrum_target[bands.len()..] {
                *target = 0.0;
            }
        }
    }

    /// Interpolate displayed spectrum toward the target values.
    ///
    /// Called every tick (~60fps). Uses **instant peak capture** for rising
    /// values (bars snap to target on the same frame) and slow exponential
    /// decay for falling values (bars trail off smoothly). This matches
    /// how hardware spectrum analyzers work and eliminates perceived lag
    /// between audio and visualization.
    ///
    /// When all targets are zero, applies multiplicative decay so bars
    /// fade to silence. The rate depends on context: fast during active
    /// playback (quiet passages track the audio), slow on pause/stop
    /// (bars settle gracefully).
    fn smooth_spectrum(&mut self) {
        // When playback isn't active (paused, stopped, song ended), zero
        // the targets so the displayed bars decay to silence instead of
        // freezing at the last frame.
        let playing = self
            .playback
            .as_ref()
            .is_some_and(|s| s.status.is_playing());
        if !playing {
            for t in &mut self.spectrum_target {
                *t = 0.0;
            }
        }

        let all_silent = self.spectrum_target.iter().all(|&v| v == 0.0);
        let decay_rate = if playing {
            SPECTRUM_SILENCE_DECAY
        } else {
            SPECTRUM_PAUSE_DECAY
        };

        for (current, &target) in self.spectrum.iter_mut().zip(self.spectrum_target.iter()) {
            if all_silent {
                // Exponential decay toward silence.
                *current *= decay_rate;
                // Snap to zero below perceptual threshold to avoid
                // floating-point dust keeping the visualizer "alive."
                if *current < 0.001 {
                    *current = 0.0;
                }
            } else if target > *current {
                // Instant peak capture — no smoothing on the way up.
                *current = target;
            } else {
                *current += (target - *current) * SPECTRUM_DECAY;
            }
        }
    }

    fn view_now_playing(&self, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        match self.playback {
            None => {
                self.view_now_playing_empty(area, frame);
            }
            Some(ref state) => {
                let mode = LayoutMode::from_width(area.width);
                match mode {
                    LayoutMode::Wide | LayoutMode::Medium => {
                        self.view_now_playing_side_by_side(state, area, frame);
                    }
                    LayoutMode::Narrow => {
                        self.view_now_playing_stacked(state, area, frame);
                    }
                }
                self.render_error(area, frame);
            }
        }
    }

    /// Now-playing view when there's no playback state.
    fn view_now_playing_empty(&self, area: Rect, frame: &mut Frame) {
        if let Some(ref err) = self.error {
            Paragraph::new(format!("⚠ {err}"))
                .style(self.theme.error())
                .render(area, frame);
        } else {
            Paragraph::new("Connecting…")
                .style(self.theme.muted())
                .render(area, frame);
        }
    }

    /// Side-by-side hero layout: album art left (40%), metadata right (60%).
    ///
    /// Used for medium and wide terminals (≥80 cols).
    fn view_now_playing_side_by_side(&self, state: &PlayState, area: Rect, frame: &mut Frame) {
        // Split into art (40%) and metadata (60%) columns.
        let cols = Flex::horizontal()
            .constraints([Constraint::Percentage(40.0), Constraint::Percentage(60.0)])
            .split(area);

        // Left: album art with cover scaling.
        let hue = state
            .track
            .as_ref()
            .map_or(0.5, |t| album_art::hue_from_str(t.album.id.as_str()));
        self.art_renderer.render_cover(cols[0], hue, frame);

        // Right: metadata + progress + spectrum.
        // Pad the metadata area for breathing room.
        let meta_area = inset(cols[1], 2, 1, 1, 2);
        self.render_hero_metadata(state, meta_area, frame);
    }

    /// Stacked hero layout: art above, metadata below, centered.
    ///
    /// Used for narrow terminals (<80 cols) or very short terminals.
    fn view_now_playing_stacked(&self, state: &PlayState, area: Rect, frame: &mut Frame) {
        if area.height < 16 {
            // Art + spacer + inset consumes ≥9 rows, leaving too few for
            // metadata (title, artist, album, progress, badges, help).
            // Below 16 rows, skip the art and give metadata all the space.
            let meta_area = inset(area, 1, 1, 1, 1);
            self.render_hero_metadata(state, meta_area, frame);
            return;
        }

        // Give art roughly 40% of vertical space (maintain squarish proportions).
        let art_height = (area.height * 2 / 5).clamp(6, 20);

        let rows = Flex::vertical()
            .constraints([
                Constraint::Fixed(art_height), // art
                Constraint::Fixed(1),          // spacer
                Constraint::Min(8),            // metadata
            ])
            .split(area);

        // Center the art — make it squarish: cell_width ≈ cell_height * 2
        // (HalfBlock has 2:1 pixel ratio).
        let art_cell_w = (art_height * 2).min(area.width);
        let art_x = area.x + (area.width.saturating_sub(art_cell_w)) / 2;
        let art_area = Rect::new(art_x, rows[0].y, art_cell_w, art_height);

        let hue = state
            .track
            .as_ref()
            .map_or(0.5, |t| album_art::hue_from_str(t.album.id.as_str()));
        self.art_renderer.render_cover(art_area, hue, frame);

        let meta_area = inset(rows[2], 1, 1, 1, 1);
        self.render_hero_metadata(state, meta_area, frame);
    }

    /// Render the metadata section of the hero now-playing view.
    ///
    /// Contains: big title, artist, album, spacer, progress bar, status
    /// badges, spacer, spectrum, help line.
    fn render_hero_metadata(&self, state: &PlayState, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        let has_visible_spectrum = self.spectrum.iter().any(|&v| v > 0.001);
        let has_spectrum = has_visible_spectrum && area.height > 14;

        // Determine if we have room for big text (need at least 3 rows + enough width).
        let use_big_text = area.width >= 40 && area.height >= 16;
        let title_height = if use_big_text {
            big_text::BIG_TEXT_HEIGHT
        } else {
            1
        };

        let constraints: Vec<Constraint> = if has_spectrum {
            vec![
                Constraint::Fixed(title_height), // track title
                Constraint::Fixed(1),            // artist
                Constraint::Fixed(1),            // album
                Constraint::Fixed(2),            // spacer
                Constraint::Fixed(1),            // progress bar
                Constraint::Fixed(1),            // status badges
                Constraint::Fixed(1),            // spacer
                Constraint::Min(3),              // spectrum
                Constraint::Fixed(1),            // help
            ]
        } else {
            vec![
                Constraint::Fixed(title_height), // track title
                Constraint::Fixed(1),            // artist
                Constraint::Fixed(1),            // album
                Constraint::Fixed(2),            // spacer
                Constraint::Fixed(1),            // progress bar
                Constraint::Fixed(1),            // status badges
                Constraint::Min(0),              // spacer (absorbs remaining)
                Constraint::Fixed(0),            // no spectrum
                Constraint::Fixed(1),            // help
            ]
        };

        let chunks = Flex::vertical().constraints(constraints).split(area);

        // Track title — big block text or bold text.
        match state.track {
            Some(ref track) => {
                if use_big_text {
                    big_text::render_truncated(
                        &track.name,
                        chunks[0].x,
                        chunks[0].y,
                        chunks[0].width,
                        self.theme.fg_primary,
                        self.theme.bg_base,
                        frame,
                    );
                } else {
                    Paragraph::new(Line::from(Span::styled(
                        &track.name,
                        self.theme.track_name(),
                    )))
                    .render(chunks[0], frame);
                }

                // Artist — accent color.
                let artists = format_artists(&track.artists);
                Paragraph::new(Line::from(Span::styled(&artists, self.theme.artist())))
                    .render(chunks[1], frame);

                // Album — dim, italic.
                Paragraph::new(Line::from(Span::styled(
                    &track.album.name,
                    self.theme.album_hero(),
                )))
                .render(chunks[2], frame);
            }
            None => {
                Paragraph::new(Line::from(Span::styled("No track", self.theme.muted())))
                    .render(chunks[0], frame);
            }
        }

        // Hero progress bar.
        self.render_hero_progress(state, chunks[4], frame);

        // Status badges — subtle indicators.
        render_status_badges(state, &self.theme, chunks[5], frame);

        // Spectrum fills remaining space.
        if has_spectrum && chunks[7].height >= 2 {
            self.render_spectrum(chunks[7], frame);
        }

        render_help_line(
            "/ search  l library  u queue  d devices  ␣ play/pause  n/p skip  +/- vol  t theme  q quit",
            &self.theme,
            chunks[8],
            frame,
        );
    }

    /// Render the hero progress bar: `elapsed ━━━━━━━━━━━━━━━░░░░░ total`.
    ///
    /// Thick, colored, first-class element — not a thin afterthought.
    fn render_hero_progress(&self, state: &PlayState, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        let total = state.track.as_ref().map_or(Duration::ZERO, |t| t.duration);
        let progress = self.display_progress();
        let ratio = if total.is_zero() {
            0.0
        } else {
            (progress.as_secs_f64() / total.as_secs_f64()).clamp(0.0, 1.0)
        };

        let elapsed_str = format_duration(progress);
        let total_str = format_duration(total);

        #[allow(clippy::cast_possible_truncation)]
        let elapsed_w = (elapsed_str.len() + 1) as u16; // + space
        #[allow(clippy::cast_possible_truncation)]
        let total_w = (total_str.len() + 1) as u16; // + space

        if area.width < elapsed_w + total_w + 8 {
            // Too narrow — just show time text.
            let label = format!("{elapsed_str} / {total_str}");
            Paragraph::new(label)
                .style(self.theme.progress_time())
                .render(area, frame);
            return;
        }

        let cols = Flex::horizontal()
            .constraints([
                Constraint::Fixed(elapsed_w),
                Constraint::Min(1),
                Constraint::Fixed(total_w),
            ])
            .split(area);

        Paragraph::new(format!("{elapsed_str} "))
            .style(self.theme.progress_time())
            .render(cols[0], frame);

        ProgressBar::new()
            .ratio(ratio)
            .style(Style::new().fg(self.theme.fg_secondary))
            .gauge_style(self.theme.progress_filled())
            .render(cols[1], frame);

        Paragraph::new(format!(" {total_str}"))
            .style(self.theme.progress_time())
            .render(cols[2], frame);
    }

    fn render_spectrum(&self, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        // Reuse the cached painter — grows if needed, never shrinks.
        let mut painter = self.spectrum_painter.borrow_mut();
        painter.ensure_for_area(area, Mode::Braille);
        painter.clear();

        let (canvas_w, canvas_h) = painter.size();
        let bands = self.spectrum.len().max(1);
        let cw = usize::from(canvas_w);
        let baseline = i32::from(canvas_h) - 1;

        // Proportional positioning — each band spans from
        // (i * canvas_w / bands) to ((i+1) * canvas_w / bands).
        // This distributes the full width evenly with no truncation gap.
        for (i, &val) in self.spectrum.iter().enumerate() {
            let height = f64_to_i32(val * f64::from(canvas_h), 0, i32::from(canvas_h));
            let x_start = (i * cw) / bands;
            let x_end = ((i + 1) * cw) / bands;
            let color = self.spectrum_colors[i];

            for x_pos in x_start..x_end {
                let xp = i32::try_from(x_pos).unwrap_or(i32::MAX);
                for dy in 0..height {
                    painter.point_colored(xp, baseline - dy, color);
                }
            }
        }

        CanvasRef::from_painter(&painter)
            .style(Style::new().fg(self.theme.accent))
            .render(area, frame);
    }

    fn view_search(&self, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        let chunks = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // search input
                Constraint::Fixed(1), // spacer
                Constraint::Min(1),   // results
                Constraint::Fixed(1), // help
            ])
            .split(area);

        let mut input = self.search_input.clone();
        input = input
            .with_style(Style::new().fg(self.theme.fg_primary))
            .with_cursor_style(Style::new().fg(self.theme.accent))
            .with_placeholder("Search…")
            .with_placeholder_style(self.theme.muted());
        input.render(chunks[0], frame);

        if self.search_entries.is_empty() {
            let msg = if self.search_input.value().is_empty() {
                "Type to search"
            } else {
                "No results"
            };
            Paragraph::new(msg)
                .style(self.theme.muted())
                .render(chunks[2], frame);
        } else {
            let items: Vec<ListItem> = self
                .search_entries
                .iter()
                .map(|entry| match entry {
                    SearchEntry::Header(label) => {
                        ListItem::new(Line::from(Span::styled(label, self.theme.search_header())))
                    }
                    SearchEntry::Track { display, .. }
                    | SearchEntry::Album { display }
                    | SearchEntry::Artist { display }
                    | SearchEntry::Playlist { display } => ListItem::new(format!("  {display}")),
                })
                .collect();

            let list = List::new(items)
                .style(self.theme.list_normal())
                .highlight_style(self.theme.list_selected())
                .highlight_symbol("▶ ");

            let mut state = self.search_list_state.clone();
            StatefulWidget::render(&list, chunks[2], frame, &mut state);
        }

        let help = if self.search_focused {
            "Enter search  Tab/↓ results  Esc cancel"
        } else {
            "/ search  j/k navigate  Enter/␣ play  Esc back  q back"
        };
        render_help_line(help, &self.theme, chunks[3], frame);
        self.render_error(area, frame);
    }

    fn view_devices(&self, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        let chunks = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // heading
                Constraint::Fixed(1), // spacer
                Constraint::Min(1),   // device list
                Constraint::Fixed(1), // help
            ])
            .split(area);

        Paragraph::new(" Devices")
            .style(self.theme.track_name())
            .render(chunks[0], frame);

        if self.devices.is_empty() {
            Paragraph::new("No devices found")
                .style(self.theme.muted())
                .render(chunks[2], frame);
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
                .style(self.theme.list_normal())
                .highlight_style(self.theme.list_selected())
                .highlight_symbol("▶ ");

            let mut state = self.device_list_state.clone();
            StatefulWidget::render(&list, chunks[2], frame, &mut state);
        }

        render_help_line(
            "j/k navigate  Enter/␣ transfer  Esc back  q back",
            &self.theme,
            chunks[3],
            frame,
        );
        self.render_error(area, frame);
    }

    fn view_queue(&self, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        let chunks = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // heading
                Constraint::Fixed(1), // spacer
                Constraint::Min(1),   // track list
                Constraint::Fixed(1), // help
            ])
            .split(area);

        Paragraph::new(" Queue")
            .style(self.theme.track_name())
            .render(chunks[0], frame);

        if self.queue_tracks.is_empty() {
            Paragraph::new("Queue is empty")
                .style(self.theme.muted())
                .render(chunks[2], frame);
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
                .style(self.theme.list_normal())
                .highlight_style(self.theme.list_selected())
                .highlight_symbol("▶ ");

            let mut state = self.queue_list_state.clone();
            StatefulWidget::render(&list, chunks[2], frame, &mut state);
        }

        render_help_line(
            "j/k navigate  Enter/␣ play  Esc back  q back",
            &self.theme,
            chunks[3],
            frame,
        );
        self.render_error(area, frame);
    }

    fn view_library(&self, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        let chunks = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // tab bar / breadcrumb
                Constraint::Fixed(1), // spacer
                Constraint::Min(1),   // list
                Constraint::Fixed(1), // help
            ])
            .split(area);

        // Tab bar (only at root level)
        if self.library_breadcrumb.is_empty() {
            let tab_spans = vec![
                Span::styled(
                    " 1 Tracks ",
                    if self.library_view == LibraryView::SavedTracks {
                        self.theme.active_badge()
                    } else {
                        self.theme.body()
                    },
                ),
                Span::raw("  "),
                Span::styled(
                    " 2 Albums ",
                    if self.library_view == LibraryView::SavedAlbums {
                        self.theme.active_badge()
                    } else {
                        self.theme.body()
                    },
                ),
                Span::raw("  "),
                Span::styled(
                    " 3 Playlists ",
                    if self.library_view == LibraryView::SavedPlaylists {
                        self.theme.active_badge()
                    } else {
                        self.theme.body()
                    },
                ),
            ];
            Paragraph::new(Line::from_spans(tab_spans)).render(chunks[0], frame);
        } else {
            // Show breadcrumb trail
            let crumb_text = self.library_breadcrumb_text();
            Paragraph::new(crumb_text)
                .style(self.theme.muted())
                .render(chunks[0], frame);
        }

        match self.library_view {
            LibraryView::SavedTracks
            | LibraryView::AlbumTracks { .. }
            | LibraryView::PlaylistTracks { .. } => {
                self.render_library_tracks(chunks[2], frame);
            }
            LibraryView::SavedAlbums | LibraryView::ArtistAlbums { .. } => {
                self.render_library_albums(chunks[2], frame);
            }
            LibraryView::SavedPlaylists => {
                self.render_library_playlists(chunks[2], frame);
            }
        }

        let help = match self.library_view {
            LibraryView::SavedTracks => {
                "j/k navigate  Enter/␣ play  1/2/3 tabs  h/⌫ back  Esc now playing  q back"
            }
            LibraryView::SavedAlbums | LibraryView::SavedPlaylists => {
                "j/k navigate  Enter/␣ open  1/2/3 tabs  h/⌫ back  Esc now playing  q back"
            }
            LibraryView::AlbumTracks { .. } | LibraryView::PlaylistTracks { .. } => {
                "j/k navigate  Enter/␣ play  h/⌫ back  q back"
            }
            LibraryView::ArtistAlbums { .. } => "j/k navigate  Enter/␣ open  h/⌫ back  q back",
        };
        render_help_line(help, &self.theme, chunks[3], frame);
        self.render_error(area, frame);
    }

    fn library_breadcrumb_text(&self) -> String {
        let mut parts: Vec<&str> = vec!["Library"];
        for crumb in &self.library_breadcrumb {
            parts.push(library_view_label(&crumb.view));
        }
        parts.push(library_view_label(&self.library_view));
        parts.join(" › ")
    }

    fn render_library_tracks(&self, area: Rect, frame: &mut Frame) {
        if self.library_tracks.is_empty() {
            let msg = match self.library_view {
                LibraryView::SavedTracks => "No saved tracks",
                LibraryView::AlbumTracks { .. } | LibraryView::PlaylistTracks { .. } => "No tracks",
                _ => "No items",
            };
            Paragraph::new(msg)
                .style(self.theme.muted())
                .render(area, frame);
            return;
        }

        let items: Vec<ListItem> = self
            .library_tracks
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
            .style(self.theme.list_normal())
            .highlight_style(self.theme.list_selected())
            .highlight_symbol("▶ ");

        // Split area to show pagination info below the list.
        if self.library_tracks.len() < self.library_tracks_total as usize {
            let split = Flex::vertical()
                .constraints([Constraint::Min(1), Constraint::Fixed(1)])
                .split(area);

            let mut state = self.library_tracks_list_state.clone();
            StatefulWidget::render(&list, split[0], frame, &mut state);

            let info = format!(
                "Showing {}/{} — scroll down to load more",
                self.library_tracks.len(),
                self.library_tracks_total
            );
            Paragraph::new(info)
                .style(self.theme.muted())
                .render(split[1], frame);
        } else {
            let mut state = self.library_tracks_list_state.clone();
            StatefulWidget::render(&list, area, frame, &mut state);
        }
    }

    fn render_library_albums(&self, area: Rect, frame: &mut Frame) {
        if self.library_albums.is_empty() {
            let msg = match self.library_view {
                LibraryView::SavedAlbums => "No saved albums",
                LibraryView::ArtistAlbums { .. } => "No albums",
                _ => "No items",
            };
            Paragraph::new(msg)
                .style(self.theme.muted())
                .render(area, frame);
            return;
        }

        let items: Vec<ListItem> = self
            .library_albums
            .iter()
            .map(|album| {
                let display = if album.artists.is_empty() {
                    album.name.clone()
                } else {
                    format!("{} — {}", album.name, format_artists(&album.artists))
                };
                ListItem::new(format!("  {display}"))
            })
            .collect();

        let list = List::new(items)
            .style(self.theme.list_normal())
            .highlight_style(self.theme.list_selected())
            .highlight_symbol("▶ ");

        if self.library_albums.len() < self.library_albums_total as usize {
            let split = Flex::vertical()
                .constraints([Constraint::Min(1), Constraint::Fixed(1)])
                .split(area);

            let mut state = self.library_albums_list_state.clone();
            StatefulWidget::render(&list, split[0], frame, &mut state);

            let info = format!(
                "Showing {}/{} — scroll down to load more",
                self.library_albums.len(),
                self.library_albums_total
            );
            Paragraph::new(info)
                .style(self.theme.muted())
                .render(split[1], frame);
        } else {
            let mut state = self.library_albums_list_state.clone();
            StatefulWidget::render(&list, area, frame, &mut state);
        }
    }

    fn render_library_playlists(&self, area: Rect, frame: &mut Frame) {
        if self.library_playlists.is_empty() {
            Paragraph::new("No saved playlists")
                .style(self.theme.muted())
                .render(area, frame);
            return;
        }

        let items: Vec<ListItem> = self
            .library_playlists
            .iter()
            .map(|playlist| {
                let display = format!("{} — {}", playlist.name, playlist.owner);
                ListItem::new(format!("  {display}"))
            })
            .collect();

        let list = List::new(items)
            .style(self.theme.list_normal())
            .highlight_style(self.theme.list_selected())
            .highlight_symbol("▶ ");

        if self.library_playlists.len() < self.library_playlists_total as usize {
            let split = Flex::vertical()
                .constraints([Constraint::Min(1), Constraint::Fixed(1)])
                .split(area);

            let mut state = self.library_playlists_list_state.clone();
            StatefulWidget::render(&list, split[0], frame, &mut state);

            let info = format!(
                "Showing {}/{} — scroll down to load more",
                self.library_playlists.len(),
                self.library_playlists_total
            );
            Paragraph::new(info)
                .style(self.theme.muted())
                .render(split[1], frame);
        } else {
            let mut state = self.library_playlists_list_state.clone();
            StatefulWidget::render(&list, area, frame, &mut state);
        }
    }

    /// Render a centered message when the terminal is too small.
    fn render_too_small(&self, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }
        let msg = format!(
            "Terminal too small ({}×{} minimum)",
            layout::MIN_WIDTH,
            layout::MIN_HEIGHT
        );
        let y = area.y + area.height / 2;
        if y < area.bottom() {
            let msg_area = Rect::new(area.x, y, area.width, 1);
            Paragraph::new(msg)
                .style(self.theme.muted())
                .render(msg_area, frame);
        }
    }

    fn render_error(&self, area: Rect, frame: &mut Frame) {
        if let Some(ref err) = self.error {
            let y = area.bottom().saturating_sub(2);
            if y >= area.y {
                let err_area = Rect::new(area.x, y, area.width, 1);
                Paragraph::new(format!("⚠ {err}"))
                    .style(self.theme.error())
                    .render(err_area, frame);
            }
        }
    }

    /// Render the theme picker as a centered overlay with dimmed backdrop.
    ///
    /// The picker shows all built-in themes with the current selection
    /// highlighted. Navigating with j/k applies a live preview; Enter
    /// confirms, Esc reverts.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn render_theme_picker_overlay(&self, area: Rect, frame: &mut Frame) {
        let themes = theme::ThemeName::ALL;
        let item_count = themes.len() as u16;
        // Panel sizing: title + separator + items + help + border padding.
        let panel_h = (item_count + 5).min(area.height);
        let panel_w = 30u16.min(area.width.saturating_sub(4));
        if panel_w < 10 || panel_h < 5 {
            return;
        }

        // Dim the background.
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                if let Some(cell) = frame.buffer.get(x, y) {
                    let mut c = *cell;
                    c.fg = dim_color(c.fg, 0.3);
                    c.bg = dim_color(c.bg, 0.3);
                    frame.buffer.set(x, y, c);
                }
            }
        }

        // Center the panel.
        let panel_x = area.x + (area.width.saturating_sub(panel_w)) / 2;
        let panel_y = area.y + (area.height.saturating_sub(panel_h)) / 2;
        let panel = Rect::new(panel_x, panel_y, panel_w, panel_h);

        // Fill background and draw border.
        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .title(" Theme ")
            .style(self.theme.border_focused());
        let inner = block.inner(panel);
        // Clear the panel area.
        for y in panel.y..panel.bottom() {
            for x in panel.x..panel.right() {
                frame.buffer.set(
                    x,
                    y,
                    ftui::Cell::from_char(' ').with_bg(self.theme.bg_surface),
                );
            }
        }
        block.render(panel, frame);

        if inner.is_empty() {
            return;
        }

        // Layout: items + spacer + help.
        let chunks = Flex::vertical()
            .constraints([
                Constraint::Min(1),   // theme list
                Constraint::Fixed(1), // help line
            ])
            .split(inner);

        // Build list items.
        let items: Vec<ListItem> = themes
            .iter()
            .map(|name| {
                let active = *name == self.theme_name;
                let marker = if active { " ●" } else { "" };
                let label = format!(" {}{marker}", name.display_name());
                let style = if active {
                    self.theme.active_badge()
                } else {
                    self.theme.list_normal()
                };
                ListItem::new(Line::from(Span::styled(label, style)))
            })
            .collect();

        let list = List::new(items)
            .style(Style::new().bg(self.theme.bg_surface))
            .highlight_style(self.theme.list_selected());
        let mut state = ListState::default();
        state.select(Some(self.theme_picker_selected));
        StatefulWidget::render(&list, chunks[0], frame, &mut state);

        // Help line.
        render_help_line(
            "j/k navigate  ↵ confirm  esc cancel",
            &self.theme,
            chunks[1],
            frame,
        );
    }

    /// Render the debug overlay by writing cells directly to the buffer.
    /// Zero heap allocations — all formatting uses a stack buffer.
    #[allow(clippy::too_many_lines)]
    fn render_debug_overlay(&self, area: Rect, frame: &mut Frame) {
        let panel_w: u16 = 40;
        let panel_h: u16 = 12;
        if area.width < panel_w + 2 || area.height < panel_h + 2 {
            return;
        }

        let x0 = area.right().saturating_sub(panel_w + 1);
        let y0 = area.y + 1;
        let inner_x = x0 + 1;
        let inner_w = panel_w.saturating_sub(2);

        // Clear panel area and draw border directly.
        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .title(" Debug (F1) ")
            .style(self.theme.debug_border());
        let panel_area = Rect::new(x0, y0, panel_w, panel_h);
        for y in y0..y0.saturating_add(panel_h) {
            for x in x0..x0.saturating_add(panel_w) {
                frame.buffer.set(x, y, ftui::Cell::from_char(' '));
            }
        }
        block.render(panel_area, frame);

        let mut row = y0 + 1;
        let mut fmt = StackFmt::new();
        let stats = &self.debug_stats;

        // FPS
        write_label(
            &mut frame.buffer,
            inner_x,
            row,
            "FPS: ",
            &self.theme,
            inner_w,
        );
        fmt.clear();
        let _ = write!(fmt, "{}", stats.fps);
        write_value(
            &mut frame.buffer,
            inner_x + 5,
            row,
            fmt.as_str(),
            &self.theme,
            inner_w.saturating_sub(5),
        );
        row += 1;

        // View
        let view_name = match self.view {
            ActiveView::NowPlaying => "Now Playing",
            ActiveView::Search => "Search",
            ActiveView::Devices => "Devices",
            ActiveView::Queue => "Queue",
            ActiveView::Library => "Library",
        };
        write_label(
            &mut frame.buffer,
            inner_x,
            row,
            "View: ",
            &self.theme,
            inner_w,
        );
        write_value(
            &mut frame.buffer,
            inner_x + 6,
            row,
            view_name,
            &self.theme,
            inner_w.saturating_sub(6),
        );
        row += 1;

        // Degradation
        let deg = frame.degradation;
        write_label(
            &mut frame.buffer,
            inner_x,
            row,
            "Degradation: ",
            &self.theme,
            inner_w,
        );
        let deg_color = if deg.is_full() {
            self.theme.debug_value
        } else {
            self.theme.debug_warn
        };
        write_colored(
            &mut frame.buffer,
            inner_x + 13,
            row,
            deg.as_str(),
            deg_color,
            inner_w.saturating_sub(13),
        );
        row += 1;

        row = render_debug_budget(
            &mut frame.buffer,
            &mut fmt,
            stats,
            &self.theme,
            inner_x,
            row,
            inner_w,
        );

        // Spectrum buffer size
        if let Ok(painter) = self.spectrum_painter.try_borrow() {
            let (pw, ph) = painter.size();
            if pw > 0 && ph > 0 {
                fmt.clear();
                let _ = write!(fmt, "Spectrum: {pw}x{ph} sub-px");
                write_value(
                    &mut frame.buffer,
                    inner_x,
                    row,
                    fmt.as_str(),
                    &self.theme,
                    inner_w,
                );
            }
        }
    }
}

/// Render budget stats into the debug overlay. Returns the next row.
fn render_debug_budget(
    buf: &mut ftui::Buffer,
    fmt: &mut StackFmt,
    stats: &DebugStats,
    theme: &theme::Theme,
    x: u16,
    mut row: u16,
    w: u16,
) -> u16 {
    if !stats.has_budget {
        write_label(buf, x, row, "Budget: no data yet", theme, w);
        return row + 1;
    }

    let frame_ms = stats.frame_time_us / 1000.0;
    let budget_ms = stats.budget_us / 1000.0;
    let over = frame_ms > budget_ms;

    write_label(buf, x, row, "Frame: ", theme, w);
    fmt.clear();
    let _ = write!(fmt, "{frame_ms:.2}ms / {budget_ms:.1}ms");
    let color = if over {
        theme.debug_warn
    } else {
        theme.debug_value
    };
    write_colored(buf, x + 7, row, fmt.as_str(), color, w.saturating_sub(7));
    row += 1;

    fmt.clear();
    let _ = write!(fmt, "PID: {:.3}  E: {:.2}", stats.pid_output, stats.e_value);
    write_value(buf, x, row, fmt.as_str(), theme, w);
    row += 1;

    let decision_str = stats.decision.as_str();
    let decision_color = match stats.decision {
        ftui::render::budget::BudgetDecision::Hold => theme.debug_value,
        _ => theme.debug_warn,
    };
    write_label(buf, x, row, "Decision: ", theme, w);
    write_colored(
        buf,
        x + 10,
        row,
        decision_str,
        decision_color,
        w.saturating_sub(10),
    );
    row += 1;

    if stats.in_warmup {
        write_label(buf, x, row, "  (e-process warming up)", theme, w);
        row += 1;
    }

    fmt.clear();
    let _ = write!(fmt, "Frame #{}", stats.frame_idx);
    write_label(buf, x, row, fmt.as_str(), theme, w);
    row + 1
}

fn library_view_label(view: &LibraryView) -> &str {
    match view {
        LibraryView::SavedTracks => "Tracks",
        LibraryView::SavedAlbums => "Albums",
        LibraryView::SavedPlaylists => "Playlists",
        LibraryView::AlbumTracks { album_name, .. } => album_name,
        LibraryView::ArtistAlbums { artist_name, .. } => artist_name,
        LibraryView::PlaylistTracks { playlist_name, .. } => playlist_name,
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

fn render_help_line(text: &str, theme: &theme::Theme, area: Rect, frame: &mut Frame) {
    Paragraph::new(text).style(theme.help()).render(area, frame);
}

/// Render subtle playback status badges (shuffle, repeat, volume).
fn render_status_badges(state: &PlayState, theme: &theme::Theme, area: Rect, frame: &mut Frame) {
    if area.is_empty() {
        return;
    }

    let mut spans: Vec<Span<'_>> = Vec::with_capacity(6);

    // Playback state icon.
    match state.status {
        PlaybackStatus::Playing => {
            spans.push(Span::styled("▶ Playing", theme.playing()));
        }
        PlaybackStatus::Paused => {
            spans.push(Span::styled("⏸ Paused", theme.paused()));
        }
    }

    spans.push(Span::styled("   ", theme.status_badge()));

    // Volume.
    spans.push(Span::styled(
        format!("vol {}", state.volume),
        theme.status_badge(),
    ));

    // Shuffle.
    if state.shuffle == ShuffleState::On {
        spans.push(Span::styled("  ·  ", theme.status_badge()));
        spans.push(Span::styled("shuffle", theme.status_badge_active()));
    }

    // Repeat.
    match state.repeat {
        RepeatMode::Off => {}
        RepeatMode::Track => {
            spans.push(Span::styled("  ·  ", theme.status_badge()));
            spans.push(Span::styled("repeat track", theme.status_badge_active()));
        }
        RepeatMode::Context => {
            spans.push(Span::styled("  ·  ", theme.status_badge()));
            spans.push(Span::styled("repeat all", theme.status_badge_active()));
        }
    }

    Paragraph::new(Line::from_spans(spans)).render(area, frame);
}

/// Inset a rectangle by the given amounts on each side.
fn inset(area: Rect, top: u16, right: u16, bottom: u16, left: u16) -> Rect {
    Rect::new(
        area.x + left,
        area.y + top,
        area.width.saturating_sub(left + right),
        area.height.saturating_sub(top + bottom),
    )
}

/// Clamp and round an `f64` into an `i32` range.
fn f64_to_i32(val: f64, min: i32, max: i32) -> i32 {
    let clamped = val.round().clamp(f64::from(min), f64::from(max));
    // After clamping to i32 range, the integer part fits.
    #[allow(clippy::cast_possible_truncation)]
    let result = clamped as i32;
    result
}

/// Dim a color by a factor (0.0 = black, 1.0 = unchanged).
///
/// Used for the dimmed backdrop behind overlay panels.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn dim_color(c: ftui::PackedRgba, factor: f64) -> ftui::PackedRgba {
    ftui::PackedRgba::rgba(
        (f64::from(c.r()) * factor) as u8,
        (f64::from(c.g()) * factor) as u8,
        (f64::from(c.b()) * factor) as u8,
        c.a(),
    )
}

// Stack-allocated formatter for the debug overlay. 128 bytes is enough
// for any single line we render (longest is ~50 chars).
struct StackFmt {
    buf: [u8; 128],
    len: usize,
}

impl StackFmt {
    fn new() -> Self {
        Self {
            buf: [0; 128],
            len: 0,
        }
    }

    fn clear(&mut self) {
        self.len = 0;
    }

    fn as_str(&self) -> &str {
        // All callers write ASCII (numbers and static labels), so the
        // buffer is always valid UTF-8. The fallback handles the
        // theoretical case where a multi-byte char is truncated at the
        // buffer boundary.
        std::str::from_utf8(&self.buf[..self.len]).unwrap_or("?")
    }
}

impl std::fmt::Write for StackFmt {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let bytes = s.as_bytes();
        let avail = self.buf.len() - self.len;
        let n = bytes.len().min(avail);
        self.buf[self.len..self.len + n].copy_from_slice(&bytes[..n]);
        self.len += n;
        Ok(())
    }
}

/// Write a label string directly to the buffer in the debug label color.
fn write_label(
    buf: &mut ftui::Buffer,
    x: u16,
    y: u16,
    text: &str,
    theme: &theme::Theme,
    max_w: u16,
) {
    write_colored(buf, x, y, text, theme.debug_label, max_w);
}

/// Write a value string directly to the buffer in the debug value color.
fn write_value(
    buf: &mut ftui::Buffer,
    x: u16,
    y: u16,
    text: &str,
    theme: &theme::Theme,
    max_w: u16,
) {
    write_colored(buf, x, y, text, theme.debug_value, max_w);
}

/// Write a string directly into the cell buffer — no widget overhead.
fn write_colored(
    buf: &mut ftui::Buffer,
    x: u16,
    y: u16,
    text: &str,
    fg: ftui::PackedRgba,
    max_w: u16,
) {
    for (i, ch) in text.chars().enumerate() {
        let col = x.saturating_add(u16::try_from(i).unwrap_or(u16::MAX));
        if i >= usize::from(max_w) {
            break;
        }
        buf.set(col, y, ftui::Cell::from_char(ch).with_fg(fg));
    }
}

fn usize_to_u32(val: usize) -> u32 {
    u32::try_from(val).unwrap_or(u32::MAX)
}

fn format_device_type(dt: sp_core::DeviceType) -> &'static str {
    match dt {
        sp_core::DeviceType::Computer => "Computer",
        sp_core::DeviceType::Smartphone => "Smartphone",
        sp_core::DeviceType::Speaker => "Speaker",
        sp_core::DeviceType::Other => "Other",
    }
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use sp_core::Album;
    use sp_core::AlbumId;
    use sp_core::Artist;
    use sp_core::ArtistId;
    use sp_core::PlaybackStatus;
    use sp_core::Playlist;
    use sp_core::PlaylistId;
    use sp_core::SpectrumData;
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
            theme::ThemeName::default(),
            None,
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
    fn toggle_play_pause_does_not_mutate_local_state() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());

        // The TUI no longer applies optimistic state changes —
        // the server is the sole authority.  Pressing toggle sends
        // a command but does not touch self.playback.
        app.update(Msg::TogglePlayPause);
        assert_eq!(
            app.playback.as_ref().unwrap().status,
            PlaybackStatus::Playing, // unchanged — was Playing, stays Playing
        );
    }

    #[test]
    fn volume_helpers_clamp_correctly() {
        assert_eq!(TuiApp::volume_up(Volume::new(75)).get(), 80);
        assert_eq!(TuiApp::volume_up(Volume::new(98)).get(), 100);
        assert_eq!(TuiApp::volume_down(Volume::new(2)).get(), 0);
        assert_eq!(TuiApp::volume_down(Volume::new(50)).get(), 45);
    }

    #[test]
    fn volume_update_optimistically_changes_local_state() {
        let mut app = test_app();
        app.playback = Some(sample_play_state()); // volume starts at 75
        app.update(Msg::VolumeUp);
        // Optimistic update — volume changes immediately for responsive UI.
        // The next StateChanged from the server will correct any mismatch.
        assert_eq!(app.playback.as_ref().unwrap().volume.get(), 80);
    }

    #[test]
    fn shuffle_update_does_not_mutate_local_state() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());
        app.update(Msg::ToggleShuffle);
        assert_eq!(app.playback.as_ref().unwrap().shuffle, ShuffleState::Off);
    }

    #[test]
    fn repeat_update_does_not_mutate_local_state() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());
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
    fn tick_does_not_mutate_stored_progress() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());
        app.state_received_at = Some(Instant::now());
        app.update(Msg::Tick);
        // The stored progress is never mutated — display_progress()
        // computes live progress on the fly from the server's
        // snapshot + elapsed wall-clock time.
        assert_eq!(
            app.playback.as_ref().unwrap().progress,
            Duration::from_secs(45),
        );
    }

    #[test]
    fn display_progress_advances_when_playing() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());
        app.state_received_at = Some(Instant::now() - Duration::from_secs(3));
        // display_progress = stored 45s + 3s elapsed = ~48s
        let progress = app.display_progress();
        assert!(progress >= Duration::from_secs(48));
        assert!(progress < Duration::from_secs(49));
    }

    #[test]
    fn display_progress_frozen_when_paused() {
        let mut app = test_app();
        let mut state = sample_play_state();
        state.status = PlaybackStatus::Paused;
        app.playback = Some(state);
        app.state_received_at = Some(Instant::now() - Duration::from_secs(10));
        // Paused — display_progress should not add elapsed time.
        assert_eq!(app.display_progress(), Duration::from_secs(45));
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
    fn init_returns_batch_command() {
        let mut app = test_app();
        let cmd = app.init();
        assert!(matches!(cmd, Cmd::Batch(..)));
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

    fn sample_album() -> Album {
        Album {
            id: AlbumId::new("al1".to_string()),
            name: "Test Album".to_string(),
            artists: vec![Artist {
                id: ArtistId::new("a1".to_string()),
                name: "Test Artist".to_string(),
            }],
            images: vec![],
        }
    }

    #[test]
    fn open_library_switches_view() {
        let mut app = test_app();
        let cmd = app.update(Msg::OpenLibrary);
        assert_eq!(app.view, ActiveView::Library);
        assert_eq!(app.library_view, LibraryView::SavedTracks);
        assert!(app.library_breadcrumb.is_empty());
        assert!(matches!(cmd, Cmd::Task(..)));
    }

    #[test]
    fn got_saved_tracks_populates_list() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedTracks;
        let tracks = vec![sample_track(), sample_track()];
        app.update(Msg::GotSavedTracks { tracks, total: 100 });
        assert_eq!(app.library_tracks.len(), 2);
        assert_eq!(app.library_tracks_total, 100);
        assert_eq!(app.library_tracks_list_state.selected(), Some(0));
    }

    #[test]
    fn got_saved_tracks_appends_on_pagination() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedTracks;

        // First page
        app.update(Msg::GotSavedTracks {
            tracks: vec![sample_track()],
            total: 2,
        });
        assert_eq!(app.library_tracks.len(), 1);

        // Second page (offset > 0)
        app.library_tracks_offset = 1;
        app.update(Msg::GotSavedTracks {
            tracks: vec![sample_track()],
            total: 2,
        });
        assert_eq!(app.library_tracks.len(), 2);
    }

    #[test]
    fn got_saved_albums_populates_list() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedAlbums;
        let albums = vec![sample_album()];
        app.update(Msg::GotSavedAlbums { albums, total: 10 });
        assert_eq!(app.library_albums.len(), 1);
        assert_eq!(app.library_albums_total, 10);
        assert_eq!(app.library_albums_list_state.selected(), Some(0));
    }

    #[test]
    fn got_album_tracks_populates_list() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        let tracks = vec![sample_track(), sample_track(), sample_track()];
        app.update(Msg::GotAlbumTracks(tracks));
        assert_eq!(app.library_tracks.len(), 3);
        assert_eq!(app.library_tracks_total, 3);
        assert_eq!(app.library_tracks_list_state.selected(), Some(0));
    }

    #[test]
    fn got_artist_albums_populates_list() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        let albums = vec![sample_album(), sample_album()];
        app.update(Msg::GotArtistAlbums(albums));
        assert_eq!(app.library_albums.len(), 2);
        assert_eq!(app.library_albums_total, 2);
        assert_eq!(app.library_albums_list_state.selected(), Some(0));
    }

    #[test]
    fn library_selection_navigates() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedTracks;
        app.library_tracks = vec![sample_track(), sample_track(), sample_track()];
        app.library_tracks_list_state.select(Some(0));

        app.update(Msg::SelectNext);
        assert_eq!(app.library_tracks_list_state.selected(), Some(1));

        app.update(Msg::SelectNext);
        assert_eq!(app.library_tracks_list_state.selected(), Some(2));

        // Wraps around
        app.update(Msg::SelectNext);
        assert_eq!(app.library_tracks_list_state.selected(), Some(0));
    }

    #[test]
    fn library_tab_switching() {
        let mut app = test_app();
        app.view = ActiveView::Library;

        let cmd = app.update(Msg::LibrarySavedAlbums);
        assert_eq!(app.library_view, LibraryView::SavedAlbums);
        assert!(matches!(cmd, Cmd::Task(..)));

        let cmd = app.update(Msg::LibrarySavedTracks);
        assert_eq!(app.library_view, LibraryView::SavedTracks);
        assert!(matches!(cmd, Cmd::Task(..)));
    }

    #[test]
    fn library_breadcrumb_navigation() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedAlbums;
        app.library_albums = vec![sample_album()];
        app.library_albums_list_state.select(Some(0));

        // Drill into an album
        app.update(Msg::LibraryOpenAlbum {
            album_id: AlbumId::new("al1".to_string()),
            album_name: "Test Album".to_string(),
        });
        assert!(matches!(app.library_view, LibraryView::AlbumTracks { .. }));
        assert_eq!(app.library_breadcrumb.len(), 1);

        // Go back
        app.update(Msg::LibraryBack);
        assert_eq!(app.library_view, LibraryView::SavedAlbums);
        assert!(app.library_breadcrumb.is_empty());
    }

    #[test]
    fn library_back_at_root_goes_to_now_playing() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedTracks;
        assert!(app.library_breadcrumb.is_empty());

        app.update(Msg::LibraryBack);
        assert_eq!(app.view, ActiveView::NowPlaying);
    }

    #[test]
    fn quit_from_library_goes_to_now_playing() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        let cmd = app.update(Msg::Quit);
        assert!(matches!(cmd, Cmd::None));
        assert_eq!(app.view, ActiveView::NowPlaying);
    }

    #[test]
    fn maybe_load_more_updates_offset_and_prevents_duplicates() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedTracks;

        // Simulate having loaded first page (50 tracks, 200 total)
        app.library_tracks = (0..50).map(|_| sample_track()).collect();
        app.library_tracks_total = 200;
        app.library_tracks_offset = 0;
        app.library_tracks_list_state.select(Some(45)); // near bottom

        // First call should trigger load and update offset
        let cmd = app.maybe_load_more_library();
        assert!(matches!(cmd, Cmd::Task(..)));
        assert_eq!(app.library_tracks_offset, 50);

        // Second call should NOT trigger (offset already at loaded)
        let cmd = app.maybe_load_more_library();
        assert!(matches!(cmd, Cmd::None));
    }

    #[test]
    fn reopen_library_resets_offset() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedTracks;
        app.library_tracks_offset = 50; // simulate having scrolled

        app.update(Msg::OpenLibrary);
        assert_eq!(app.library_tracks_offset, 0);
    }

    #[test]
    fn library_tab_switch_resets_offset() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedTracks;
        app.library_tracks_offset = 50;

        app.update(Msg::LibrarySavedAlbums);
        assert_eq!(app.library_albums_offset, 0);

        app.library_albums_offset = 30;
        app.update(Msg::LibrarySavedTracks);
        assert_eq!(app.library_tracks_offset, 0);
    }

    fn sample_playlist() -> Playlist {
        Playlist {
            id: PlaylistId::new("pl1".to_string()),
            name: "Test Playlist".to_string(),
            owner: "testuser".to_string(),
        }
    }

    #[test]
    fn library_playlists_tab_switching() {
        let mut app = test_app();
        app.view = ActiveView::Library;

        let cmd = app.update(Msg::LibrarySavedPlaylists);
        assert_eq!(app.library_view, LibraryView::SavedPlaylists);
        assert!(matches!(cmd, Cmd::Task(..)));

        let cmd = app.update(Msg::LibrarySavedTracks);
        assert_eq!(app.library_view, LibraryView::SavedTracks);
        assert!(matches!(cmd, Cmd::Task(..)));
    }

    #[test]
    fn got_saved_playlists_populates_list() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedPlaylists;
        let playlists = vec![sample_playlist(), sample_playlist()];
        app.update(Msg::GotSavedPlaylists {
            playlists,
            total: 10,
        });
        assert_eq!(app.library_playlists.len(), 2);
        assert_eq!(app.library_playlists_total, 10);
        assert_eq!(app.library_playlists_list_state.selected(), Some(0));
    }

    #[test]
    fn got_saved_playlists_appends_on_pagination() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedPlaylists;

        // First page
        app.update(Msg::GotSavedPlaylists {
            playlists: vec![sample_playlist()],
            total: 2,
        });
        assert_eq!(app.library_playlists.len(), 1);

        // Second page (offset > 0)
        app.library_playlists_offset = 1;
        app.update(Msg::GotSavedPlaylists {
            playlists: vec![sample_playlist()],
            total: 2,
        });
        assert_eq!(app.library_playlists.len(), 2);
    }

    #[test]
    fn got_saved_playlists_empty_selects_none() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedPlaylists;
        app.update(Msg::GotSavedPlaylists {
            playlists: vec![],
            total: 0,
        });
        assert!(app.library_playlists.is_empty());
        assert_eq!(app.library_playlists_list_state.selected(), None);
    }

    #[test]
    fn got_playlist_tracks_populates_list() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        let tracks = vec![sample_track(), sample_track(), sample_track()];
        app.update(Msg::GotPlaylistTracks(tracks));
        assert_eq!(app.library_tracks.len(), 3);
        assert_eq!(app.library_tracks_total, 3);
        assert_eq!(app.library_tracks_list_state.selected(), Some(0));
    }

    #[test]
    fn playlist_breadcrumb_navigation() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedPlaylists;
        app.library_playlists = vec![sample_playlist()];
        app.library_playlists_list_state.select(Some(0));

        // Drill into a playlist
        app.update(Msg::LibraryOpenPlaylist {
            playlist_id: PlaylistId::new("pl1".to_string()),
            playlist_name: "Test Playlist".to_string(),
        });
        assert!(matches!(
            app.library_view,
            LibraryView::PlaylistTracks { .. }
        ));
        assert_eq!(app.library_breadcrumb.len(), 1);

        // Go back
        app.update(Msg::LibraryBack);
        assert_eq!(app.library_view, LibraryView::SavedPlaylists);
        assert!(app.library_breadcrumb.is_empty());
    }

    #[test]
    fn playlist_selection_navigates() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedPlaylists;
        app.library_playlists = vec![sample_playlist(), sample_playlist(), sample_playlist()];
        app.library_playlists_list_state.select(Some(0));

        app.update(Msg::SelectNext);
        assert_eq!(app.library_playlists_list_state.selected(), Some(1));

        app.update(Msg::SelectNext);
        assert_eq!(app.library_playlists_list_state.selected(), Some(2));

        // Wraps around
        app.update(Msg::SelectNext);
        assert_eq!(app.library_playlists_list_state.selected(), Some(0));
    }

    #[test]
    fn playlist_tab_switch_resets_offset() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_playlists_offset = 50;

        app.update(Msg::LibrarySavedPlaylists);
        assert_eq!(app.library_playlists_offset, 0);
    }

    #[test]
    fn maybe_load_more_playlists() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedPlaylists;

        // Simulate having loaded first page (50 playlists, 200 total)
        app.library_playlists = (0..50).map(|_| sample_playlist()).collect();
        app.library_playlists_total = 200;
        app.library_playlists_offset = 0;
        app.library_playlists_list_state.select(Some(45));

        // First call should trigger load and update offset
        let cmd = app.maybe_load_more_library();
        assert!(matches!(cmd, Cmd::Task(..)));
        assert_eq!(app.library_playlists_offset, 50);

        // Second call should NOT trigger (offset already at loaded)
        let cmd = app.maybe_load_more_library();
        assert!(matches!(cmd, Cmd::None));
    }

    #[test]
    fn library_empty_saved_tracks_selects_none() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedTracks;
        app.update(Msg::GotSavedTracks {
            tracks: vec![],
            total: 0,
        });
        assert!(app.library_tracks.is_empty());
        assert_eq!(app.library_tracks_list_state.selected(), None);
    }

    // Spectrum tests

    #[test]
    fn apply_spectrum_update_sets_target_values() {
        let mut app = test_app();
        let mut bands = vec![0.0_f32; NUM_SPECTRUM_BANDS];
        bands[0] = 0.8;
        bands[5] = 0.5;
        bands[31] = 1.0;

        app.apply_spectrum_update(&bands);

        assert!((app.spectrum_target[0] - 0.8).abs() < 0.001);
        assert!((app.spectrum_target[5] - 0.5).abs() < 0.001);
        assert!((app.spectrum_target[31] - 1.0).abs() < 0.001);
        // Untouched bands should be zero
        assert!(app.spectrum_target[1] == 0.0);
    }

    #[test]
    fn apply_spectrum_update_clamps_out_of_range() {
        let mut app = test_app();
        let mut bands = vec![0.0_f32; NUM_SPECTRUM_BANDS];
        bands[0] = 1.5; // over 1.0
        bands[1] = -0.3; // negative

        app.apply_spectrum_update(&bands);

        assert!((app.spectrum_target[0] - 1.0).abs() < 0.001);
        assert!(app.spectrum_target[1] == 0.0);
    }

    #[test]
    fn apply_spectrum_update_handles_fewer_bands() {
        let mut app = test_app();
        // Pre-fill targets with non-zero values
        for t in &mut app.spectrum_target {
            *t = 0.5;
        }

        // Send only 4 bands
        let bands: Vec<f32> = vec![0.1, 0.2, 0.3, 0.4];
        app.apply_spectrum_update(&bands);

        // First 4 should be updated
        assert!((app.spectrum_target[0] - 0.1).abs() < 0.001);
        assert!((app.spectrum_target[3] - 0.4).abs() < 0.001);
        // Remaining should be zeroed
        for t in &app.spectrum_target[4..] {
            assert!(*t == 0.0, "trailing band should be zero, got {t}");
        }
    }

    #[test]
    fn apply_spectrum_update_handles_more_bands() {
        let mut app = test_app();
        // Send more bands than we have slots
        let bands = vec![0.7_f32; NUM_SPECTRUM_BANDS + 10];
        app.apply_spectrum_update(&bands);

        // All our bands should be set (f32→f64 conversion has small error)
        for &t in &app.spectrum_target {
            assert!((t - 0.7).abs() < 0.001, "expected ~0.7, got {t}");
        }
    }

    #[test]
    fn spectrum_update_queued_not_immediate() {
        let mut app = test_app();
        let bands = vec![0.9_f32; NUM_SPECTRUM_BANDS];
        app.update(Msg::SpectrumUpdate(SpectrumData {
            bands: bands.clone(),
        }));

        // Target should NOT be updated yet — still in the delay queue
        for &t in &app.spectrum_target {
            assert!(t == 0.0, "target should still be zero, got {t}");
        }
        assert_eq!(app.spectrum_pending.len(), 1);
    }

    #[test]
    fn spectrum_pending_drained_after_compensation_delay() {
        let mut app = test_app();
        let bands = vec![0.9_f32; NUM_SPECTRUM_BANDS];

        // Insert a pending entry with a timestamp far enough in the past.
        let past = Instant::now() - SPECTRUM_LATENCY_COMPENSATION - Duration::from_millis(1);
        app.spectrum_pending.push_back((past, bands));

        app.drain_spectrum_pending();

        // Target should now be updated
        for &t in &app.spectrum_target {
            assert!((t - 0.9).abs() < 0.001, "expected ~0.9, got {t}");
        }
        assert!(app.spectrum_pending.is_empty());
    }

    #[test]
    fn spectrum_pending_keeps_unexpired_entries() {
        let mut app = test_app();

        // One expired, one fresh
        let past = Instant::now() - SPECTRUM_LATENCY_COMPENSATION - Duration::from_millis(1);
        app.spectrum_pending
            .push_back((past, vec![0.3; NUM_SPECTRUM_BANDS]));
        app.spectrum_pending
            .push_back((Instant::now(), vec![0.9; NUM_SPECTRUM_BANDS]));

        app.drain_spectrum_pending();

        // First entry drained and applied, second still pending
        assert_eq!(app.spectrum_pending.len(), 1);
        for &t in &app.spectrum_target {
            assert!((t - 0.3).abs() < 0.001, "expected ~0.3, got {t}");
        }
    }

    #[test]
    fn smooth_spectrum_instant_peak_capture() {
        let mut app = test_app();
        app.playback = Some(sample_play_state()); // must be playing
        // Set a target — displayed values start at zero
        for t in &mut app.spectrum_target {
            *t = 1.0;
        }

        // Single tick should snap to target (instant peak capture)
        app.smooth_spectrum();

        for &v in &app.spectrum {
            assert!(
                (v - 1.0).abs() < f64::EPSILON,
                "expected instant snap to 1.0, got {v}"
            );
        }
    }

    #[test]
    fn smooth_spectrum_decay_moves_toward_target() {
        let mut app = test_app();
        app.playback = Some(sample_play_state()); // must be playing
        // Start high
        for v in &mut app.spectrum {
            *v = 1.0;
        }
        // Target is lower
        for t in &mut app.spectrum_target {
            *t = 0.5;
        }

        app.smooth_spectrum();

        // Should have decayed toward 0.5
        for &v in &app.spectrum {
            assert!(v < 1.0, "band should have decayed");
            let expected = 1.0 + (0.5 - 1.0) * SPECTRUM_DECAY;
            assert!(
                (v - expected).abs() < 0.001,
                "expected ~{expected}, got {v}"
            );
        }
    }

    #[test]
    fn spectrum_decays_to_zero_when_no_updates() {
        let mut app = test_app();
        // Simulate prior spectrum activity
        for v in &mut app.spectrum {
            *v = 0.8;
        }
        // Targets are all zero (no data arriving)
        // spectrum_target is already all zeros from construction

        // Tick many times — should decay toward zero
        for _ in 0..200 {
            app.smooth_spectrum();
        }

        for &v in &app.spectrum {
            assert!(v == 0.0, "band should have decayed to zero, got {v}");
        }
    }

    #[test]
    fn spectrum_silence_decay_is_multiplicative() {
        let mut app = test_app();
        app.playback = Some(sample_play_state()); // playing — uses in-music decay
        for v in &mut app.spectrum {
            *v = 1.0;
        }
        // All targets zero — silence path during active playback
        // (e.g. a quiet moment in the song)

        app.smooth_spectrum();

        for &v in &app.spectrum {
            assert!(
                (v - SPECTRUM_SILENCE_DECAY).abs() < 0.001,
                "expected ~{SPECTRUM_SILENCE_DECAY}, got {v}"
            );
        }
    }

    #[test]
    fn spectrum_empty_bands_triggers_silence_decay() {
        let mut app = test_app();
        for v in &mut app.spectrum {
            *v = 0.5;
        }

        // Send empty bands (daemon has no audio)
        app.update(Msg::SpectrumUpdate(SpectrumData { bands: vec![] }));

        // All targets should be zero
        for &t in &app.spectrum_target {
            assert!(t == 0.0);
        }

        // Tick — should decay
        app.smooth_spectrum();
        for &v in &app.spectrum {
            assert!(v < 0.5, "should have decayed from 0.5, got {v}");
        }
    }

    #[test]
    fn spectrum_convergence_after_many_ticks() {
        let mut app = test_app();
        app.playback = Some(sample_play_state()); // must be playing
        for t in &mut app.spectrum_target {
            *t = 0.75;
        }

        // Run enough ticks for convergence
        for _ in 0..100 {
            app.smooth_spectrum();
        }

        for &v in &app.spectrum {
            assert!(
                (v - 0.75).abs() < 0.01,
                "should have converged to 0.75, got {v}"
            );
        }
    }

    #[test]
    fn spectrum_decays_when_paused() {
        let mut app = test_app();
        let mut state = sample_play_state();
        state.status = PlaybackStatus::Paused;
        app.playback = Some(state);
        // Simulate active spectrum from before pause
        for v in &mut app.spectrum {
            *v = 0.8;
        }
        for t in &mut app.spectrum_target {
            *t = 0.7;
        }

        // First tick uses slower pause decay, not the faster in-music decay
        app.smooth_spectrum();
        for &v in &app.spectrum {
            assert!(
                (v - 0.8 * SPECTRUM_PAUSE_DECAY).abs() < 0.001,
                "expected pause decay rate (~{}), got {v}",
                0.8 * SPECTRUM_PAUSE_DECAY,
            );
        }

        // After enough ticks, should fully decay to zero
        for _ in 0..500 {
            app.smooth_spectrum();
        }

        for &v in &app.spectrum {
            assert!(
                v == 0.0,
                "band should have decayed to zero when paused, got {v}"
            );
        }
    }

    // Theme picker tests

    #[test]
    fn open_theme_picker_records_original_and_selects_current() {
        let mut app = test_app();
        // Start with Nord.
        app.apply_theme(theme::ThemeName::Nord);
        assert_eq!(app.theme_name, theme::ThemeName::Nord);

        app.update(Msg::OpenThemePicker);
        assert!(app.show_theme_picker);
        assert_eq!(app.theme_picker_original, theme::ThemeName::Nord);
        // Nord is at index 2 in ALL.
        assert_eq!(app.theme_picker_selected, 2);
    }

    #[test]
    fn close_theme_picker_confirm_keeps_preview() {
        let mut app = test_app();
        app.update(Msg::OpenThemePicker);

        // Simulate navigating to Catppuccin Mocha (index 1).
        app.theme_picker_selected = 1;
        app.apply_theme(theme::ThemeName::CatppuccinMocha);

        app.update(Msg::CloseThemePicker { confirm: true });
        assert!(!app.show_theme_picker);
        assert_eq!(app.theme_name, theme::ThemeName::CatppuccinMocha);
    }

    #[test]
    fn close_theme_picker_cancel_reverts() {
        let mut app = test_app();
        // Start on Spotify.
        assert_eq!(app.theme_name, theme::ThemeName::Spotify);

        app.update(Msg::OpenThemePicker);

        // Preview Nord.
        app.theme_picker_selected = 2;
        app.apply_theme(theme::ThemeName::Nord);
        assert_eq!(app.theme_name, theme::ThemeName::Nord);

        // Cancel — should revert.
        app.update(Msg::CloseThemePicker { confirm: false });
        assert!(!app.show_theme_picker);
        assert_eq!(app.theme_name, theme::ThemeName::Spotify);
    }

    #[test]
    fn theme_picker_recomputes_spectrum_colors_on_preview() {
        let mut app = test_app();
        let original_colors = app.spectrum_colors.clone();

        app.update(Msg::OpenThemePicker);
        // Preview a different theme.
        app.apply_theme(theme::ThemeName::Nord);

        // Spectrum colors should change because Nord has different spectrum_low/high.
        assert_ne!(
            app.spectrum_colors, original_colors,
            "spectrum colors should change with theme"
        );
    }
}
