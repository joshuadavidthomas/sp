//! Hero now-playing view — the main content area when viewing the current track.
//!
//! Two layout modes:
//!
//! **Full (default):** Side-by-side with art left, metadata right.
//! Generous spacing, block-character title, custom ━●━
//! progress bar, transport controls, braille spectrum.
//!
//! ```text
//! ┌─────────────┬──────────────────────────┐
//! │             │                          │
//! │  album art  │  T R A C K  N A M E      │
//! │  (40%)      │                          │
//! │             │  Artist Name             │
//! │             │  Album Name              │
//! │             │                          │
//! │             │  ━━━━━━━━━●━━━━━━━━━━━   │
//! │             │  1:23              3:45  │
//! │             │                          │
//! │             │     ⟨⟨    ▶    ⟩⟩        │
//! │             │                          │
//! │             │  ▓▓▒░░▓▓▒░░▓▓▒░░        │
//! └─────────────┴──────────────────────────┘
//! ```
//!
//! **Immersive:** Full-screen album art background with dimmed overlay
//! and centered metadata. Toggled with `i`.
//!
//! ```text
//! ┌────────────────────────────────────────┐
//! │          (dimmed album art)            │
//! │                                        │
//! │       T R A C K  N A M E              │
//! │       Artist Name                     │
//! │       Album Name                      │
//! │                                        │
//! │       ━━━━━━━━━●━━━━━━━━━━━           │
//! │       1:23              3:45          │
//! │          ⟨⟨    ▶    ⟩⟩                │
//! │                                        │
//! │  ▓▓▒░░▓▓▒░░▓▓▒░░▓▓▒░░▓▓▒░░▓▓▒░░     │
//! └────────────────────────────────────────┘
//! ```

use std::cell::RefCell;
use std::time::Duration;

use ftui::PackedRgba;
use ftui::Style;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::render::cell::Cell;
use ftui::render::frame::Frame;
use ftui::text::Line;
use ftui::text::Span;
use ftui::widgets::Widget;
use ftui::widgets::paragraph::Paragraph;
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
    immersive: bool,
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
            if immersive {
                render_immersive(
                    state,
                    playback.display_progress,
                    playback.album_art,
                    theme,
                    art_renderer,
                    spectrum,
                    area,
                    frame,
                );
            } else {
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

    let meta_area = super::inset(cols[1], 2, 2, 0, 3);
    render_hero_metadata(
        state,
        display_progress,
        theme,
        spectrum,
        meta_area,
        cols[1],
        frame,
    );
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
        let meta_area = super::inset(area, 1, 1, 0, 1);
        render_hero_metadata(
            state,
            display_progress,
            theme,
            spectrum,
            meta_area,
            area,
            frame,
        );
        return;
    }

    let art_height = (area.height * 2 / 5).clamp(6, 20);

    let rows = Flex::vertical()
        .constraints([
            Constraint::Fixed(art_height),
            Constraint::Fixed(1),
            Constraint::Min(8),
        ])
        .split(area);

    let art_cell_w = (art_height * 2).min(area.width);
    let art_x = area.x + (area.width.saturating_sub(art_cell_w)) / 2;
    let art_area = Rect::new(art_x, rows[0].y, art_cell_w, art_height);

    let hue = state
        .track
        .as_ref()
        .map_or(0.5, |t| album_art::hue_from_str(t.album.id.as_str()));
    art_renderer.render_cover(art_area, hue, art, frame);

    let meta_area = super::inset(rows[2], 1, 1, 0, 1);
    render_hero_metadata(
        state,
        display_progress,
        theme,
        spectrum,
        meta_area,
        rows[2],
        frame,
    );
}

/// Immersive layout: full-screen album art background with dimmed overlay.
///
/// Art fills the entire area, dimmed for readability. Metadata is
/// centered vertically with text composited over the dimmed art.
/// Spectrum fills the remaining space below controls, full width.
#[allow(clippy::too_many_arguments)]
fn render_immersive(
    state: &PlayState,
    display_progress: Duration,
    art: Option<&AlbumArt>,
    theme: &Theme,
    art_renderer: &ArtRenderer,
    spectrum: &SpectrumState<'_>,
    area: Rect,
    frame: &mut Frame,
) {
    // Render art as full-screen background.
    let hue = state
        .track
        .as_ref()
        .map_or(0.5, |t| album_art::hue_from_str(t.album.id.as_str()));
    art_renderer.render_cover(area, hue, art, frame);

    // Dim the art for readability.
    //
    // Half-block art cells encode two pixel rows: fg = top pixel,
    // bg = bottom pixel. When text overwrites a cell, the character
    // replaces ▀/▄ and the fg is lost — only bg survives (via
    // compositing). To avoid a visible brightness discontinuity,
    // blend both pixels into one uniform dimmed color and store it
    // in bg (with a space character), so that overwriting text sees
    // exactly the same background as surrounding art cells.
    let dim_factor = 0.25;
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            if let Some(cell) = frame.buffer.get(x, y) {
                let blended = super::blend_and_dim(cell.fg, cell.bg, dim_factor);
                frame
                    .buffer
                    .set(x, y, Cell::from_char(' ').with_bg(blended));
            }
        }
    }

    // Big text only when the full title fits without truncation.
    let title_text = state.track.as_ref().map_or("", |t| t.name.as_str());
    let big_w = big_text::big_text_width(title_text);
    let use_big_text = area.height >= 18 && big_w > 0 && area.width >= big_w;
    let title_h = if use_big_text {
        big_text::BIG_TEXT_HEIGHT
    } else {
        1
    };

    // Adaptive spacing based on terminal height.
    let spacer_lg = if area.height >= 30 {
        2
    } else {
        u16::from(area.height >= 20)
    };
    let spacer_sm = u16::from(area.height >= 16);

    let has_visible_spectrum = spectrum.bands.iter().any(|&v| v > 0.001);

    // Center metadata vertically in the full area.
    let meta_h = title_h + spacer_lg + 1 + 1 + spacer_lg + 1 + 1 + spacer_sm + 1;
    let bar_w = area.width.min(60);
    let bar_x = area.x + (area.width.saturating_sub(bar_w)) / 2;
    let start_y = area.y + area.height.saturating_sub(meta_h) / 2;

    let cy = render_immersive_content(
        state,
        display_progress,
        theme,
        use_big_text,
        title_h,
        spacer_lg,
        spacer_sm,
        bar_w,
        bar_x,
        area,
        start_y,
        frame,
    );

    // Spectrum fills from below controls to the bottom, full width.
    if has_visible_spectrum && cy + 1 < area.bottom() {
        let sy = cy + spacer_sm;
        let sh = area.bottom().saturating_sub(sy);
        if sh >= 2 {
            render_spectrum(
                spectrum,
                theme,
                Rect::new(area.x, sy, area.width, sh),
                frame,
            );
        }
    }
}

/// Render immersive content (title, artist, album, progress, controls).
///
/// Returns the y position after the last rendered row.
#[allow(clippy::too_many_arguments)]
fn render_immersive_content(
    state: &PlayState,
    display_progress: Duration,
    theme: &Theme,
    use_big_text: bool,
    title_h: u16,
    spacer_lg: u16,
    spacer_sm: u16,
    bar_w: u16,
    bar_x: u16,
    area: Rect,
    start_y: u16,
    frame: &mut Frame,
) -> u16 {
    let mut cy = start_y;
    let center_x = |text_w: u16| -> u16 { area.x + area.width.saturating_sub(text_w) / 2 };

    // Title.
    if let Some(ref track) = state.track {
        if use_big_text {
            let title_w = big_text::big_text_width(&track.name);
            let tx = center_x(title_w);
            big_text::render_truncated(
                &track.name,
                tx,
                cy,
                area.width.saturating_sub(tx.saturating_sub(area.x)),
                theme.fg_primary,
                frame,
            );
        } else {
            #[allow(clippy::cast_possible_truncation)]
            let tw = track.name.chars().count() as u16;
            write_text_over_art(&track.name, theme.fg_primary, center_x(tw), cy, tw, frame);
        }
        cy += title_h + spacer_lg;

        // Artist — centered.
        let artists = format_artists(&track.artists);
        #[allow(clippy::cast_possible_truncation)]
        let aw = artists.chars().count() as u16;
        write_text_over_art(&artists, theme.accent, center_x(aw), cy, aw, frame);
        cy += 1;

        // Album — centered.
        #[allow(clippy::cast_possible_truncation)]
        let alw = track.album.name.chars().count() as u16;
        write_text_over_art(
            &track.album.name,
            theme.fg_muted,
            center_x(alw),
            cy,
            alw,
            frame,
        );
        cy += 1 + spacer_lg;
    } else {
        let msg = "No track";
        #[allow(clippy::cast_possible_truncation)]
        let mw = msg.len() as u16;
        write_text_over_art(msg, theme.fg_dim, center_x(mw), cy, mw, frame);
        cy += title_h + spacer_lg + 2 + spacer_lg;
    }

    // Progress ━●━.
    let total = state.track.as_ref().map_or(Duration::ZERO, |t| t.duration);
    let ratio = if total.is_zero() {
        0.0
    } else {
        (display_progress.as_secs_f64() / total.as_secs_f64()).clamp(0.0, 1.0)
    };
    write_progress_over_art(ratio, theme, bar_x, cy, bar_w, frame);
    cy += 1;

    // Time labels.
    let elapsed_str = format_duration(display_progress);
    let total_str = format_duration(total);
    write_text_over_art(&elapsed_str, theme.fg_muted, bar_x, cy, bar_w, frame);
    #[allow(clippy::cast_possible_truncation)]
    let total_x = bar_x + bar_w.saturating_sub(total_str.chars().count() as u16);
    write_text_over_art(&total_str, theme.fg_muted, total_x, cy, bar_w, frame);
    cy += 1 + spacer_sm;

    // Controls — centered.
    let (icon, icon_fg) = match state.status {
        PlaybackStatus::Playing => ("▶", theme.accent),
        PlaybackStatus::Paused => ("‖", theme.accent_warning),
    };
    let ctrl_w = 13_u16;
    let cx = center_x(ctrl_w);
    write_text_over_art("⟨⟨", theme.fg_muted, cx, cy, 2, frame);
    write_text_over_art(icon, icon_fg, cx + 6, cy, 1, frame);
    write_text_over_art("⟩⟩", theme.fg_muted, cx + 11, cy, 2, frame);
    cy + 1
}

/// Write text over existing content with transparent background.
///
/// ftui's `Buffer::set()` composites via Porter-Duff `SourceOver`:
/// `TRANSPARENT.over(existing_bg) = existing_bg`. The dimmed album
/// art background shows through automatically.
fn write_text_over_art(text: &str, fg: PackedRgba, x: u16, y: u16, max_w: u16, frame: &mut Frame) {
    for (i, ch) in text.chars().enumerate() {
        #[allow(clippy::cast_possible_truncation)]
        let col = i as u16;
        if col >= max_w {
            break;
        }
        // Cell::from_char defaults to bg=TRANSPARENT (alpha=0).
        // Buffer::set composites: TRANSPARENT.over(art_bg) = art_bg.
        frame
            .buffer
            .set(x + col, y, Cell::from_char(ch).with_fg(fg));
    }
}

/// Write a ━●━ progress bar with transparent background.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn write_progress_over_art(
    ratio: f64,
    theme: &Theme,
    x: u16,
    y: u16,
    width: u16,
    frame: &mut Frame,
) {
    let filled = (f64::from(width) * ratio).round() as u16;
    let knob_pos = filled.min(width.saturating_sub(1));

    for col in 0..width {
        let (ch, fg) = if col == knob_pos {
            ('●', theme.fg_primary)
        } else if col < filled {
            ('━', theme.progress_bar)
        } else {
            ('━', theme.progress_bar_bg)
        };
        frame
            .buffer
            .set(x + col, y, Cell::from_char(ch).with_fg(fg));
    }
}

/// Render the metadata section of the hero now-playing view.
///
/// `area` is the inset region for text layout; `panel_area` is the full
/// panel (no inset). The spectrum uses `panel_area` to render edge-to-edge.
///
/// Layout with generous spacing:
/// ```text
/// T R A C K  N A M E          (big text, 3 rows)
///                              (spacer, 2 rows)
/// Artist Name                 (1 row, accent)
/// Album Name                  (1 row, muted italic)
///                              (spacer, 2 rows)
/// ━━━━━━━━━●━━━━━━━━━━━━      (progress, 1 row)
/// 1:23              3:45      (time labels, 1 row)
///                              (spacer, 1 row)
///    ⟨⟨    ▶    ⟩⟩  vol · sh  (controls + status, 1 row, centered)
///                              (spacer, 2 rows)
/// ▓▓▓▒▒░░░▓▓▓▒▒░░░▓▓▓▒▒░░░  (spectrum, edge-to-edge, to bottom)
/// ```
fn render_hero_metadata(
    state: &PlayState,
    display_progress: Duration,
    theme: &Theme,
    spectrum: &SpectrumState<'_>,
    area: Rect,
    panel_area: Rect,
    frame: &mut Frame,
) {
    if area.is_empty() {
        return;
    }

    let has_visible_spectrum = spectrum.bands.iter().any(|&v| v > 0.001);
    let has_spectrum = has_visible_spectrum && area.height > 16;

    // Big text only when the full title fits without truncation.
    let title_text = state.track.as_ref().map_or("", |t| t.name.as_str());
    let big_w = big_text::big_text_width(title_text);
    let use_big_text = area.height >= 18 && big_w > 0 && area.width >= big_w;
    let title_height = if use_big_text {
        big_text::BIG_TEXT_HEIGHT
    } else {
        1
    };

    // Adaptive spacing: generous when tall, compact when short.
    let spacer_lg = if area.height >= 24 { 2 } else { 1 };
    let spacer_sm = 1_u16;

    let mut constraints: Vec<Constraint> = vec![
        Constraint::Fixed(title_height), // [0] title
        Constraint::Fixed(spacer_lg),    // [1] spacer
        Constraint::Fixed(1),            // [2] artist
        Constraint::Fixed(1),            // [3] album
        Constraint::Fixed(spacer_lg),    // [4] spacer
        Constraint::Fixed(1),            // [5] progress ━●━
        Constraint::Fixed(1),            // [6] time labels
        Constraint::Fixed(spacer_sm),    // [7] spacer
        Constraint::Fixed(1),            // [8] controls
    ];

    if has_spectrum {
        constraints.push(Constraint::Fixed(spacer_lg)); // [9] spacer
        constraints.push(Constraint::Min(3)); // [10] spectrum
    } else {
        constraints.push(Constraint::Min(0)); // [9] absorb remaining
        constraints.push(Constraint::Fixed(0)); // [10] no spectrum
    }

    let c = Flex::vertical().constraints(constraints).split(area);

    // [0] Track title.
    match state.track {
        Some(ref track) => {
            if use_big_text {
                big_text::render_truncated(
                    &track.name,
                    c[0].x,
                    c[0].y,
                    c[0].width,
                    theme.fg_primary,
                    frame,
                );
            } else {
                Paragraph::new(Line::from(Span::styled(&track.name, theme.track_name())))
                    .render(c[0], frame);
            }

            // [2] Artist.
            let artists = format_artists(&track.artists);
            Paragraph::new(Line::from(Span::styled(&artists, theme.artist()))).render(c[2], frame);

            // [3] Album — muted, italic.
            Paragraph::new(Line::from(Span::styled(
                &track.album.name,
                theme.album_hero(),
            )))
            .render(c[3], frame);
        }
        None => {
            Paragraph::new(Line::from(Span::styled("No track", theme.muted()))).render(c[0], frame);
        }
    }

    // [5] Progress bar — custom ━●━ style.
    // [6] Time labels.
    render_progress_bar(state, display_progress, theme, c[5], frame);
    render_time_labels(state, display_progress, theme, c[6], frame);

    // [8] Transport controls + status badges (centered).
    render_controls(state, theme, c[8], frame);

    // [10] Braille spectrum fills remaining space, edge-to-edge.
    //
    // The flex layout positions the spectrum start (c[10].y) within the
    // inset area, but the spectrum renders using the full panel width
    // and extends to the panel bottom for a seamless edge-to-edge look.
    if has_spectrum && c[10].height >= 2 {
        let spectrum_area = Rect::new(
            panel_area.x,
            c[10].y,
            panel_area.width,
            panel_area.bottom().saturating_sub(c[10].y),
        );
        render_spectrum(spectrum, theme, spectrum_area, frame);
    }
}

/// Render the custom progress bar: `━━━━━━━━━━●━━━━━━━━━━`.
///
/// Filled portion uses `theme.progress_bar`, unfilled uses
/// `theme.progress_bar_bg`, knob uses `theme.fg_primary`.
fn render_progress_bar(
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

    let w = area.width;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let filled = (f64::from(w) * ratio).round() as u16;
    let knob_pos = filled.min(w.saturating_sub(1));

    for col in 0..w {
        let x = area.x + col;
        if col == knob_pos {
            frame
                .buffer
                .set(x, area.y, Cell::from_char('●').with_fg(theme.fg_primary));
        } else if col < filled {
            frame
                .buffer
                .set(x, area.y, Cell::from_char('━').with_fg(theme.progress_bar));
        } else {
            frame.buffer.set(
                x,
                area.y,
                Cell::from_char('━').with_fg(theme.progress_bar_bg),
            );
        }
    }
}

/// Render time labels: elapsed left-aligned, total right-aligned.
fn render_time_labels(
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
    let elapsed_str = format_duration(display_progress);
    let total_str = format_duration(total);
    let elapsed_w = super::text_width(elapsed_str.len());
    let total_w = super::text_width(total_str.len());

    // Left: elapsed.
    Paragraph::new(elapsed_str.as_str())
        .style(theme.progress_time())
        .render(Rect::new(area.x, area.y, elapsed_w, 1), frame);

    // Right: total.
    let total_x = area.right().saturating_sub(total_w);
    if total_x > area.x + elapsed_w {
        Paragraph::new(total_str.as_str())
            .style(theme.progress_time())
            .render(Rect::new(total_x, area.y, total_w, 1), frame);
    }
}

/// Render transport controls and status indicators.
///
/// ```text
/// ⟨⟨    ▶    ⟩⟩         vol 75  shuffle  repeat all
/// ```
///
/// The play/pause icon (`▶`/`‖`) is centered between the skip glyphs.
fn render_controls(state: &PlayState, theme: &Theme, area: Rect, frame: &mut Frame) {
    if area.is_empty() {
        return;
    }

    let (icon, style) = match state.status {
        PlaybackStatus::Playing => ("▶", theme.playing()),
        PlaybackStatus::Paused => ("‖", theme.paused()),
    };

    let mut spans: Vec<Span<'_>> = vec![
        Span::styled("⟨⟨", Style::new().fg(theme.fg_muted)),
        Span::raw("    "),
        Span::styled(icon, style),
        Span::raw("    "),
        Span::styled("⟩⟩", Style::new().fg(theme.fg_muted)),
    ];

    // Status indicators — subtle, after transport controls.
    spans.push(Span::styled(
        format!("      vol {}", state.volume),
        theme.status_badge(),
    ));

    if state.shuffle == ShuffleState::On {
        spans.push(Span::raw("  "));
        spans.push(Span::styled("shuffle", theme.status_badge_active()));
    }

    match state.repeat {
        RepeatMode::Off => {}
        RepeatMode::Track => {
            spans.push(Span::raw("  "));
            spans.push(Span::styled("repeat track", theme.status_badge_active()));
        }
        RepeatMode::Context => {
            spans.push(Span::raw("  "));
            spans.push(Span::styled("repeat all", theme.status_badge_active()));
        }
    }

    Paragraph::new(Line::from_spans(spans)).render(area, frame);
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

/// Clamp and round an `f64` into an `i32` range.
fn f64_to_i32(val: f64, min: i32, max: i32) -> i32 {
    let clamped = val.round().clamp(f64::from(min), f64::from(max));
    #[allow(clippy::cast_possible_truncation)]
    let result = clamped as i32;
    result
}
