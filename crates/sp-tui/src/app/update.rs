//! Message handling — the core update logic for [`TuiApp`].
//!
//! Processes [`Msg`] variants and returns [`Cmd`]s for the runtime.
//! Playback controls, theme cycling, and common state transitions
//! (state changed, errors, daemon shutdown) live here.

use std::time::Instant;

use ftui::Cmd;
use sp_core::RepeatMode;
use sp_core::ShuffleState;
use sp_core::Volume;
use sp_protocol::Request;

use super::ActiveView;
use super::DebugStats;
use super::TuiApp;
use crate::msg::Msg;
use crate::theme;

impl TuiApp {
    /// Handle an already-interpreted action message.
    #[allow(clippy::too_many_lines)]
    pub(super) fn update_action(&mut self, msg: Msg) -> Cmd<Msg> {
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
            Msg::SelectFirst if self.view == ActiveView::Search => {
                self.jump_search_selection_to_first();
                Cmd::none()
            }
            Msg::SelectLast if self.view == ActiveView::Search => {
                self.jump_search_selection_to_last();
                Cmd::none()
            }
            Msg::Select if self.view == ActiveView::Search => self.play_selected_search(),

            Msg::SelectNext if self.view == ActiveView::Devices => {
                self.move_device_selection(1);
                Cmd::none()
            }
            Msg::SelectPrev if self.view == ActiveView::Devices => {
                self.move_device_selection(-1);
                Cmd::none()
            }
            Msg::SelectFirst if self.view == ActiveView::Devices => {
                if !self.devices.is_empty() {
                    self.device_list_state.select(Some(0));
                }
                Cmd::none()
            }
            Msg::SelectLast if self.view == ActiveView::Devices => {
                if !self.devices.is_empty() {
                    self.device_list_state.select(Some(self.devices.len() - 1));
                }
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
            Msg::SelectFirst if self.view == ActiveView::Queue => {
                if !self.queue_tracks.is_empty() {
                    self.queue_table_state.select(Some(0));
                }
                Cmd::none()
            }
            Msg::SelectLast if self.view == ActiveView::Queue => {
                if !self.queue_tracks.is_empty() {
                    self.queue_table_state
                        .select(Some(self.queue_tracks.len() - 1));
                }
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
            Msg::SelectFirst if self.view == ActiveView::Library => {
                self.jump_library_selection_to_first();
                Cmd::none()
            }
            Msg::SelectLast if self.view == ActiveView::Library => {
                self.jump_library_selection_to_last();
                self.maybe_load_more_library()
            }
            Msg::Select if self.view == ActiveView::Library => self.activate_library_selection(),

            Msg::TogglePlayPause => self.update_playback_toggle(),
            Msg::NextTrack => self.bridge.cmd_fire_and_forget(Request::Next),
            Msg::PrevTrack => self.bridge.cmd_fire_and_forget(Request::Previous),
            Msg::VolumeUp => self.update_volume(true),
            Msg::VolumeDown => self.update_volume(false),
            Msg::ToggleShuffle => self.update_shuffle(),
            Msg::CycleRepeat => self.update_repeat(),
            Msg::ToggleImmersive => {
                self.immersive = !self.immersive;
                Cmd::none()
            }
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
                    self.persist_theme()
                } else {
                    self.apply_theme(self.theme_picker_original)
                }
            }

            msg => self.update_common(msg),
        }
    }

    pub(super) fn update_common(&mut self, msg: Msg) -> Cmd<Msg> {
        match msg {
            Msg::StateChanged(state) | Msg::GotState(state) => self.apply_state(*state),
            Msg::AlbumArtLoaded { album_id, art } => {
                // Only apply if we're still on the same album (user may
                // have skipped tracks while the fetch was in-flight).
                if self.art_album_id.as_ref() == Some(&album_id) {
                    self.current_art = Some(*art);
                }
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
                    self.queue_table_state.select(None);
                } else {
                    self.queue_table_state.select(Some(0));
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
    /// on the next frame.
    ///
    /// Does **not** persist to disk — call [`persist_theme`](Self::persist_theme)
    /// separately when the user has committed to a choice.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn apply_theme(&mut self, name: theme::ThemeName) -> Cmd<Msg> {
        self.theme_name = name;
        self.theme = theme::Theme::from_name(name);
        for (i, color) in self.spectrum_colors.iter_mut().enumerate() {
            *color = self
                .theme
                .spectrum_color(i as f64 / super::NUM_SPECTRUM_BANDS as f64);
        }
        Cmd::none()
    }

    fn apply_and_persist_theme(&mut self, name: theme::ThemeName) -> Cmd<Msg> {
        self.apply_theme(name);
        self.persist_theme()
    }

    /// Write the current theme name to the config directory (non-blocking).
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

    fn move_search_selection(&mut self, direction: i32) {
        let len = self.search_entries.len();
        if len == 0 {
            return;
        }
        let cur = self.search_list_state.selected().unwrap_or(0);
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

    fn jump_search_selection_to_first(&mut self) {
        if self.search_entries.is_empty() {
            return;
        }
        // Find the first non-header entry.
        let first = self
            .search_entries
            .iter()
            .position(|e| !e.is_header())
            .unwrap_or(0);
        self.search_list_state.select(Some(first));
    }

    fn jump_search_selection_to_last(&mut self) {
        if self.search_entries.is_empty() {
            return;
        }
        // Find the last non-header entry.
        let last = self
            .search_entries
            .iter()
            .rposition(|e| !e.is_header())
            .unwrap_or(self.search_entries.len() - 1);
        self.search_list_state.select(Some(last));
    }

    fn move_device_selection(&mut self, direction: i32) {
        let len = self.devices.len();
        super::move_list_selection(&mut self.device_list_state, len, direction);
    }

    fn move_queue_selection(&mut self, direction: i32) {
        let len = self.queue_tracks.len();
        super::move_table_selection(&mut self.queue_table_state, len, direction);
    }

    fn play_selected_queue_track(&mut self) -> Cmd<Msg> {
        if let Some(idx) = self.queue_table_state.selected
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
}
