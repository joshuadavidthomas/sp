//! Library navigation — saved tracks, albums, playlists, and drill-down views.
//!
//! Handles tab switching, breadcrumb push/pop, pagination, and
//! selection activation.

use ftui::Cmd;

use super::ActiveView;
use super::LibraryBreadcrumb;
use super::LibraryView;
use super::TuiApp;
use super::usize_to_u32;
use crate::msg::Msg;

/// Number of items to fetch per library page.
pub(super) const LIBRARY_PAGE_SIZE: u32 = 50;

impl TuiApp {
    pub(super) fn update_library(&mut self, msg: Msg) -> Cmd<Msg> {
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

    pub(super) fn update_library_data(&mut self, msg: Msg) -> Cmd<Msg> {
        match msg {
            Msg::GotSavedTracks { tracks, total } => {
                if self.library_tracks_offset == 0 {
                    self.library_tracks = tracks;
                } else {
                    self.library_tracks.extend(tracks);
                }
                self.library_tracks_total = total;
                if self.library_tracks.is_empty() {
                    self.library_tracks_table_state.select(None);
                } else if self.library_tracks_table_state.selected.is_none() {
                    self.library_tracks_table_state.select(Some(0));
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
                    self.library_tracks_table_state.select(None);
                } else {
                    self.library_tracks_table_state.select(Some(0));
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
            | LibraryView::PlaylistTracks { .. } => self.library_tracks_table_state.selected,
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
            // Drill-down views overwrite shared storage, so re-fetch
            // when returning to any previous view.
            match &crumb.view {
                LibraryView::SavedTracks => {
                    self.library_view = crumb.view;
                    self.library_tracks_table_state
                        .select(crumb.selected.or(Some(0)));
                    self.library_tracks_offset = 0;
                    self.bridge.cmd_get_saved_tracks(0, LIBRARY_PAGE_SIZE)
                }
                LibraryView::SavedAlbums => {
                    self.library_view = crumb.view;
                    self.library_albums_list_state
                        .select(crumb.selected.or(Some(0)));
                    self.library_albums_offset = 0;
                    self.bridge.cmd_get_saved_albums(0, LIBRARY_PAGE_SIZE)
                }
                LibraryView::SavedPlaylists => {
                    self.library_view = crumb.view;
                    self.library_playlists_list_state
                        .select(crumb.selected.or(Some(0)));
                    self.library_playlists_offset = 0;
                    self.bridge.cmd_get_saved_playlists(0, LIBRARY_PAGE_SIZE)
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
            self.view = ActiveView::NowPlaying;
            Cmd::none()
        }
    }

    pub(super) fn move_library_selection(&mut self, direction: i32) {
        match self.library_view {
            LibraryView::SavedTracks
            | LibraryView::AlbumTracks { .. }
            | LibraryView::PlaylistTracks { .. } => {
                let len = self.library_tracks.len();
                super::move_table_selection(&mut self.library_tracks_table_state, len, direction);
            }
            LibraryView::SavedAlbums | LibraryView::ArtistAlbums { .. } => {
                let len = self.library_albums.len();
                super::move_list_selection(&mut self.library_albums_list_state, len, direction);
            }
            LibraryView::SavedPlaylists => {
                let len = self.library_playlists.len();
                super::move_list_selection(&mut self.library_playlists_list_state, len, direction);
            }
        }
    }

    pub(super) fn jump_library_selection_to_first(&mut self) {
        match self.library_view {
            LibraryView::SavedTracks
            | LibraryView::AlbumTracks { .. }
            | LibraryView::PlaylistTracks { .. } => {
                if !self.library_tracks.is_empty() {
                    self.library_tracks_table_state.select(Some(0));
                }
            }
            LibraryView::SavedAlbums | LibraryView::ArtistAlbums { .. } => {
                if !self.library_albums.is_empty() {
                    self.library_albums_list_state.select(Some(0));
                }
            }
            LibraryView::SavedPlaylists => {
                if !self.library_playlists.is_empty() {
                    self.library_playlists_list_state.select(Some(0));
                }
            }
        }
    }

    pub(super) fn jump_library_selection_to_last(&mut self) {
        match self.library_view {
            LibraryView::SavedTracks
            | LibraryView::AlbumTracks { .. }
            | LibraryView::PlaylistTracks { .. } => {
                let len = self.library_tracks.len();
                if len > 0 {
                    self.library_tracks_table_state.select(Some(len - 1));
                }
            }
            LibraryView::SavedAlbums | LibraryView::ArtistAlbums { .. } => {
                let len = self.library_albums.len();
                if len > 0 {
                    self.library_albums_list_state.select(Some(len - 1));
                }
            }
            LibraryView::SavedPlaylists => {
                let len = self.library_playlists.len();
                if len > 0 {
                    self.library_playlists_list_state.select(Some(len - 1));
                }
            }
        }
    }

    pub(super) fn maybe_load_more_library(&mut self) -> Cmd<Msg> {
        match self.library_view {
            LibraryView::SavedTracks => {
                let loaded = usize_to_u32(self.library_tracks.len());
                let selected = usize_to_u32(self.library_tracks_table_state.selected.unwrap_or(0));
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
            LibraryView::AlbumTracks { .. }
            | LibraryView::ArtistAlbums { .. }
            | LibraryView::PlaylistTracks { .. } => {}
        }
        Cmd::none()
    }

    pub(super) fn activate_library_selection(&mut self) -> Cmd<Msg> {
        match self.library_view {
            LibraryView::SavedTracks
            | LibraryView::AlbumTracks { .. }
            | LibraryView::PlaylistTracks { .. } => {
                if let Some(idx) = self.library_tracks_table_state.selected
                    && let Some(track) = self.library_tracks.get(idx)
                {
                    return self.bridge.cmd_play_track(track.id.clone());
                }
            }
            LibraryView::SavedAlbums | LibraryView::ArtistAlbums { .. } => {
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
}
