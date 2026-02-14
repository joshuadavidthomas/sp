use sp_core::PlayState;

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
            ftui::Event::Key(k) if k.is_char('q') => Self::Quit,
            ftui::Event::Key(k) if k.is_char(' ') => Self::TogglePlayPause,
            ftui::Event::Key(k) if k.is_char('n') => Self::NextTrack,
            ftui::Event::Key(k) if k.is_char('p') => Self::PrevTrack,
            ftui::Event::Key(k) if k.is_char('+') || k.is_char('=') => Self::VolumeUp,
            ftui::Event::Key(k) if k.is_char('-') => Self::VolumeDown,
            ftui::Event::Key(k) if k.is_char('s') => Self::ToggleShuffle,
            ftui::Event::Key(k) if k.is_char('r') => Self::CycleRepeat,
            ftui::Event::Tick => Self::Tick,
            ftui::Event::Resize { width, height } => Self::Resized { width, height },
            _ => Self::Ignored,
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
    fn unknown_key_is_ignored() {
        assert!(matches!(Msg::from(key('z')), Msg::Ignored));
    }
}
