//! Library view — saved tracks, albums, playlists, and drill-down subviews.

use ftui::Frame;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::text::Line;
use ftui::text::Span;
use ftui::widgets::StatefulWidget;
use ftui::widgets::Widget;
use ftui::widgets::list::List;
use ftui::widgets::list::ListItem;
use ftui::widgets::list::ListState;
use ftui::widgets::paragraph::Paragraph;
use ftui::widgets::table::TableState;

use super::super::LibraryView;
use super::super::TuiApp;
use crate::fmt::format_artists;
use crate::theme;
use crate::widgets;
use crate::widgets::tracklist;

impl TuiApp {
    pub(in crate::app) fn view_library(&self, area: Rect, frame: &mut Frame) {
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
        widgets::render_help_line(help, &self.theme, chunks[3], frame);
        widgets::render_error_overlay(self.error.as_deref(), &self.theme, area, frame);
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
        let empty_msg = match self.library_view {
            LibraryView::SavedTracks => "No saved tracks",
            LibraryView::AlbumTracks { .. } | LibraryView::PlaylistTracks { .. } => "No tracks",
            _ => "No items",
        };

        render_paginated_track_table(
            &self.library_tracks,
            empty_msg,
            self.library_tracks_total,
            &self.library_tracks_table_state,
            self.playing_track_id(),
            &self.theme,
            area,
            frame,
        );
    }

    fn render_library_albums(&self, area: Rect, frame: &mut Frame) {
        let empty_msg = match self.library_view {
            LibraryView::SavedAlbums => "No saved albums",
            LibraryView::ArtistAlbums { .. } => "No albums",
            _ => "No items",
        };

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

        render_paginated_list(
            &items,
            empty_msg,
            self.library_albums.len(),
            self.library_albums_total,
            &self.library_albums_list_state,
            &self.theme,
            area,
            frame,
        );
    }

    fn render_library_playlists(&self, area: Rect, frame: &mut Frame) {
        let items: Vec<ListItem> = self
            .library_playlists
            .iter()
            .map(|playlist| {
                let display = format!("{} — {}", playlist.name, playlist.owner);
                ListItem::new(format!("  {display}"))
            })
            .collect();

        render_paginated_list(
            &items,
            "No saved playlists",
            self.library_playlists.len(),
            self.library_playlists_total,
            &self.library_playlists_list_state,
            &self.theme,
            area,
            frame,
        );
    }
}

/// Render a track table with optional pagination footer.
#[allow(clippy::too_many_arguments)]
fn render_paginated_track_table(
    tracks: &[sp_core::Track],
    empty_msg: &str,
    total: u32,
    table_state: &TableState,
    playing_track_id: Option<&sp_core::TrackId>,
    theme: &theme::Theme,
    area: Rect,
    frame: &mut Frame,
) {
    if tracks.is_empty() {
        Paragraph::new(empty_msg)
            .style(theme.muted())
            .render(area, frame);
        return;
    }

    let loaded = tracks.len();
    let table = tracklist::track_table(tracks, playing_track_id, theme);

    if loaded < total as usize {
        let split = Flex::vertical()
            .constraints([Constraint::Min(1), Constraint::Fixed(1)])
            .split(area);

        let mut state = table_state.clone();
        StatefulWidget::render(&table, split[0], frame, &mut state);

        let info = format!("Showing {loaded}/{total} — scroll down to load more");
        Paragraph::new(info)
            .style(theme.muted())
            .render(split[1], frame);
    } else {
        let mut state = table_state.clone();
        StatefulWidget::render(&table, area, frame, &mut state);
    }
}

/// Render a list with optional pagination footer.
///
/// Used for albums and playlists (non-table views).
#[allow(clippy::too_many_arguments)]
fn render_paginated_list(
    items: &[ListItem],
    empty_msg: &str,
    loaded: usize,
    total: u32,
    list_state: &ListState,
    theme: &theme::Theme,
    area: Rect,
    frame: &mut Frame,
) {
    if items.is_empty() {
        Paragraph::new(empty_msg)
            .style(theme.muted())
            .render(area, frame);
        return;
    }

    let list = List::new(items.to_vec())
        .style(theme.list_normal())
        .highlight_style(theme.list_selected())
        .highlight_symbol("▶ ");

    if loaded < total as usize {
        let split = Flex::vertical()
            .constraints([Constraint::Min(1), Constraint::Fixed(1)])
            .split(area);

        let mut state = list_state.clone();
        StatefulWidget::render(&list, split[0], frame, &mut state);

        let info = format!("Showing {loaded}/{total} — scroll down to load more");
        Paragraph::new(info)
            .style(theme.muted())
            .render(split[1], frame);
    } else {
        let mut state = list_state.clone();
        StatefulWidget::render(&list, area, frame, &mut state);
    }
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
