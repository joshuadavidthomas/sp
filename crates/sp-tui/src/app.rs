mod input;
mod library;
mod search;
mod spectrum;
mod update;
mod views;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

use ftui::Cmd;
use ftui::Frame;
use ftui::Model;
use ftui::runtime::subscription::Subscription;
use ftui::widgets::input::TextInput;
use ftui::widgets::list::ListState;
use ftui::widgets::table::TableState;
use ftui_extras::canvas::Mode;
use ftui_extras::canvas::Painter;
use sp_core::Album;
use sp_core::AlbumId;
use sp_core::DeviceInfo;
use sp_core::PlayState;
use sp_core::RepeatMode;
use sp_core::SearchResults;
use sp_core::Track;
use sp_core::TrackId;
use sp_core::Volume;

use crate::bridge::DaemonBridge;
use crate::msg::Msg;
use crate::subscription::DaemonEventSub;
use crate::theme;
use crate::widgets::album_art::AlbumArt;
use crate::widgets::album_art::ArtRenderer;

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
        album_id: sp_core::AlbumId,
        album_name: String,
    },
    /// An artist's discography.
    ArtistAlbums {
        artist_id: sp_core::ArtistId,
        artist_name: String,
    },
    /// A playlist's track listing.
    PlaylistTracks {
        playlist_id: sp_core::PlaylistId,
        playlist_name: String,
    },
}

/// An entry in the library breadcrumb trail for back-navigation.
#[derive(Debug, Clone)]
struct LibraryBreadcrumb {
    view: LibraryView,
    selected: Option<usize>,
}

/// An entry in the flattened search result list.
///
/// Each variant stores structured fields for per-column styled rendering
/// rather than a pre-formatted display string.
#[derive(Debug, Clone)]
enum SearchEntry {
    Header(String),
    Track {
        track_id: TrackId,
        name: String,
        artists: String,
        album_name: String,
        duration: String,
    },
    Album {
        name: String,
        artists: String,
    },
    Artist {
        name: String,
    },
    Playlist {
        name: String,
        owner: String,
    },
}

impl SearchEntry {
    fn is_header(&self) -> bool {
        matches!(self, Self::Header(_))
    }
}

/// Cached debug telemetry — snapshotted once per tick.
#[derive(Debug, Clone, Copy)]
struct DebugStats {
    fps: u32,
    frame_count: u32,
    window_start: Instant,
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
    fn tick(&mut self) {
        let now = Instant::now();
        self.frame_count += 1;

        if now.duration_since(self.window_start) >= Duration::from_secs(1) {
            self.fps = self.frame_count;
            self.frame_count = 0;
            self.window_start = now;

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
/// Number of frequency bands for the spectrum visualizer.
const NUM_SPECTRUM_BANDS: usize = 32;

/// Application state for the TUI.
#[allow(clippy::struct_excessive_bools)]
pub struct TuiApp {
    playback: Option<PlayState>,
    view: ActiveView,
    error: Option<String>,
    bridge: DaemonBridge,
    config_dir: Option<PathBuf>,
    theme_name: theme::ThemeName,
    theme: theme::Theme,
    search_input: TextInput,
    search_focused: bool,
    search_results: SearchResults,
    search_entries: Vec<SearchEntry>,
    search_list_state: ListState,
    devices: Vec<DeviceInfo>,
    device_list_state: ListState,
    queue_tracks: Vec<Track>,
    queue_table_state: TableState,
    library_view: LibraryView,
    library_breadcrumb: Vec<LibraryBreadcrumb>,
    library_tracks: Vec<Track>,
    library_tracks_total: u32,
    library_tracks_offset: u32,
    library_tracks_table_state: TableState,
    library_albums: Vec<Album>,
    library_albums_total: u32,
    library_albums_offset: u32,
    library_albums_list_state: ListState,
    library_playlists: Vec<sp_core::Playlist>,
    library_playlists_total: u32,
    library_playlists_offset: u32,
    library_playlists_list_state: ListState,
    state_received_at: Option<Instant>,
    tick: u64,
    spectrum: Vec<f64>,
    spectrum_target: Vec<f64>,
    spectrum_pending: VecDeque<(Instant, Vec<f32>)>,
    spectrum_colors: Vec<ftui::PackedRgba>,
    spectrum_painter: RefCell<Painter>,
    art_renderer: ArtRenderer,
    current_art: Option<AlbumArt>,
    art_album_id: Option<AlbumId>,
    search_generation: u64,
    last_searched_query: String,
    show_debug: bool,
    debug_stats: DebugStats,
    show_theme_picker: bool,
    theme_picker_selected: usize,
    theme_picker_original: theme::ThemeName,
    /// Immersive mode — full-screen art background on now-playing.
    immersive: bool,
}

impl TuiApp {
    /// Create a new TUI app connected to the daemon at `socket_path`.
    #[must_use]
    pub fn new(
        socket_path: PathBuf,
        handle: tokio::runtime::Handle,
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
            queue_table_state: TableState::default(),
            library_view: LibraryView::SavedTracks,
            library_breadcrumb: Vec::new(),
            library_tracks: Vec::new(),
            library_tracks_total: 0,
            library_tracks_offset: 0,
            library_tracks_table_state: TableState::default(),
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
            #[allow(clippy::cast_precision_loss)]
            spectrum_colors: (0..NUM_SPECTRUM_BANDS)
                .map(|i| theme.spectrum_color(i as f64 / NUM_SPECTRUM_BANDS as f64))
                .collect(),
            spectrum_painter: RefCell::new(Painter::new(0, 0, Mode::Braille)),
            art_renderer: ArtRenderer::new(),
            current_art: None,
            art_album_id: None,
            search_generation: 0,
            last_searched_query: String::new(),
            show_debug: false,
            debug_stats: DebugStats::default(),
            show_theme_picker: false,
            theme_picker_selected: 0,
            theme_picker_original: theme_name,
            immersive: false,
        }
    }

    fn apply_state(&mut self, state: PlayState) -> Cmd<Msg> {
        // Check if the album changed — triggers art fetch
        let new_album_id = state.track.as_ref().map(|t| t.album.id.clone());
        let album_changed = new_album_id != self.art_album_id;

        let cmd = if album_changed {
            if let Some(ref track) = state.track {
                let images = track.album.images.clone();
                let album_id = track.album.id.clone();
                self.art_album_id = Some(album_id.clone());
                self.current_art = None; // Clear stale art while fetching
                let cache_dir = crate::widgets::album_art::cache::cache_dir();
                DaemonBridge::cmd_fetch_album_art(album_id, images, cache_dir)
            } else {
                self.art_album_id = None;
                self.current_art = None;
                Cmd::none()
            }
        } else {
            Cmd::none()
        };

        self.playback = Some(state);
        self.state_received_at = Some(Instant::now());
        self.error = None;
        cmd
    }

    /// The track ID of the currently playing track, if any.
    fn playing_track_id(&self) -> Option<&TrackId> {
        self.playback
            .as_ref()
            .and_then(|s| s.track.as_ref())
            .map(|t| &t.id)
    }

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
        self.render(frame);
    }

    fn subscriptions(&self) -> Vec<Box<dyn Subscription<Msg>>> {
        vec![Box::new(DaemonEventSub::new(self.bridge.clone()))]
    }
}

/// Compute the next selection index with wrap-around.
///
/// Returns `None` for empty lists, otherwise wraps forward/backward.
fn next_selection(current: Option<usize>, len: usize, direction: i32) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let cur = current.unwrap_or(0);
    let next = if direction > 0 {
        if cur + 1 >= len { 0 } else { cur + 1 }
    } else if cur == 0 {
        len - 1
    } else {
        cur - 1
    };
    Some(next)
}

fn move_list_selection(state: &mut ListState, len: usize, direction: i32) {
    state.select(next_selection(state.selected(), len, direction));
}

fn move_table_selection(state: &mut TableState, len: usize, direction: i32) {
    state.select(next_selection(state.selected, len, direction));
}

fn usize_to_u32(val: usize) -> u32 {
    u32::try_from(val).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use sp_core::AlbumId;
    use sp_core::Artist;
    use sp_core::ArtistId;
    use sp_core::PlaybackStatus;
    use sp_core::Playlist;
    use sp_core::PlaylistId;
    use sp_core::ShuffleState;
    use sp_core::SpectrumData;

    use super::*;
    use crate::app::spectrum::SPECTRUM_LATENCY_COMPENSATION;
    use crate::app::spectrum::SPECTRUM_PAUSE_DECAY;
    use crate::app::spectrum::SPECTRUM_SILENCE_DECAY;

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
        app.update(Msg::TogglePlayPause);
        assert_eq!(
            app.playback.as_ref().unwrap().status,
            PlaybackStatus::Playing,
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
        app.playback = Some(sample_play_state());
        app.update(Msg::VolumeUp);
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
        assert_eq!(app.search_entries.len(), 8);
        assert_eq!(app.search_list_state.selected(), Some(1));
    }

    #[test]
    fn search_selection_skips_headers() {
        let mut app = test_app();
        app.view = ActiveView::Search;
        app.update(Msg::SearchResults(sample_search_results()));
        assert_eq!(app.search_list_state.selected(), Some(1));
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
        app.search_list_state.select(Some(2));
        app.update(Msg::SelectNext);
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
        app.search_list_state.select(Some(1));
        app.update(Msg::SelectPrev);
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
        assert!(matches!(cmd, Cmd::Task(..)));
    }

    #[test]
    fn got_queue_populates_tracks() {
        let mut app = test_app();
        app.view = ActiveView::Queue;
        let tracks = vec![sample_track(), sample_track()];
        app.update(Msg::GotQueue(tracks));
        assert_eq!(app.queue_tracks.len(), 2);
        assert_eq!(app.queue_table_state.selected, Some(0));
    }

    #[test]
    fn got_queue_empty_selects_none() {
        let mut app = test_app();
        app.view = ActiveView::Queue;
        app.update(Msg::GotQueue(vec![]));
        assert!(app.queue_tracks.is_empty());
        assert_eq!(app.queue_table_state.selected, None);
    }

    #[test]
    fn queue_selection_navigates() {
        let mut app = test_app();
        app.view = ActiveView::Queue;
        app.queue_tracks = vec![sample_track(), sample_track(), sample_track()];
        app.queue_table_state.select(Some(0));

        app.update(Msg::SelectNext);
        assert_eq!(app.queue_table_state.selected, Some(1));

        app.update(Msg::SelectNext);
        assert_eq!(app.queue_table_state.selected, Some(2));

        app.update(Msg::SelectNext);
        assert_eq!(app.queue_table_state.selected, Some(0));
    }

    #[test]
    fn queue_selection_navigates_up() {
        let mut app = test_app();
        app.view = ActiveView::Queue;
        app.queue_tracks = vec![sample_track(), sample_track(), sample_track()];
        app.queue_table_state.select(Some(0));

        app.update(Msg::SelectPrev);
        assert_eq!(app.queue_table_state.selected, Some(2));

        app.update(Msg::SelectPrev);
        assert_eq!(app.queue_table_state.selected, Some(1));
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
        assert_eq!(app.library_tracks_table_state.selected, Some(0));
    }

    #[test]
    fn got_saved_tracks_appends_on_pagination() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedTracks;

        app.update(Msg::GotSavedTracks {
            tracks: vec![sample_track()],
            total: 2,
        });
        assert_eq!(app.library_tracks.len(), 1);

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
        assert_eq!(app.library_tracks_table_state.selected, Some(0));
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
        app.library_tracks_table_state.select(Some(0));

        app.update(Msg::SelectNext);
        assert_eq!(app.library_tracks_table_state.selected, Some(1));

        app.update(Msg::SelectNext);
        assert_eq!(app.library_tracks_table_state.selected, Some(2));

        app.update(Msg::SelectNext);
        assert_eq!(app.library_tracks_table_state.selected, Some(0));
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

        app.update(Msg::LibraryOpenAlbum {
            album_id: AlbumId::new("al1".to_string()),
            album_name: "Test Album".to_string(),
        });
        assert!(matches!(app.library_view, LibraryView::AlbumTracks { .. }));
        assert_eq!(app.library_breadcrumb.len(), 1);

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

        app.library_tracks = (0..50).map(|_| sample_track()).collect();
        app.library_tracks_total = 200;
        app.library_tracks_offset = 0;
        app.library_tracks_table_state.select(Some(45));

        let cmd = app.maybe_load_more_library();
        assert!(matches!(cmd, Cmd::Task(..)));
        assert_eq!(app.library_tracks_offset, 50);

        let cmd = app.maybe_load_more_library();
        assert!(matches!(cmd, Cmd::None));
    }

    #[test]
    fn reopen_library_resets_offset() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedTracks;
        app.library_tracks_offset = 50;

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

        app.update(Msg::GotSavedPlaylists {
            playlists: vec![sample_playlist()],
            total: 2,
        });
        assert_eq!(app.library_playlists.len(), 1);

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
        assert_eq!(app.library_tracks_table_state.selected, Some(0));
    }

    #[test]
    fn playlist_breadcrumb_navigation() {
        let mut app = test_app();
        app.view = ActiveView::Library;
        app.library_view = LibraryView::SavedPlaylists;
        app.library_playlists = vec![sample_playlist()];
        app.library_playlists_list_state.select(Some(0));

        app.update(Msg::LibraryOpenPlaylist {
            playlist_id: PlaylistId::new("pl1".to_string()),
            playlist_name: "Test Playlist".to_string(),
        });
        assert!(matches!(
            app.library_view,
            LibraryView::PlaylistTracks { .. }
        ));
        assert_eq!(app.library_breadcrumb.len(), 1);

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

        app.library_playlists = (0..50).map(|_| sample_playlist()).collect();
        app.library_playlists_total = 200;
        app.library_playlists_offset = 0;
        app.library_playlists_list_state.select(Some(45));

        let cmd = app.maybe_load_more_library();
        assert!(matches!(cmd, Cmd::Task(..)));
        assert_eq!(app.library_playlists_offset, 50);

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
        assert_eq!(app.library_tracks_table_state.selected, None);
    }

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
        assert!(app.spectrum_target[1] == 0.0);
    }

    #[test]
    fn apply_spectrum_update_clamps_out_of_range() {
        let mut app = test_app();
        let mut bands = vec![0.0_f32; NUM_SPECTRUM_BANDS];
        bands[0] = 1.5;
        bands[1] = -0.3;

        app.apply_spectrum_update(&bands);

        assert!((app.spectrum_target[0] - 1.0).abs() < 0.001);
        assert!(app.spectrum_target[1] == 0.0);
    }

    #[test]
    fn apply_spectrum_update_handles_fewer_bands() {
        let mut app = test_app();
        for t in &mut app.spectrum_target {
            *t = 0.5;
        }

        let bands: Vec<f32> = vec![0.1, 0.2, 0.3, 0.4];
        app.apply_spectrum_update(&bands);

        assert!((app.spectrum_target[0] - 0.1).abs() < 0.001);
        assert!((app.spectrum_target[3] - 0.4).abs() < 0.001);
        for t in &app.spectrum_target[4..] {
            assert!(*t == 0.0, "trailing band should be zero, got {t}");
        }
    }

    #[test]
    fn apply_spectrum_update_handles_more_bands() {
        let mut app = test_app();
        let bands = vec![0.7_f32; NUM_SPECTRUM_BANDS + 10];
        app.apply_spectrum_update(&bands);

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

        for &t in &app.spectrum_target {
            assert!(t == 0.0, "target should still be zero, got {t}");
        }
        assert_eq!(app.spectrum_pending.len(), 1);
    }

    #[test]
    fn spectrum_pending_drained_after_compensation_delay() {
        let mut app = test_app();
        let bands = vec![0.9_f32; NUM_SPECTRUM_BANDS];

        let past = Instant::now() - SPECTRUM_LATENCY_COMPENSATION - Duration::from_millis(1);
        app.spectrum_pending.push_back((past, bands));

        app.drain_spectrum_pending();

        for &t in &app.spectrum_target {
            assert!((t - 0.9).abs() < 0.001, "expected ~0.9, got {t}");
        }
        assert!(app.spectrum_pending.is_empty());
    }

    #[test]
    fn spectrum_pending_keeps_unexpired_entries() {
        let mut app = test_app();

        let past = Instant::now() - SPECTRUM_LATENCY_COMPENSATION - Duration::from_millis(1);
        app.spectrum_pending
            .push_back((past, vec![0.3; NUM_SPECTRUM_BANDS]));
        app.spectrum_pending
            .push_back((Instant::now(), vec![0.9; NUM_SPECTRUM_BANDS]));

        app.drain_spectrum_pending();

        assert_eq!(app.spectrum_pending.len(), 1);
        for &t in &app.spectrum_target {
            assert!((t - 0.3).abs() < 0.001, "expected ~0.3, got {t}");
        }
    }

    #[test]
    fn smooth_spectrum_instant_peak_capture() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());
        for t in &mut app.spectrum_target {
            *t = 1.0;
        }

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
        app.playback = Some(sample_play_state());
        for v in &mut app.spectrum {
            *v = 1.0;
        }
        for t in &mut app.spectrum_target {
            *t = 0.5;
        }

        app.smooth_spectrum();

        for &v in &app.spectrum {
            assert!(v < 1.0, "band should have decayed");
            let expected = 1.0 + (0.5 - 1.0) * spectrum::SPECTRUM_DECAY;
            assert!(
                (v - expected).abs() < 0.001,
                "expected ~{expected}, got {v}"
            );
        }
    }

    #[test]
    fn spectrum_decays_to_zero_when_no_updates() {
        let mut app = test_app();
        for v in &mut app.spectrum {
            *v = 0.8;
        }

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
        app.playback = Some(sample_play_state());
        for v in &mut app.spectrum {
            *v = 1.0;
        }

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

        app.update(Msg::SpectrumUpdate(SpectrumData { bands: vec![] }));

        for &t in &app.spectrum_target {
            assert!(t == 0.0);
        }

        app.smooth_spectrum();
        for &v in &app.spectrum {
            assert!(v < 0.5, "should have decayed from 0.5, got {v}");
        }
    }

    #[test]
    fn spectrum_convergence_after_many_ticks() {
        let mut app = test_app();
        app.playback = Some(sample_play_state());
        for t in &mut app.spectrum_target {
            *t = 0.75;
        }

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
        for v in &mut app.spectrum {
            *v = 0.8;
        }
        for t in &mut app.spectrum_target {
            *t = 0.7;
        }

        app.smooth_spectrum();
        for &v in &app.spectrum {
            assert!(
                (v - 0.8 * SPECTRUM_PAUSE_DECAY).abs() < 0.001,
                "expected pause decay rate (~{}), got {v}",
                0.8 * SPECTRUM_PAUSE_DECAY,
            );
        }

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

    #[test]
    fn open_theme_picker_records_original_and_selects_current() {
        let mut app = test_app();
        app.apply_theme(theme::ThemeName::Nord);
        assert_eq!(app.theme_name, theme::ThemeName::Nord);

        app.update(Msg::OpenThemePicker);
        assert!(app.show_theme_picker);
        assert_eq!(app.theme_picker_original, theme::ThemeName::Nord);
        assert_eq!(app.theme_picker_selected, 2);
    }

    #[test]
    fn close_theme_picker_confirm_keeps_preview() {
        let mut app = test_app();
        app.update(Msg::OpenThemePicker);

        app.theme_picker_selected = 1;
        app.apply_theme(theme::ThemeName::CatppuccinMocha);

        app.update(Msg::CloseThemePicker { confirm: true });
        assert!(!app.show_theme_picker);
        assert_eq!(app.theme_name, theme::ThemeName::CatppuccinMocha);
    }

    #[test]
    fn close_theme_picker_cancel_reverts() {
        let mut app = test_app();
        assert_eq!(app.theme_name, theme::ThemeName::Spotify);

        app.update(Msg::OpenThemePicker);

        app.theme_picker_selected = 2;
        app.apply_theme(theme::ThemeName::Nord);
        assert_eq!(app.theme_name, theme::ThemeName::Nord);

        app.update(Msg::CloseThemePicker { confirm: false });
        assert!(!app.show_theme_picker);
        assert_eq!(app.theme_name, theme::ThemeName::Spotify);
    }

    #[test]
    fn theme_picker_recomputes_spectrum_colors_on_preview() {
        let mut app = test_app();
        let original_colors = app.spectrum_colors.clone();

        app.update(Msg::OpenThemePicker);
        app.apply_theme(theme::ThemeName::Nord);

        assert_ne!(
            app.spectrum_colors, original_colors,
            "spectrum colors should change with theme"
        );
    }
}
