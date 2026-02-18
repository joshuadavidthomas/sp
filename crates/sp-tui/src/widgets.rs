//! Rendering widgets and shared primitives.
//!
//! All visual components live here: the playback bar, hero now-playing
//! view, album art renderer, big-text glyphs, and small shared helpers
//! (error overlays, help lines, layout insets, color utilities).

pub(crate) mod album_art;
pub(crate) mod big_text;
pub(crate) mod hero;
pub(crate) mod playback_bar;
pub(crate) mod tracklist;

use ftui::PackedRgba;
use ftui::Style;
use ftui::layout::Rect;
use ftui::render::frame::Frame;
use ftui::widgets::StatefulWidget;
use ftui::widgets::Widget;
use ftui::widgets::list::List;
use ftui::widgets::list::ListState;
use ftui::widgets::paragraph::Paragraph;
use ftui::widgets::scrollbar::Scrollbar;
use ftui::widgets::scrollbar::ScrollbarOrientation;
use ftui::widgets::scrollbar::ScrollbarState;

use crate::theme::Theme;

/// Render a help line (keyboard shortcut hints) in the given area.
pub(crate) fn render_help_line(text: &str, theme: &Theme, area: Rect, frame: &mut Frame) {
    Paragraph::new(text).style(theme.help()).render(area, frame);
}

/// Render an error message as an overlay near the bottom of the area.
///
/// Positioned at `area.bottom() - 2` so it sits above the help line
/// but below the main content.
pub(crate) fn render_error_overlay(
    error: Option<&str>,
    theme: &Theme,
    area: Rect,
    frame: &mut Frame,
) {
    if let Some(err) = error {
        let y = area.bottom().saturating_sub(2);
        if y >= area.y {
            let err_area = Rect::new(area.x, y, area.width, 1);
            Paragraph::new(format!("⚠ {err}"))
                .style(theme.error())
                .render(err_area, frame);
        }
    }
}

/// Inset a rectangle by the given amounts on each side.
pub(crate) fn inset(area: Rect, top: u16, right: u16, bottom: u16, left: u16) -> Rect {
    Rect::new(
        area.x + left,
        area.y + top,
        area.width.saturating_sub(left + right),
        area.height.saturating_sub(top + bottom),
    )
}

/// Truncate a `usize` to `u16`, saturating at `u16::MAX`.
///
/// Used for text widths that are always small but come from `str::len()`.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn text_width(len: usize) -> u16 {
    len.min(usize::from(u16::MAX)) as u16
}

/// Render a ━●━ progress bar within `area` (expected height = 1 row).
///
/// Filled portion uses `theme.progress_bar`, unfilled uses
/// `theme.progress_bar_bg`, knob uses `theme.fg_primary`.
/// `ratio` is clamped to 0.0–1.0.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn render_progress_track(ratio: f64, theme: &Theme, area: Rect, frame: &mut Frame) {
    if area.is_empty() {
        return;
    }
    let w = area.width;
    let filled = (f64::from(w) * ratio.clamp(0.0, 1.0)).round() as u16;
    let knob_pos = filled.min(w.saturating_sub(1));

    for col in 0..w {
        let x = area.x + col;
        let (ch, fg) = if col == knob_pos {
            ('●', theme.fg_primary)
        } else if col < filled {
            ('━', theme.progress_bar)
        } else {
            ('━', theme.progress_bar_bg)
        };
        frame.buffer.set(
            x,
            area.y,
            ftui::render::cell::Cell::from_char(ch).with_fg(fg),
        );
    }
}

/// Dim a color by a factor (0.0 = black, 1.0 = unchanged).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn dim_color(c: PackedRgba, factor: f64) -> PackedRgba {
    PackedRgba::rgba(
        (f64::from(c.r()) * factor) as u8,
        (f64::from(c.g()) * factor) as u8,
        (f64::from(c.b()) * factor) as u8,
        c.a(),
    )
}

/// Blend two pixel colors (50/50 average) then dim by `factor`.
///
/// Used by immersive mode to collapse half-block art cells (which encode
/// two pixel rows via fg+bg) into a single uniform background color.
/// This eliminates the brightness discontinuity that occurs when text
/// overwrites a half-block cell and loses the fg pixel information.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn blend_and_dim(a: PackedRgba, b: PackedRgba, factor: f64) -> PackedRgba {
    let avg = |x: u8, y: u8| -> u8 { ((f64::from(x) + f64::from(y)) * 0.5 * factor) as u8 };
    PackedRgba::rgba(avg(a.r(), b.r()), avg(a.g(), b.g()), avg(a.b(), b.b()), 255)
}

/// Render a `List` with a thin scrollbar on the right edge.
///
/// The scrollbar appears only when `item_count` exceeds the viewport
/// height. When present, one column is reserved on the right for the
/// scrollbar track/thumb.
pub(crate) fn render_list_with_scrollbar(
    list: &List,
    item_count: usize,
    state: &mut ListState,
    theme: &Theme,
    area: Rect,
    frame: &mut Frame,
) {
    let viewport_rows = area.height as usize;
    let needs_scrollbar = item_count > viewport_rows;

    let (list_area, scrollbar_area) = if needs_scrollbar {
        let la = Rect::new(area.x, area.y, area.width.saturating_sub(1), area.height);
        let sb = Rect::new(area.right().saturating_sub(1), area.y, 1, area.height);
        (la, Some(sb))
    } else {
        (area, None)
    };

    StatefulWidget::render(list, list_area, frame, state);

    if let Some(sb_area) = scrollbar_area {
        let mut sb_state = ScrollbarState::new(item_count, state.offset, viewport_rows);

        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .thumb_style(Style::new().fg(theme.fg_muted))
            .track_style(Style::new().fg(theme.bg_surface))
            .symbols("│", "█", None, None);

        StatefulWidget::render(&scrollbar, sb_area, frame, &mut sb_state);
    }
}
