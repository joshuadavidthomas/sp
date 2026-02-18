//! Event dispatch — translates raw terminal events into [`Msg`] actions.
//!
//! The dispatch layer interprets keyboard events based on the current
//! focus state (search input focused, theme picker open, or normal mode)
//! and delegates to the appropriate handler.

use ftui::Cmd;
use ftui::Event;
use ftui::KeyCode;
use ftui::Modifiers;

use super::TuiApp;
use crate::msg::Msg;

impl TuiApp {
    /// Interpret a raw terminal event based on current view and focus state.
    pub(super) fn dispatch_event(&mut self, event: &Event) -> Cmd<Msg> {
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
            Event::Key(k) if k.is_char('i') && self.view == super::ActiveView::NowPlaying => {
                self.update_action(Msg::ToggleImmersive)
            }
            Event::Key(k) if k.is_char('q') => self.update_action(Msg::Quit),
            Event::Key(k)
                if k.is_char(' ')
                    && matches!(
                        self.view,
                        super::ActiveView::Search
                            | super::ActiveView::Devices
                            | super::ActiveView::Queue
                            | super::ActiveView::Library
                    ) =>
            {
                self.update_action(Msg::Select)
            }
            Event::Key(k)
                if k.code == KeyCode::Backspace && self.view == super::ActiveView::Library =>
            {
                self.update_action(Msg::LibraryBack)
            }
            Event::Key(k) if k.is_char('h') && self.view == super::ActiveView::Library => {
                self.update_action(Msg::LibraryBack)
            }
            Event::Key(k) if k.is_char('1') && self.view == super::ActiveView::Library => {
                self.update_action(Msg::LibrarySavedTracks)
            }
            Event::Key(k) if k.is_char('2') && self.view == super::ActiveView::Library => {
                self.update_action(Msg::LibrarySavedAlbums)
            }
            Event::Key(k) if k.is_char('3') && self.view == super::ActiveView::Library => {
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
            Event::Key(k) if k.is_char('g') || k.code == KeyCode::Home => {
                self.update_action(Msg::SelectFirst)
            }
            Event::Key(k) if k.is_char('G') || k.code == KeyCode::End => {
                self.update_action(Msg::SelectLast)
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
                let len = crate::theme::ThemeName::ALL.len();
                self.theme_picker_selected = (self.theme_picker_selected + 1) % len;
                self.apply_theme(crate::theme::ThemeName::ALL[self.theme_picker_selected])
            }
            Event::Key(k) if k.is_char('k') || k.code == KeyCode::Up => {
                let len = crate::theme::ThemeName::ALL.len();
                self.theme_picker_selected = (self.theme_picker_selected + len - 1) % len;
                self.apply_theme(crate::theme::ThemeName::ALL[self.theme_picker_selected])
            }
            _ => Cmd::none(),
        }
    }
}
