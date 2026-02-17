//! Search logic — debounced queries, result grouping, and selection.

use std::time::Duration;

use ftui::Cmd;

use super::SearchEntry;
use super::TuiApp;
use crate::fmt::format_artists;
use crate::fmt::format_duration;
use crate::msg::Msg;

/// Delay before auto-search fires after the last keystroke.
pub(super) const SEARCH_DEBOUNCE: Duration = Duration::from_millis(400);

impl TuiApp {
    /// Submit the current search query immediately (Enter key).
    pub(super) fn submit_search(&mut self) -> Cmd<Msg> {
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
    pub(super) fn schedule_debounced_search(&mut self) -> Cmd<Msg> {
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
    pub(super) fn rebuild_search_entries(&mut self) {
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
    pub(super) fn first_selectable_entry(&self) -> Option<usize> {
        self.search_entries.iter().position(|e| !e.is_header())
    }

    /// Play the currently selected search result.
    pub(super) fn play_selected_search(&mut self) -> Cmd<Msg> {
        if let Some(idx) = self.search_list_state.selected()
            && let Some(SearchEntry::Track { track_id, .. }) = self.search_entries.get(idx)
        {
            return self.bridge.cmd_play_track(track_id.clone());
        }
        Cmd::none()
    }
}
