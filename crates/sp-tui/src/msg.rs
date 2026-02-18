use sp_core::Album;
use sp_core::AlbumId;
use sp_core::ArtistId;
use sp_core::DeviceInfo;
use sp_core::PlayState;
use sp_core::Playlist;
use sp_core::PlaylistId;
use sp_core::SearchResults;
use sp_core::SpectrumData;
use sp_core::Track;

use crate::widgets::album_art::AlbumArt;

/// All messages that drive TUI state transitions.
///
/// Each variant represents a discrete event — terminal input, daemon
/// notification, or async command result. The ftui runtime converts raw
/// terminal events via [`From<ftui::Event>`] into [`RawEvent`](Msg::RawEvent),
/// which [`TuiApp::update`](crate::app::TuiApp) then interprets based on
/// the current view and focus state.
#[derive(Debug)]
pub enum Msg {
    // User actions (dispatched from RawEvent in update)
    /// Quit the TUI (daemon keeps running).
    Quit,
    /// Toggle play / pause.
    TogglePlayPause,
    /// Skip to next track.
    NextTrack,
    /// Go to previous track.
    PrevTrack,
    /// Increase volume.
    VolumeUp,
    /// Decrease volume.
    VolumeDown,
    /// Toggle shuffle on/off.
    ToggleShuffle,
    /// Cycle repeat mode (off → context → track → off).
    CycleRepeat,
    /// Cycle to the next built-in theme.
    CycleTheme,
    /// Open the theme picker overlay.
    OpenThemePicker,
    /// Close the theme picker, confirming or reverting.
    CloseThemePicker {
        /// If true, keep the previewed theme. If false, revert.
        confirm: bool,
    },

    // Daemon events (from subscription)
    /// Playback state changed (pushed by daemon).
    StateChanged(Box<PlayState>),
    /// Real-time frequency spectrum snapshot from audio analysis.
    SpectrumUpdate(SpectrumData),
    /// Daemon is shutting down.
    DaemonShutdown,

    // Command results (from async tasks)
    /// Received fresh playback state.
    GotState(Box<PlayState>),
    /// A fire-and-forget command succeeded.
    CommandOk,
    /// A command failed.
    CommandFailed(String),

    // View navigation and data
    /// Search results received from daemon.
    SearchResults(SearchResults),
    /// Move selection down in a list.
    SelectNext,
    /// Move selection up in a list.
    SelectPrev,
    /// Jump to the first item in a list.
    SelectFirst,
    /// Jump to the last item in a list.
    SelectLast,
    /// Activate the selected item (play track, etc.).
    Select,
    /// Open search (focus the search input).
    OpenSearch,
    /// Open device picker.
    OpenDevices,
    /// Open queue view.
    OpenQueue,
    /// Device list received from daemon.
    GotDevices(Vec<DeviceInfo>),
    /// Queue received from daemon.
    GotQueue(Vec<Track>),
    /// Switch to the now-playing view.
    GoNowPlaying,
    /// Open library view.
    OpenLibrary,
    /// Switch library sub-view to saved tracks.
    LibrarySavedTracks,
    /// Switch library sub-view to saved albums.
    LibrarySavedAlbums,
    /// Drill into an album's track listing.
    LibraryOpenAlbum {
        album_id: AlbumId,
        album_name: String,
    },
    /// Drill into an artist's discography.
    LibraryOpenArtist {
        artist_id: ArtistId,
        artist_name: String,
    },
    /// Navigate back in the library breadcrumb.
    LibraryBack,
    /// Switch library sub-view to saved playlists.
    LibrarySavedPlaylists,
    /// Drill into a playlist's track listing.
    LibraryOpenPlaylist {
        playlist_id: PlaylistId,
        playlist_name: String,
    },
    /// Received saved tracks from daemon.
    GotSavedTracks { tracks: Vec<Track>, total: u32 },
    /// Received saved albums from daemon.
    GotSavedAlbums { albums: Vec<Album>, total: u32 },
    /// Received an album's tracks from daemon.
    GotAlbumTracks(Vec<Track>),
    /// Received an artist's albums from daemon.
    GotArtistAlbums(Vec<Album>),
    /// Received saved playlists from daemon.
    GotSavedPlaylists {
        playlists: Vec<Playlist>,
        total: u32,
    },
    /// Received a playlist's tracks from daemon.
    GotPlaylistTracks(Vec<Track>),

    /// Album art fetched and decoded for the given album.
    AlbumArtLoaded {
        album_id: AlbumId,
        art: Box<AlbumArt>,
    },

    // Raw terminal event — dispatched by update() based on context.
    /// A terminal event not yet interpreted as an app action.
    RawEvent(ftui::Event),

    // Internal
    /// A debounced search timer fired. Only acted on if the generation
    /// still matches the current `search_generation`.
    DebouncedSearch { generation: u64, query: String },
    /// Toggle immersive mode (full-screen art background).
    ToggleImmersive,
    /// Toggle the debug overlay.
    ToggleDebug,
    /// Periodic tick for progress bar animation.
    Tick,
    /// Terminal resized.
    Resized,
}

/// Only Tick and Resize are mapped here. All key events become
/// [`Msg::RawEvent`] so that `update()` can interpret them based on
/// the current view and focus state (e.g., search input vs. normal mode).
impl From<ftui::Event> for Msg {
    fn from(event: ftui::Event) -> Self {
        match event {
            ftui::Event::Tick => Self::Tick,
            ftui::Event::Resize { .. } => Self::Resized,
            other => Self::RawEvent(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use ftui::Event;
    use ftui::KeyCode;
    use ftui::KeyEvent;
    use ftui::Modifiers;

    use super::*;

    fn key(c: char) -> Event {
        Event::Key(KeyEvent {
            code: KeyCode::Char(c),
            modifiers: Modifiers::empty(),
            kind: ftui::core::event::KeyEventKind::Press,
        })
    }

    #[test]
    fn tick_maps_to_tick() {
        assert!(matches!(Msg::from(Event::Tick), Msg::Tick));
    }

    #[test]
    fn resize_maps_to_resized() {
        let msg = Msg::from(Event::Resize {
            width: 80,
            height: 24,
        });
        assert!(matches!(msg, Msg::Resized));
    }

    #[test]
    fn key_events_become_raw() {
        assert!(matches!(Msg::from(key('q')), Msg::RawEvent(_)));
        assert!(matches!(Msg::from(key('s')), Msg::RawEvent(_)));
        assert!(matches!(Msg::from(key('/')), Msg::RawEvent(_)));
    }
}
