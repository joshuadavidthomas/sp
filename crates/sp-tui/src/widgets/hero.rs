//! Hero now-playing view — the main content area when viewing the current track.
//!
//! Renders album art, big text title, artist/album metadata, a hero
//! progress bar, status badges, and a spectrum visualizer.
//!
//! Layout (medium/wide, ≥80 cols — side by side):
//! ```text
//! ┌─────────────┬──────────────────────────┐
//! │             │  T R A C K  N A M E      │
//! │  album art  │  Artist Name             │
//! │  (40%)      │  Album Name              │
//! │             │                          │
//! │             │  1:23 ━━━━━━━━━━━━ 3:45  │
//! │             │  ▶ Playing  vol 75       │
//! │             │                          │
//! │             │  ▁▂▃▅▇█▇▅▃▂▁▂▃▅▇        │
//! │             │  / search  l library ... │
//! └─────────────┴──────────────────────────┘
//! ```
//!
//! Layout (narrow, <80 cols — stacked):
//! ```text
//! ┌────────────────────────┐
//! │       album art        │
//! │                        │
//! │  Track Name            │
//! │  Artist Name           │
//! │  Album Name            │
//! │  0:45 ━━━━━━━━━━ 3:12  │
//! │  ▶ Playing  vol 50     │
//! │  / search  l library   │
//! └────────────────────────┘
//! ```

use std::cell::RefCell;
use std::time::Duration;

use ftui::PackedRgba;
use ftui::Style;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::render::frame::Frame;
use ftui::text::Line;
use ftui::text::Span;
use ftui::widgets::Widget;
use ftui::widgets::paragraph::Paragraph;
use ftui::widgets::progress::ProgressBar;
use ftui_extras::canvas::CanvasRef;
use ftui_extras::canvas::Mode;
use ftui_extras::canvas::Painter;
use sp_core::PlayState;
use sp_core::PlaybackStatus;
use sp_core::RepeatMode;
use sp_core::ShuffleState;

use super::album_art;
use super::album_art::AlbumArt;
use super::album_art::ArtRenderer;
use super::big_text;
use crate::fmt::format_artists;
use crate::fmt::format_duration;
use crate::layout::LayoutMode;
use crate::theme::Theme;

/// Borrowed spectrum state needed for rendering the visualizer.
pub struct SpectrumState<'a> {
    pub bands: &'a [f64],
    pub colors: &'a [PackedRgba],
    pub painter: &'a RefCell<Painter>,
}

/// Everything the hero view needs to know about the current playback.
pub struct PlaybackSnapshot<'a> {
    pub state: Option<&'a PlayState>,
    pub error: Option<&'a str>,
    /// Locally-interpolated progress (server snapshot + elapsed wall-clock).
    pub display_progress: Duration,
    /// Decoded album art for the current track, if available.
    pub album_art: Option<&'a AlbumArt>,
}

/// Render the hero now-playing view.
pub fn render(
    playback: &PlaybackSnapshot<'_>,
    theme: &Theme,
    art_renderer: &ArtRenderer,
    spectrum: &SpectrumState<'_>,
    area: Rect,
    frame: &mut Frame,
) {
    if area.is_empty() {
        return;
    }

    match playback.state {
        None => {
            render_empty(playback.error, theme, area, frame);
        }
        Some(state) => {
            let mode = LayoutMode::from_width(area.width);
            match mode {
                LayoutMode::Wide | LayoutMode::Medium => {
                    render_side_by_side(
                        state,
                        playback.display_progress,
                        playback.album_art,
                        theme,
                        art_renderer,
                        spectrum,
                        area,
                        frame,
                    );
                }
                LayoutMode::Narrow => {
                    render_stacked(
                        state,
                        playback.display_progress,
                        playback.album_art,
                        theme,
                        art_renderer,
                        spectrum,
                        area,
                        frame,
                    );
                }
            }
            super::render_error_overlay(playback.error, theme, area, frame);
        }
    }
}

/// Now-playing view when there's no playback state.
fn render_empty(error: Option<&str>, theme: &Theme, area: Rect, frame: &mut Frame) {
    if let Some(err) = error {
        Paragraph::new(format!("⚠ {err}"))
            .style(theme.error())
            .render(area, frame);
    } else {
        Paragraph::new("Connecting…")
            .style(theme.muted())
            .render(area, frame);
    }
}

/// Side-by-side hero layout: album art left (40%), metadata right (60%).
///
/// Used for medium and wide terminals (≥80 cols).
#[allow(clippy::too_many_arguments)]
fn render_side_by_side(
    state: &PlayState,
    display_progress: Duration,
    art: Option<&AlbumArt>,
    theme: &Theme,
    art_renderer: &ArtRenderer,
    spectrum: &SpectrumState<'_>,
    area: Rect,
    frame: &mut Frame,
) {
    let cols = Flex::horizontal()
        .constraints([Constraint::Percentage(40.0), Constraint::Percentage(60.0)])
        .split(area);

    let hue = state
        .track
        .as_ref()
        .map_or(0.5, |t| album_art::hue_from_str(t.album.id.as_str()));
    art_renderer.render_cover(cols[0], hue, art, frame);

    let meta_area = super::inset(cols[1], 2, 1, 1, 2);
    render_hero_metadata(state, display_progress, theme, spectrum, meta_area, frame);
}

/// Stacked hero layout: art above, metadata below, centered.
///
/// Used for narrow terminals (<80 cols) or very short terminals.
#[allow(clippy::too_many_arguments)]
fn render_stacked(
    state: &PlayState,
    display_progress: Duration,
    art: Option<&AlbumArt>,
    theme: &Theme,
    art_renderer: &ArtRenderer,
    spectrum: &SpectrumState<'_>,
    area: Rect,
    frame: &mut Frame,
) {
    if area.height < 16 {
        // Art + spacer + inset consumes ≥9 rows, leaving too few for
        // metadata (title, artist, album, progress, badges, help).
        // Below 16 rows, skip the art and give metadata all the space.
        let meta_area = super::inset(area, 1, 1, 1, 1);
        render_hero_metadata(state, display_progress, theme, spectrum, meta_area, frame);
        return;
    }

    // Give art roughly 40% of vertical space (maintain squarish proportions).
    let art_height = (area.height * 2 / 5).clamp(6, 20);

    let rows = Flex::vertical()
        .constraints([
            Constraint::Fixed(art_height), // art
            Constraint::Fixed(1),          // spacer
            Constraint::Min(8),            // metadata
        ])
        .split(area);

    // Center the art — make it squarish: cell_width ≈ cell_height * 2
    // (HalfBlock has 2:1 pixel ratio).
    let art_cell_w = (art_height * 2).min(area.width);
    let art_x = area.x + (area.width.saturating_sub(art_cell_w)) / 2;
    let art_area = Rect::new(art_x, rows[0].y, art_cell_w, art_height);

    let hue = state
        .track
        .as_ref()
        .map_or(0.5, |t| album_art::hue_from_str(t.album.id.as_str()));
    art_renderer.render_cover(art_area, hue, art, frame);

    let meta_area = super::inset(rows[2], 1, 1, 1, 1);
    render_hero_metadata(state, display_progress, theme, spectrum, meta_area, frame);
}

/// Render the metadata section of the hero now-playing view.
///
/// Contains: big title, artist, album, spacer, progress bar, status
/// badges, spacer, spectrum, help line.
fn render_hero_metadata(
    state: &PlayState,
    display_progress: Duration,
    theme: &Theme,
    spectrum: &SpectrumState<'_>,
    area: Rect,
    frame: &mut Frame,
) {
    if area.is_empty() {
        return;
    }

    let has_visible_spectrum = spectrum.bands.iter().any(|&v| v > 0.001);
    let has_spectrum = has_visible_spectrum && area.height > 14;

    // Determine if we have room for big text (need at least 3 rows + enough width).
    let use_big_text = area.width >= 40 && area.height >= 16;
    let title_height = if use_big_text {
        big_text::BIG_TEXT_HEIGHT
    } else {
        1
    };

    let constraints: Vec<Constraint> = if has_spectrum {
        vec![
            Constraint::Fixed(title_height), // track title
            Constraint::Fixed(1),            // artist
            Constraint::Fixed(1),            // album
            Constraint::Fixed(2),            // spacer
            Constraint::Fixed(1),            // progress bar
            Constraint::Fixed(1),            // status badges
            Constraint::Fixed(1),            // spacer
            Constraint::Min(3),              // spectrum
            Constraint::Fixed(1),            // help
        ]
    } else {
        vec![
            Constraint::Fixed(title_height), // track title
            Constraint::Fixed(1),            // artist
            Constraint::Fixed(1),            // album
            Constraint::Fixed(2),            // spacer
            Constraint::Fixed(1),            // progress bar
            Constraint::Fixed(1),            // status badges
            Constraint::Min(0),              // spacer (absorbs remaining)
            Constraint::Fixed(0),            // no spectrum
            Constraint::Fixed(1),            // help
        ]
    };

    let chunks = Flex::vertical().constraints(constraints).split(area);

    // Track title — big block text or bold text.
    match state.track {
        Some(ref track) => {
            if use_big_text {
                big_text::render_truncated(
                    &track.name,
                    chunks[0].x,
                    chunks[0].y,
                    chunks[0].width,
                    theme.fg_primary,
                    theme.bg_base,
                    frame,
                );
            } else {
                Paragraph::new(Line::from(Span::styled(&track.name, theme.track_name())))
                    .render(chunks[0], frame);
            }

            // Artist — accent color.
            let artists = format_artists(&track.artists);
            Paragraph::new(Line::from(Span::styled(&artists, theme.artist())))
                .render(chunks[1], frame);

            // Album — dim, italic.
            Paragraph::new(Line::from(Span::styled(
                &track.album.name,
                theme.album_hero(),
            )))
            .render(chunks[2], frame);
        }
        None => {
            Paragraph::new(Line::from(Span::styled("No track", theme.muted())))
                .render(chunks[0], frame);
        }
    }

    // Hero progress bar.
    render_hero_progress(state, display_progress, theme, chunks[4], frame);

    // Status badges — subtle indicators.
    render_status_badges(state, theme, chunks[5], frame);

    // Spectrum fills remaining space.
    if has_spectrum && chunks[7].height >= 2 {
        render_spectrum(spectrum, theme, chunks[7], frame);
    }

    super::render_help_line(
        "/ search  l library  u queue  d devices  ␣ play/pause  n/p skip  +/- vol  t theme  q quit",
        theme,
        chunks[8],
        frame,
    );
}

/// Render the hero progress bar: `elapsed ━━━━━━━━━━━━━━━░░░░░ total`.
fn render_hero_progress(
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
    let ratio = if total.is_zero() {
        0.0
    } else {
        (display_progress.as_secs_f64() / total.as_secs_f64()).clamp(0.0, 1.0)
    };

    let elapsed_str = format_duration(display_progress);
    let total_str = format_duration(total);

    let elapsed_w = super::text_width(elapsed_str.len() + 1); // + space
    let total_w = super::text_width(total_str.len() + 1); // + space

    if area.width < elapsed_w + total_w + 8 {
        let label = format!("{elapsed_str} / {total_str}");
        Paragraph::new(label)
            .style(theme.progress_time())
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

    Paragraph::new(format!("{elapsed_str} "))
        .style(theme.progress_time())
        .render(cols[0], frame);

    ProgressBar::new()
        .ratio(ratio)
        .style(Style::new().fg(theme.fg_secondary))
        .gauge_style(theme.progress_filled())
        .render(cols[1], frame);

    Paragraph::new(format!(" {total_str}"))
        .style(theme.progress_time())
        .render(cols[2], frame);
}

/// Render the spectrum visualizer using braille characters.
fn render_spectrum(spectrum: &SpectrumState<'_>, theme: &Theme, area: Rect, frame: &mut Frame) {
    if area.is_empty() {
        return;
    }

    let mut painter = spectrum.painter.borrow_mut();
    painter.ensure_for_area(area, Mode::Braille);
    painter.clear();

    let (canvas_w, canvas_h) = painter.size();
    let bands = spectrum.bands.len().max(1);
    let cw = usize::from(canvas_w);
    let baseline = i32::from(canvas_h) - 1;

    for (i, &val) in spectrum.bands.iter().enumerate() {
        let height = f64_to_i32(val * f64::from(canvas_h), 0, i32::from(canvas_h));
        let x_start = (i * cw) / bands;
        let x_end = ((i + 1) * cw) / bands;
        let color = spectrum.colors[i];

        for x_pos in x_start..x_end {
            let xp = i32::try_from(x_pos).unwrap_or(i32::MAX);
            for dy in 0..height {
                painter.point_colored(xp, baseline - dy, color);
            }
        }
    }

    CanvasRef::from_painter(&painter)
        .style(Style::new().fg(theme.accent))
        .render(area, frame);
}

/// Render subtle playback status badges (shuffle, repeat, volume).
fn render_status_badges(state: &PlayState, theme: &Theme, area: Rect, frame: &mut Frame) {
    if area.is_empty() {
        return;
    }

    let mut spans: Vec<Span<'_>> = Vec::with_capacity(6);

    match state.status {
        PlaybackStatus::Playing => {
            spans.push(Span::styled("▶ Playing", theme.playing()));
        }
        PlaybackStatus::Paused => {
            spans.push(Span::styled("⏸ Paused", theme.paused()));
        }
    }

    spans.push(Span::styled("   ", theme.status_badge()));

    spans.push(Span::styled(
        format!("vol {}", state.volume),
        theme.status_badge(),
    ));

    if state.shuffle == ShuffleState::On {
        spans.push(Span::styled("  ·  ", theme.status_badge()));
        spans.push(Span::styled("shuffle", theme.status_badge_active()));
    }

    match state.repeat {
        RepeatMode::Off => {}
        RepeatMode::Track => {
            spans.push(Span::styled("  ·  ", theme.status_badge()));
            spans.push(Span::styled("repeat track", theme.status_badge_active()));
        }
        RepeatMode::Context => {
            spans.push(Span::styled("  ·  ", theme.status_badge()));
            spans.push(Span::styled("repeat all", theme.status_badge_active()));
        }
    }

    Paragraph::new(Line::from_spans(spans)).render(area, frame);
}

/// Clamp and round an `f64` into an `i32` range.
fn f64_to_i32(val: f64, min: i32, max: i32) -> i32 {
    let clamped = val.round().clamp(f64::from(min), f64::from(max));
    #[allow(clippy::cast_possible_truncation)]
    let result = clamped as i32;
    result
}
