//! Track table widget — builds styled `Table` rows from track data.
//!
//! Provides a consistent column layout for every view that displays
//! tracks (queue, library, playlists). Column widths, per-cell styling,
//! the currently-playing indicator, text truncation with `…`, and an
//! optional scrollbar are defined here once and reused everywhere.

use ftui::Frame;
use ftui::Style;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::text::Line;
use ftui::text::Span;
use ftui::widgets::StatefulWidget;
use ftui::widgets::scrollbar::Scrollbar;
use ftui::widgets::scrollbar::ScrollbarOrientation;
use ftui::widgets::scrollbar::ScrollbarState;
use ftui::widgets::table::Row;
use ftui::widgets::table::Table;
use ftui::widgets::table::TableState;
use sp_core::Track;
use sp_core::TrackId;

use crate::fmt::format_artists;
use crate::fmt::format_duration;
use crate::theme::Theme;

/// Spacing between table columns in cells.
const COLUMN_SPACING: u16 = 2;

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

/// Resolve column widths for a given available width.
///
/// Uses the same Flex layout as the Table widget so truncation
/// decisions match the actual rendered column sizes.
fn resolve_column_widths(available_width: u16) -> Vec<u16> {
    let rects = Flex::horizontal()
        .constraints(track_table_widths())
        .gap(COLUMN_SPACING)
        .split(Rect::new(0, 0, available_width, 1));
    rects.iter().map(|r| r.width).collect()
}

/// Truncate a string to fit within `max_width` terminal display columns.
///
/// If the string fits, it is returned unchanged. Otherwise it is trimmed
/// to `max_width - 1` display columns and `…` is appended. Returns an
/// empty string when `max_width` is 0.
///
/// Uses ftui's `display_width` / `char_width` for correct handling of
/// multi-byte characters (accented Latin, CJK, etc.).
fn truncate_with_ellipsis(text: &str, max_width: u16) -> String {
    use ftui::core::text_width::char_width;
    use ftui::core::text_width::display_width;

    let max = max_width as usize;
    if max == 0 {
        return String::new();
    }
    if display_width(text) <= max {
        return text.to_owned();
    }
    // Leave room for the `…` (1 display column).
    let limit = max.saturating_sub(1);
    let mut width = 0;
    let mut byte_end = 0;
    for ch in text.chars() {
        let w = char_width(ch);
        if width + w > limit {
            break;
        }
        width += w;
        byte_end += ch.len_utf8();
    }
    let mut truncated = text[..byte_end].to_owned();
    truncated.push('…');
    truncated
}

/// Build a styled `Row` for a single track, truncating cells to the
/// resolved column widths.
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
    col_widths: &[u16],
    theme: &Theme,
) -> Row {
    let is_playing = playing_track_id.is_some_and(|id| *id == track.id);

    let num_cell = if is_playing {
        Line::from(Span::styled(" ♪ ", theme.playing()))
    } else {
        Line::from(Span::styled(format!("{:>3}", index + 1), theme.muted()))
    };

    // Column indices: 0=# 1=name 2=artist 3=album 4=duration
    let w_name = col_widths.get(1).copied().unwrap_or(10);
    let w_artist = col_widths.get(2).copied().unwrap_or(8);
    let w_album = col_widths.get(3).copied().unwrap_or(8);

    let name_text = truncate_with_ellipsis(&track.name, w_name);
    let artists_text = truncate_with_ellipsis(&format_artists(&track.artists), w_artist);
    let album_text = truncate_with_ellipsis(&track.album.name, w_album);

    let name_cell = Line::from(Span::styled(name_text, theme.track_name()));
    let artists_cell = Line::from(Span::styled(artists_text, theme.artist()));
    let album_cell = Line::from(Span::styled(album_text, theme.album()));
    let dur_cell = Line::from(Span::styled(format_duration(track.duration), theme.muted()));

    Row::new([num_cell, name_cell, artists_cell, album_cell, dur_cell])
}

/// Build a complete track `Table` from a slice of tracks.
///
/// `available_width` is used to resolve column widths so that cell text
/// can be truncated with `…` before it reaches the Table's hard clip
/// boundary.
pub(crate) fn track_table(
    tracks: &[Track],
    playing_track_id: Option<&TrackId>,
    theme: &Theme,
    available_width: u16,
) -> Table<'static> {
    let col_widths = resolve_column_widths(available_width);

    let rows: Vec<Row> = tracks
        .iter()
        .enumerate()
        .map(|(i, track)| track_row(track, i, playing_track_id, &col_widths, theme))
        .collect();

    Table::new(rows, track_table_widths())
        .style(theme.list_normal())
        .highlight_style(theme.list_selected())
        .column_spacing(COLUMN_SPACING)
}

/// Render a track table with a thin scrollbar on the right edge.
///
/// The scrollbar appears only when the number of tracks exceeds the
/// viewport height. When present, one column is reserved on the right
/// for the scrollbar track/thumb.
pub(crate) fn render_track_table_with_scrollbar(
    tracks: &[Track],
    playing_track_id: Option<&TrackId>,
    state: &mut TableState,
    theme: &Theme,
    area: Rect,
    frame: &mut Frame,
) {
    if area.is_empty() || tracks.is_empty() {
        return;
    }

    let viewport_rows = area.height as usize;
    let needs_scrollbar = tracks.len() > viewport_rows;

    let (table_area, scrollbar_area) = if needs_scrollbar {
        let table = Rect::new(area.x, area.y, area.width.saturating_sub(1), area.height);
        let sb = Rect::new(area.right().saturating_sub(1), area.y, 1, area.height);
        (table, Some(sb))
    } else {
        (area, None)
    };

    let table = track_table(tracks, playing_track_id, theme, table_area.width);
    StatefulWidget::render(&table, table_area, frame, state);

    if let Some(sb_area) = scrollbar_area {
        let mut sb_state = ScrollbarState::new(tracks.len(), state.offset, viewport_rows);

        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .thumb_style(Style::new().fg(theme.fg_muted))
            .track_style(Style::new().fg(theme.bg_surface))
            .symbols("│", "█", None, None);

        StatefulWidget::render(&scrollbar, sb_area, frame, &mut sb_state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_short_text_unchanged() {
        assert_eq!(truncate_with_ellipsis("hello", 10), "hello");
    }

    #[test]
    fn truncate_exact_fit_unchanged() {
        assert_eq!(truncate_with_ellipsis("hello", 5), "hello");
    }

    #[test]
    fn truncate_overflow_adds_ellipsis() {
        assert_eq!(truncate_with_ellipsis("hello world", 8), "hello w…");
    }

    #[test]
    fn truncate_to_one_char() {
        assert_eq!(truncate_with_ellipsis("hello", 1), "…");
    }

    #[test]
    fn truncate_zero_width_empty() {
        assert_eq!(truncate_with_ellipsis("hello", 0), "");
    }

    #[test]
    fn truncate_empty_string() {
        assert_eq!(truncate_with_ellipsis("", 10), "");
    }

    #[test]
    fn truncate_multibyte_not_needed() {
        // "café" is 5 bytes but 4 display columns — fits in width 4.
        assert_eq!(truncate_with_ellipsis("café", 4), "café");
    }

    #[test]
    fn truncate_multibyte_needed() {
        // "café" is 4 display columns — doesn't fit in width 3.
        assert_eq!(truncate_with_ellipsis("café", 3), "ca…");
    }

    #[test]
    fn resolve_widths_returns_five_columns() {
        let widths = resolve_column_widths(80);
        assert_eq!(widths.len(), 5);
        // First column is Fixed(3)
        assert_eq!(widths[0], 3);
        // Last column is Fixed(5)
        assert_eq!(widths[4], 5);
    }

    #[test]
    fn resolve_widths_narrow_terminal() {
        let widths = resolve_column_widths(40);
        assert_eq!(widths.len(), 5);
        // Columns should still resolve (may be at minimums)
        assert!(widths[1] >= 10); // Min(10)
    }
}
