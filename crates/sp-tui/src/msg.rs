use sp_core::PlayState;
use sp_core::Track;

/// All messages that drive TUI state transitions.
///
/// Each variant represents a discrete event — terminal input, daemon
/// notification, or async command result. The ftui runtime converts raw
/// terminal events via [`From<ftui::Event>`], then feeds every `Msg`
/// through [`TuiApp::update`](crate::app::TuiApp).
#[derive(Debug)]
pub enum Msg {
    // User actions (mapped from key events)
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

    // Daemon events (from subscription, Phase 3.3)
    /// Playback state changed (pushed by daemon).
    StateChanged(Box<PlayState>),
    /// Daemon is shutting down.
    DaemonShutdown,

    // Command results (from async tasks, Phase 3.2)
    /// Received fresh playback state.
    GotState(Box<PlayState>),
    /// A fire-and-forget command (play/pause/next/prev) succeeded.
    CommandOk,
    /// A command failed.
    CommandFailed(String),

    // Search
    /// Search results received from daemon.
    SearchResults(Vec<Track>),
    /// Move selection down in a list.
    SelectNext,
    /// Move selection up in a list.
    SelectPrev,
    /// Activate the selected item (play track, etc.).
    Select,
    /// Open search (focus the search input).
    OpenSearch,
    /// Switch to the now-playing view.
    GoNowPlaying,
    /// Raw terminal event forwarded to text input.
    RawEvent(ftui::Event),

    // Internal
    /// Periodic tick for progress bar animation.
    Tick,
    /// Terminal resized.
    Resized { width: u16, height: u16 },
    /// Unhandled terminal event (ignored).
    Ignored,
}

impl From<ftui::Event> for Msg {
    fn from(event: ftui::Event) -> Self {
        match event {
            ftui::Event::Key(k) if k.code == ftui::KeyCode::Escape => Self::GoNowPlaying,
            ftui::Event::Key(k) if k.is_char('/') => Self::OpenSearch,
            ftui::Event::Key(k) if k.is_char('q') => Self::Quit,
            ftui::Event::Key(k) if k.is_char(' ') => Self::TogglePlayPause,
            ftui::Event::Key(k) if k.is_char('n') => Self::NextTrack,
            ftui::Event::Key(k) if k.is_char('p') => Self::PrevTrack,
            ftui::Event::Key(k) if k.is_char('+') || k.is_char('=') => Self::VolumeUp,
            ftui::Event::Key(k) if k.is_char('-') => Self::VolumeDown,
            ftui::Event::Key(k) if k.is_char('s') => Self::ToggleShuffle,
            ftui::Event::Key(k) if k.is_char('r') => Self::CycleRepeat,
            ftui::Event::Key(k) if k.is_char('j') || k.code == ftui::KeyCode::Down => {
                Self::SelectNext
            }
            ftui::Event::Key(k) if k.is_char('k') || k.code == ftui::KeyCode::Up => {
                Self::SelectPrev
            }
            ftui::Event::Key(k)
                if k.code == ftui::KeyCode::Enter && k.modifiers == ftui::Modifiers::empty() =>
            {
                Self::Select
            }
            ftui::Event::Tick => Self::Tick,
            ftui::Event::Resize { width, height } => Self::Resized { width, height },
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
    fn quit_on_q() {
        assert!(matches!(Msg::from(key('q')), Msg::Quit));
    }

    #[test]
    fn space_toggles_play_pause() {
        assert!(matches!(Msg::from(key(' ')), Msg::TogglePlayPause));
    }

    #[test]
    fn n_next_p_prev() {
        assert!(matches!(Msg::from(key('n')), Msg::NextTrack));
        assert!(matches!(Msg::from(key('p')), Msg::PrevTrack));
    }

    #[test]
    fn volume_keys() {
        assert!(matches!(Msg::from(key('+')), Msg::VolumeUp));
        assert!(matches!(Msg::from(key('=')), Msg::VolumeUp));
        assert!(matches!(Msg::from(key('-')), Msg::VolumeDown));
    }

    #[test]
    fn shuffle_and_repeat() {
        assert!(matches!(Msg::from(key('s')), Msg::ToggleShuffle));
        assert!(matches!(Msg::from(key('r')), Msg::CycleRepeat));
    }

    #[test]
    fn tick_maps_to_tick() {
        assert!(matches!(Msg::from(Event::Tick), Msg::Tick));
    }

    #[test]
    fn resize_carries_dimensions() {
        let msg = Msg::from(Event::Resize {
            width: 80,
            height: 24,
        });
        assert!(matches!(
            msg,
            Msg::Resized {
                width: 80,
                height: 24
            }
        ));
    }

    #[test]
    fn slash_opens_search() {
        assert!(matches!(Msg::from(key('/')), Msg::OpenSearch));
    }

    #[test]
    fn j_k_navigate() {
        assert!(matches!(Msg::from(key('j')), Msg::SelectNext));
        assert!(matches!(Msg::from(key('k')), Msg::SelectPrev));
    }

    #[test]
    fn enter_selects() {
        let event = Event::Key(KeyEvent {
            code: KeyCode::Enter,
            modifiers: Modifiers::empty(),
            kind: ftui::core::event::KeyEventKind::Press,
        });
        assert!(matches!(Msg::from(event), Msg::Select));
    }

    #[test]
    fn esc_goes_to_now_playing() {
        let event = Event::Key(KeyEvent {
            code: KeyCode::Escape,
            modifiers: Modifiers::empty(),
            kind: ftui::core::event::KeyEventKind::Press,
        });
        assert!(matches!(Msg::from(event), Msg::GoNowPlaying));
    }

    #[test]
    fn unknown_key_is_raw_event() {
        assert!(matches!(Msg::from(key('z')), Msg::RawEvent(_)));
    }
}
