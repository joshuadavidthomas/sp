//! Track table widget — builds styled `Table` rows from track data.
//!
//! Provides a consistent column layout for every view that displays
//! tracks (queue, library, playlists). Column widths, per-cell styling,
//! and the currently-playing indicator are defined here once and reused
//! everywhere.

use ftui::layout::Constraint;
use ftui::text::Line;
use ftui::text::Span;
use ftui::widgets::table::Row;
use ftui::widgets::table::Table;
use sp_core::Track;
use sp_core::TrackId;

use crate::fmt::format_artists;
use crate::fmt::format_duration;
use crate::theme::Theme;

/// Column constraints for the standard five-column track table.
///
/// Layout: `# | Name | Artist | Album | Duration`
///
/// `#` and duration are fixed-width; name, artist, and album share
/// the remaining space with minimum widths so they degrade gracefully
/// in narrow terminals.
pub(crate) fn track_table_widths() -> [Constraint; 5] {
    [
        Constraint::Fixed(3), // # (row number or ♪)
        Constraint::Min(10),  // track name — gets remaining space
        Constraint::Min(8),   // artist
        Constraint::Min(8),   // album
        Constraint::Fixed(5), // duration (M:SS or MM:SS)
    ]
}

/// Build a styled `Row` for a single track.
///
/// The `#` column shows `♪` in accent color if this track is currently
/// playing, otherwise the 1-based row number in muted color. Each cell
/// gets its own style from the theme's typography hierarchy:
///
/// - Name: primary + bold (maximum emphasis)
/// - Artist: accent color
/// - Album: muted
/// - Duration: dim
pub(crate) fn track_row(
    track: &Track,
    index: usize,
    playing_track_id: Option<&TrackId>,
    theme: &Theme,
) -> Row {
    let is_playing = playing_track_id.is_some_and(|id| *id == track.id);

    let num_cell = if is_playing {
        Line::from(Span::styled(" ♪ ", theme.playing()))
    } else {
        Line::from(Span::styled(format!("{:>3}", index + 1), theme.muted()))
    };

    let name_cell = Line::from(Span::styled(track.name.clone(), theme.track_name()));
    let artists_cell = Line::from(Span::styled(format_artists(&track.artists), theme.artist()));
    let album_cell = Line::from(Span::styled(track.album.name.clone(), theme.album()));
    let dur_cell = Line::from(Span::styled(format_duration(track.duration), theme.muted()));

    Row::new([num_cell, name_cell, artists_cell, album_cell, dur_cell])
}

/// Build a complete track `Table` from a slice of tracks.
///
/// Returns the table pre-configured with column widths, styling, and
/// selection highlight. The caller passes a `&mut TableState` to
/// `StatefulWidget::render`.
pub(crate) fn track_table(
    tracks: &[Track],
    playing_track_id: Option<&TrackId>,
    theme: &Theme,
) -> Table<'static> {
    let rows: Vec<Row> = tracks
        .iter()
        .enumerate()
        .map(|(i, track)| track_row(track, i, playing_track_id, theme))
        .collect();

    Table::new(rows, track_table_widths())
        .style(theme.list_normal())
        .highlight_style(theme.list_selected())
        .column_spacing(2)
}
