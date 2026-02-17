//! Persistent now-playing bar rendered at the bottom of the screen.
//!
//! Always visible across every view — the user never loses playback
//! context. Modeled after Spotify desktop's bottom bar.
//!
//! Layout (medium/wide, ≥4 rows):
//! ```text
//! ──────────────────────────────────────────────────────  (separator)
//!  ▶  Track Name · Artist Name            vol 75  ⟳ all
//!     Album Name
//!  2:34 ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 5:55
//! ```
//!
//! Layout (narrow/compact, 3 rows):
//! ```text
//! ──────────────────────────────────  (separator)
//!  ▶  Track · Artist
//!  2:34 ━━━━━━━━━━━━━━━━━━━━━━ 5:55
//! ```

use std::time::Duration;

use ftui::Frame;
use ftui::Style;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::text::Line;
use ftui::text::Span;
use ftui::widgets::Widget;
use ftui::widgets::paragraph::Paragraph;
use ftui::widgets::progress::ProgressBar;
use sp_core::PlayState;
use sp_core::PlaybackStatus;
use sp_core::RepeatMode;
use sp_core::ShuffleState;

use crate::layout::LayoutMode;
use crate::theme::Theme;

/// Render the persistent now-playing bar.
///
/// `display_progress` is the TUI's locally-interpolated progress
/// (server snapshot + elapsed wall-clock time) rather than the raw
/// stored value.
pub fn render(
    playback: Option<&PlayState>,
    display_progress: Duration,
    theme: &Theme,
    mode: LayoutMode,
    area: Rect,
    frame: &mut Frame,
) {
    if area.is_empty() {
        return;
    }

    let show_album = mode.show_album_in_bar() && area.height >= 4;

    let constraints: Vec<Constraint> = if show_album {
        vec![
            Constraint::Fixed(1), // separator
            Constraint::Fixed(1), // track info + controls
            Constraint::Fixed(1), // album
            Constraint::Fixed(1), // progress
        ]
    } else {
        vec![
            Constraint::Fixed(1), // separator
            Constraint::Fixed(1), // track info + controls
            Constraint::Fixed(1), // progress
        ]
    };

    let rows = Flex::vertical().constraints(constraints).split(area);

    render_separator(theme, rows[0], frame);

    match playback {
        None => {
            let line = Line::from_spans([
                Span::styled(" ⏸  ", theme.paused()),
                Span::styled("Nothing playing", theme.muted()),
            ]);
            Paragraph::new(line).render(rows[1], frame);
        }
        Some(state) => {
            render_track_row(state, theme, mode, rows[1], frame);

            if show_album {
                render_album_row(state, theme, rows[2], frame);
                render_progress_row(state, display_progress, theme, rows[3], frame);
            } else {
                render_progress_row(state, display_progress, theme, rows[2], frame);
            }
        }
    }
}

/// Thin horizontal rule as the separator between content and bar.
fn render_separator(theme: &Theme, area: Rect, frame: &mut Frame) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    // Write separator chars directly for efficiency.
    let fg = theme.fg_disabled;
    for x in area.x..area.right() {
        frame
            .buffer
            .set(x, area.y, ftui::Cell::from_char('─').with_fg(fg));
    }
}

/// Track info (left) + playback controls (right).
fn render_track_row(
    state: &PlayState,
    theme: &Theme,
    mode: LayoutMode,
    area: Rect,
    frame: &mut Frame,
) {
    if area.is_empty() {
        return;
    }

    // Build left side: icon + track · artist
    let (icon, icon_style) = match state.status {
        PlaybackStatus::Playing => (" ▶  ", theme.playing()),
        PlaybackStatus::Paused => (" ⏸  ", theme.paused()),
    };

    let left_spans: Vec<Span> = if let Some(ref track) = state.track {
        let artists = format_artists(&track.artists);
        vec![
            Span::styled(icon, icon_style),
            Span::styled(&track.name, theme.track_name()),
            Span::styled(" · ", theme.muted()),
            Span::styled(artists, theme.artist()),
        ]
    } else {
        vec![
            Span::styled(icon, icon_style),
            Span::styled("No track", theme.muted()),
        ]
    };

    if !mode.show_controls_in_bar() {
        // Narrow: just track info, no controls.
        Paragraph::new(Line::from_spans(left_spans)).render(area, frame);
        return;
    }

    // Build right side: volume + shuffle + repeat
    let right_spans = build_controls(state, theme);
    let right_width = right_spans.iter().map(|s| s.content.len()).sum::<usize>();

    #[allow(clippy::cast_possible_truncation)]
    let right_w = (right_width as u16).min(area.width / 2);

    if right_w > 0 && area.width > right_w + 10 {
        let cols = Flex::horizontal()
            .constraints([Constraint::Min(1), Constraint::Fixed(right_w + 1)])
            .split(area);

        Paragraph::new(Line::from_spans(left_spans)).render(cols[0], frame);

        // Right-align controls by writing them at the right edge.
        write_spans_right(frame, &right_spans, cols[1]);
    } else {
        Paragraph::new(Line::from_spans(left_spans)).render(area, frame);
    }
}

/// Album name row (muted, indented to align with track name).
fn render_album_row(state: &PlayState, theme: &Theme, area: Rect, frame: &mut Frame) {
    if area.is_empty() {
        return;
    }

    if let Some(ref track) = state.track {
        let line = Line::from_spans([
            Span::raw("    "),
            Span::styled(&track.album.name, theme.album()),
        ]);
        Paragraph::new(line).render(area, frame);
    }
}

/// Progress bar with flanking elapsed / total times.
fn render_progress_row(
    state: &PlayState,
    display_progress: Duration,
    theme: &Theme,
    area: Rect,
    frame: &mut Frame,
) {
    if area.is_empty() {
        return;
    }

    let total = state.track.as_ref().map_or(Duration::ZERO, |t| t.duration);
    let ratio = if total.as_secs() == 0 {
        0.0
    } else {
        (display_progress.as_secs_f64() / total.as_secs_f64()).clamp(0.0, 1.0)
    };

    let elapsed_str = format!(" {} ", format_duration(display_progress));
    let total_str = format!(" {} ", format_duration(total));

    #[allow(clippy::cast_possible_truncation)]
    let elapsed_w = elapsed_str.len() as u16;
    #[allow(clippy::cast_possible_truncation)]
    let total_w = total_str.len() as u16;

    // Need enough room for elapsed + at least a few bar chars + total.
    if area.width < elapsed_w + total_w + 4 {
        // Too narrow for flanked bar — just show elapsed/total text.
        let label = format!(
            " {} / {}",
            format_duration(display_progress),
            format_duration(total)
        );
        Paragraph::new(label)
            .style(theme.muted())
            .render(area, frame);
        return;
    }

    let cols = Flex::horizontal()
        .constraints([
            Constraint::Fixed(elapsed_w),
            Constraint::Min(1),
            Constraint::Fixed(total_w),
        ])
        .split(area);

    Paragraph::new(elapsed_str)
        .style(theme.muted())
        .render(cols[0], frame);

    ProgressBar::new()
        .ratio(ratio)
        .style(Style::new().fg(theme.fg_secondary))
        .gauge_style(theme.progress_filled())
        .render(cols[1], frame);

    Paragraph::new(total_str)
        .style(theme.muted())
        .render(cols[2], frame);
}

/// Build the right-side control spans (volume, shuffle, repeat).
fn build_controls<'a>(state: &PlayState, theme: &'a Theme) -> Vec<Span<'a>> {
    let mut spans: Vec<Span<'a>> = Vec::with_capacity(4);

    spans.push(Span::styled(format!("vol {}", state.volume), theme.muted()));

    if state.shuffle == ShuffleState::On {
        spans.push(Span::styled("  shuffle", theme.active_badge()));
    }

    match state.repeat {
        RepeatMode::Off => {}
        RepeatMode::Track => {
            spans.push(Span::styled("  repeat track", theme.active_badge()));
        }
        RepeatMode::Context => {
            spans.push(Span::styled("  repeat all", theme.active_badge()));
        }
    }

    spans
}

/// Write styled spans right-aligned within an area.
///
/// Computes the total text width and positions spans at the right edge.
/// Applies foreground color from each span's style.
fn write_spans_right(frame: &mut Frame, spans: &[Span<'_>], area: Rect) {
    if area.is_empty() {
        return;
    }

    let total_len: usize = spans.iter().map(|s| s.content.len()).sum();
    #[allow(clippy::cast_possible_truncation)]
    let total_w = total_len as u16;
    let start_x = area.right().saturating_sub(total_w);

    let mut x = start_x;
    let default_fg = ftui::PackedRgba::rgb(255, 255, 255);
    for span in spans {
        let fg = span.style.and_then(|s| s.fg).unwrap_or(default_fg);

        for ch in span.content.chars() {
            if x >= area.right() {
                break;
            }
            if x >= area.x {
                frame
                    .buffer
                    .set(x, area.y, ftui::Cell::from_char(ch).with_fg(fg));
            }
            x += 1;
        }
    }
}

fn format_artists(artists: &[sp_core::Artist]) -> String {
    if artists.is_empty() {
        return "Unknown Artist".to_string();
    }
    artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_duration(d: Duration) -> String {
    let total_secs = d.as_secs();
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins}:{secs:02}")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sp_core::Album;
    use sp_core::AlbumId;
    use sp_core::Artist;
    use sp_core::ArtistId;
    use sp_core::PlayState;
    use sp_core::PlaybackStatus;
    use sp_core::RepeatMode;
    use sp_core::ShuffleState;
    use sp_core::Track;
    use sp_core::TrackId;
    use sp_core::Volume;

    use super::*;

    fn sample_state() -> PlayState {
        PlayState {
            track: Some(Track {
                id: TrackId::new("t1".to_string()),
                name: "Bohemian Rhapsody".to_string(),
                artists: vec![Artist {
                    id: ArtistId::new("a1".to_string()),
                    name: "Queen".to_string(),
                }],
                album: Album {
                    id: AlbumId::new("al1".to_string()),
                    name: "A Night at the Opera".to_string(),
                    artists: vec![],
                    images: vec![],
                },
                duration: Duration::from_secs(355),
            }),
            status: PlaybackStatus::Playing,
            progress: Duration::from_secs(154),
            shuffle: ShuffleState::Off,
            repeat: RepeatMode::Off,
            volume: Volume::new(75),
        }
    }

    #[test]
    fn format_duration_formats_correctly() {
        assert_eq!(format_duration(Duration::from_secs(0)), "0:00");
        assert_eq!(format_duration(Duration::from_secs(5)), "0:05");
        assert_eq!(format_duration(Duration::from_secs(65)), "1:05");
        assert_eq!(format_duration(Duration::from_secs(154)), "2:34");
        assert_eq!(format_duration(Duration::from_secs(355)), "5:55");
    }

    #[test]
    fn format_artists_joins_names() {
        let artists = vec![
            Artist {
                id: ArtistId::new("a1".to_string()),
                name: "Queen".to_string(),
            },
            Artist {
                id: ArtistId::new("a2".to_string()),
                name: "David Bowie".to_string(),
            },
        ];
        assert_eq!(format_artists(&artists), "Queen, David Bowie");
    }

    #[test]
    fn format_artists_unknown_when_empty() {
        assert_eq!(format_artists(&[]), "Unknown Artist");
    }

    #[test]
    fn build_controls_volume_only() {
        let state = sample_state();
        let theme = Theme::spotify();
        let spans = build_controls(&state, &theme);
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].content.as_ref(), "vol 75%");
    }

    #[test]
    fn build_controls_with_shuffle() {
        let mut state = sample_state();
        state.shuffle = ShuffleState::On;
        let theme = Theme::spotify();
        let spans = build_controls(&state, &theme);
        assert_eq!(spans.len(), 2);
        assert!(spans[1].content.contains("shuffle"));
    }

    #[test]
    fn build_controls_with_repeat() {
        let mut state = sample_state();
        state.repeat = RepeatMode::Track;
        let theme = Theme::spotify();
        let spans = build_controls(&state, &theme);
        assert_eq!(spans.len(), 2);
        assert!(spans[1].content.contains("repeat track"));
    }

    #[test]
    fn build_controls_all_active() {
        let mut state = sample_state();
        state.shuffle = ShuffleState::On;
        state.repeat = RepeatMode::Context;
        let theme = Theme::spotify();
        let spans = build_controls(&state, &theme);
        assert_eq!(spans.len(), 3);
    }
}
