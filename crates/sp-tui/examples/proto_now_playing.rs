// Now Playing layout prototype
//
// Throwaway spike exploring layout, typography, and borderless rendering.
// Cycle layouts with 1-3 keys. q to quit.
//
// Layouts:
//   1 — Side-by-side ~40/60, borderless (art left, metadata right)
//   2 — Art above metadata (stacked, centered)
//   3 — Full-width art background with metadata overlay
//
// Album art uses "cover" scaling — maintains aspect ratio, crops excess.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::cast_lossless,
    clippy::similar_names
)]

use std::cell::RefCell;
use std::time::Duration;
use std::time::Instant;

use ftui::Cmd;
use ftui::Event;
use ftui::Frame;
use ftui::KeyCode;
use ftui::Model;
use ftui::PackedRgba;
use ftui::Style;
use ftui::StyleFlags;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::render::cell::Cell;
use ftui::text::Line;
use ftui::text::Span;
use ftui::widgets::Widget;
use ftui::widgets::paragraph::Paragraph;
use ftui::widgets::progress::ProgressBar;
use ftui_extras::canvas::CanvasRef;
use ftui_extras::canvas::Mode;
use ftui_extras::canvas::Painter;

// Colors
const GREEN: PackedRgba = PackedRgba::rgb(30, 215, 96);
const WHITE: PackedRgba = PackedRgba::rgb(255, 255, 255);
const BRIGHT: PackedRgba = PackedRgba::rgb(230, 230, 230);
const SECONDARY: PackedRgba = PackedRgba::rgb(170, 170, 170);
const MUTED: PackedRgba = PackedRgba::rgb(100, 100, 100);
const DIM: PackedRgba = PackedRgba::rgb(60, 60, 60);
const DEEP_BG: PackedRgba = PackedRgba::rgb(18, 18, 24);
const SPEC_LOW: PackedRgba = PackedRgba::rgb(30, 215, 96);
const SPEC_HIGH: PackedRgba = PackedRgba::rgb(255, 100, 200);

// Fake track data
const TRACK_NAME: &str = "Bohemian Rhapsody";
const ARTIST_NAME: &str = "Queen";
const ALBUM_NAME: &str = "A Night at the Opera";
const TRACK_DURATION: Duration = Duration::from_secs(355);

// Fake album art: 64x64 "source image" (square, like real album art)
const ART_SIZE: u16 = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    SideBySide,
    Stacked,
    ArtBackground,
}

impl Layout {
    const ALL: [Self; 3] = [Self::SideBySide, Self::Stacked, Self::ArtBackground];

    fn label(self) -> &'static str {
        match self {
            Self::SideBySide => "1: Side-by-side",
            Self::Stacked => "2: Stacked",
            Self::ArtBackground => "3: Art background",
        }
    }
}

impl std::fmt::Debug for Layout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}

#[derive(Debug)]
enum Msg {
    Tick,
    SetLayout(Layout),
    Quit,
    Ignored,
}

impl From<Event> for Msg {
    fn from(event: Event) -> Self {
        match event {
            Event::Tick => Msg::Tick,
            Event::Key(key) => match key.code {
                KeyCode::Char('q') => Msg::Quit,
                KeyCode::Char('1') => Msg::SetLayout(Layout::SideBySide),
                KeyCode::Char('2') => Msg::SetLayout(Layout::Stacked),
                KeyCode::Char('3') => Msg::SetLayout(Layout::ArtBackground),
                _ => Msg::Ignored,
            },
            _ => Msg::Ignored,
        }
    }
}

struct Proto {
    layout: Layout,
    started: Instant,
    tick: u64,
    spectrum: Vec<f64>,
    spectrum_painter: RefCell<Painter>,
    art_painter: RefCell<Painter>,
}

impl Proto {
    fn progress(&self) -> Duration {
        let elapsed = self.started.elapsed();
        Duration::from_secs(elapsed.as_secs() % TRACK_DURATION.as_secs())
    }

    fn progress_ratio(&self) -> f64 {
        self.progress().as_secs_f64() / TRACK_DURATION.as_secs_f64()
    }
}

impl Model for Proto {
    type Message = Msg;

    fn init(&mut self) -> Cmd<Msg> {
        Cmd::tick(Duration::from_millis(16))
    }

    fn update(&mut self, msg: Msg) -> Cmd<Msg> {
        match msg {
            Msg::Tick => {
                self.tick += 1;
                let t = self.tick as f64 * 0.05;
                for (i, band) in self.spectrum.iter_mut().enumerate() {
                    let phase = t + i as f64 * 0.3;
                    let base = (phase.sin() * 0.5 + 0.5) * 0.6;
                    let energy = (phase * 1.7).cos().abs() * 0.4;
                    *band = (base + energy).clamp(0.0, 1.0);
                }
                Cmd::none()
            }
            Msg::SetLayout(l) => {
                self.layout = l;
                Cmd::none()
            }
            Msg::Quit => Cmd::quit(),
            Msg::Ignored => Cmd::none(),
        }
    }

    fn view(&self, frame: &mut Frame) {
        let area = Rect::new(0, 0, frame.width(), frame.height());
        fill_bg(area, frame, DEEP_BG);

        let rows = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // layout selector
                Constraint::Fixed(1), // spacer
                Constraint::Min(1),   // main content
            ])
            .split(area);

        render_layout_selector(self.layout, rows[0], frame);

        match self.layout {
            Layout::SideBySide => self.view_side_by_side(rows[2], frame),
            Layout::Stacked => self.view_stacked(rows[2], frame),
            Layout::ArtBackground => self.view_art_background(rows[2], frame),
        }
    }
}

impl Proto {
    fn view_side_by_side(&self, area: Rect, frame: &mut Frame) {
        if area.width < 40 || area.height < 10 {
            Paragraph::new("Terminal too small")
                .style(Style::new().fg(MUTED))
                .render(area, frame);
            return;
        }

        let cols = Flex::horizontal()
            .constraints([
                Constraint::Percentage(40.0),
                Constraint::Percentage(60.0),
            ])
            .split(area);

        // Left: album art with cover scaling
        let art_area = cols[0];
        self.render_album_art_cover(art_area, frame);

        // Right: metadata + progress + spectrum
        let padding = Sides::new(2, 2, 1, 3);
        let meta_area = apply_sides(cols[1], padding);

        let meta_rows = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // track name
                Constraint::Fixed(1), // artist
                Constraint::Fixed(1), // album
                Constraint::Fixed(2), // spacer
                Constraint::Fixed(1), // progress bar
                Constraint::Fixed(1), // time + status
                Constraint::Fixed(1), // spacer
                Constraint::Min(3),   // spectrum
                Constraint::Fixed(1), // help
            ])
            .split(meta_area);

        render_track_info(meta_rows[0], meta_rows[1], meta_rows[2], frame);
        self.render_progress(meta_rows[4], frame);
        render_status(meta_rows[5], frame);

        if meta_rows[7].height >= 2 {
            self.render_spectrum(meta_rows[7], frame);
        }

        render_help("q quit  1-3 layouts", meta_rows[8], frame);
    }

    fn view_stacked(&self, area: Rect, frame: &mut Frame) {
        let padding = Sides::new(1, 2, 1, 2);
        let content = apply_sides(area, padding);

        if content.height < 15 {
            Paragraph::new("Terminal too small")
                .style(Style::new().fg(MUTED))
                .render(content, frame);
            return;
        }

        let art_height = content.height.clamp(8, 20);
        let rows = Flex::vertical()
            .constraints([
                Constraint::Fixed(art_height), // art
                Constraint::Fixed(2),          // spacer
                Constraint::Fixed(1),          // track name
                Constraint::Fixed(1),          // artist
                Constraint::Fixed(1),          // album
                Constraint::Fixed(1),          // spacer
                Constraint::Fixed(1),          // progress bar
                Constraint::Fixed(1),          // time + status
                Constraint::Fixed(1),          // spacer
                Constraint::Min(3),            // spectrum
                Constraint::Fixed(1),          // help
            ])
            .split(content);

        // Center the art — use cover scaling within a centered rect
        // HalfBlock has 2:1 pixel ratio (1 col × 2 rows per cell),
        // so a square image in a cell area of W×H covers W × H*2 pixels.
        // To appear square: cell_width = cell_height * 2
        let art_cell_w = (art_height * 2).min(content.width);
        let art_x = content.x + (content.width.saturating_sub(art_cell_w)) / 2;
        let art_area = Rect::new(art_x, rows[0].y, art_cell_w, art_height);
        self.render_album_art_cover(art_area, frame);

        // Center metadata
        let meta_width = content.width.min(60);
        let meta_x = content.x + (content.width.saturating_sub(meta_width)) / 2;
        let center = |row: Rect| Rect::new(meta_x, row.y, meta_width, row.height);

        render_track_info(center(rows[2]), center(rows[3]), center(rows[4]), frame);
        self.render_progress(center(rows[6]), frame);
        render_status(center(rows[7]), frame);

        if rows[9].height >= 2 {
            self.render_spectrum(rows[9], frame);
        }

        render_help("q quit  1-3 layouts", center(rows[10]), frame);
    }

    fn view_art_background(&self, area: Rect, frame: &mut Frame) {
        // Full-screen album art as background
        self.render_album_art_cover(area, frame);

        // Darken for readability
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                if let Some(cell) = frame.buffer.get(x, y) {
                    let mut new_cell = *cell;
                    new_cell.fg = dim_color(cell.fg, 0.4);
                    new_cell.bg = dim_color(cell.bg, 0.25);
                    frame.buffer.set(x, y, new_cell);
                }
            }
        }

        // Metadata in bottom third
        let bottom_h = area.height / 3;
        let bottom_area = Rect::new(
            area.x + 3,
            area.bottom().saturating_sub(bottom_h),
            area.width.saturating_sub(6),
            bottom_h,
        );

        let rows = Flex::vertical()
            .constraints([
                Constraint::Min(0),   // push to bottom
                Constraint::Fixed(1), // track name
                Constraint::Fixed(1), // artist
                Constraint::Fixed(1), // spacer
                Constraint::Fixed(1), // progress
                Constraint::Fixed(1), // status
                Constraint::Fixed(1), // help
            ])
            .split(bottom_area);

        render_track_info(rows[1], rows[2], Rect::default(), frame);
        self.render_progress(rows[4], frame);
        render_status(rows[5], frame);
        render_help("q quit  1-3 layouts", rows[6], frame);
    }

    // Render album art with "cover" scaling.
    // The source is a square image (ART_SIZE × ART_SIZE). We scale it up
    // to fill the destination area completely, cropping the excess rather
    // than stretching. This is CSS `background-size: cover` / `object-fit: cover`.
    fn render_album_art_cover(&self, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        let mut painter = self.art_painter.borrow_mut();
        painter.ensure_for_area(area, Mode::HalfBlock);
        painter.clear();

        // HalfBlock pixel dimensions: 1 col per cell, 2 rows per cell
        let px_w = area.width;
        let px_h = area.height * 2;

        // Cover scaling: find the scale factor that fills the target area
        // completely, then center-crop the source.
        let scale_x = f64::from(ART_SIZE) / f64::from(px_w).max(1.0);
        let scale_y = f64::from(ART_SIZE) / f64::from(px_h).max(1.0);
        // Use the smaller scale so the image overflows (cover), not underflows (contain)
        let scale = scale_x.min(scale_y);

        // How much of the source image is visible at this scale
        let visible_src_w = f64::from(px_w) * scale;
        let visible_src_h = f64::from(px_h) * scale;

        // Center crop offset into the source
        let src_offset_x = (f64::from(ART_SIZE) - visible_src_w) / 2.0;
        let src_offset_y = (f64::from(ART_SIZE) - visible_src_h) / 2.0;

        for py in 0..i32::from(px_h) {
            for px in 0..i32::from(px_w) {
                // Map pixel back to source image coordinates
                let src_x = src_offset_x + f64::from(px) * scale;
                let src_y = src_offset_y + f64::from(py) * scale;
                let color = sample_album_art(src_x, src_y);
                painter.point_colored(px, py, color);
            }
        }

        CanvasRef::from_painter(&painter).render(area, frame);
    }

    fn render_progress(&self, area: Rect, frame: &mut Frame) {
        let progress = self.progress();
        let label = format!(
            "{}  {}",
            format_duration(progress),
            format_duration(TRACK_DURATION)
        );
        ProgressBar::new()
            .ratio(self.progress_ratio())
            .label(&label)
            .style(Style::new().fg(BRIGHT))
            .gauge_style(Style::new().fg(GREEN).bg(DIM))
            .render(area, frame);
    }

    fn render_spectrum(&self, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        let mut painter = self.spectrum_painter.borrow_mut();
        painter.ensure_for_area(area, Mode::Braille);
        painter.clear();

        let (canvas_w, canvas_h) = painter.size();
        let bands = self.spectrum.len().max(1);
        let col_width = (usize::from(canvas_w) / bands).max(1);
        let col_w = i32::try_from(col_width).unwrap_or(i32::MAX);
        let canvas_w_i32 = i32::from(canvas_w);
        let baseline = i32::from(canvas_h) - 1;

        for (i, &val) in self.spectrum.iter().enumerate() {
            let height = (val * f64::from(canvas_h))
                .round()
                .clamp(0.0, f64::from(canvas_h)) as i32;
            let x_start = i32::try_from(i.saturating_mul(col_width)).unwrap_or(i32::MAX);
            let frac = i as f64 / (bands - 1).max(1) as f64;
            let color = lerp_color(SPEC_LOW, SPEC_HIGH, frac);

            for dx in 0..col_w {
                let x_pos = x_start + dx;
                if x_pos >= canvas_w_i32 {
                    break;
                }
                for dy in 0..height {
                    painter.point_colored(x_pos, baseline - dy, color);
                }
            }
        }

        CanvasRef::from_painter(&painter)
            .style(Style::new().fg(GREEN))
            .render(area, frame);
    }
}

// Sample the fake album art at source coordinates (0..ART_SIZE).
// Generates a warm gradient with a diamond pattern — stands in for real art.
fn sample_album_art(sx: f64, sy: f64) -> PackedRgba {
    let fx = (sx / f64::from(ART_SIZE)).clamp(0.0, 1.0);
    let fy = (sy / f64::from(ART_SIZE)).clamp(0.0, 1.0);

    // Warm background gradient (dark brown -> amber)
    let mut r = 40.0 + fx * 80.0 + fy * 60.0;
    let mut g = 20.0 + fx * 40.0 + fy * 30.0;
    let mut b = 15.0 + fx * 20.0;

    // Diamond pattern in center
    let cx = (fx - 0.5).abs();
    let cy = (fy - 0.5).abs();
    let diamond = cx + cy;

    if diamond < 0.25 {
        let t = 1.0 - diamond / 0.25;
        r = (r + t * 180.0).min(255.0);
        g = (g + t * 140.0).min(255.0);
        b = (b + t * 40.0).min(255.0);
    } else if diamond < 0.35 {
        let t = 1.0 - (diamond - 0.25) / 0.1;
        r = (r + t * 120.0).min(255.0);
        g = (g + t * 100.0).min(255.0);
        b = (b + t * 80.0).min(255.0);
    }

    PackedRgba::rgb(r as u8, g as u8, b as u8)
}

fn render_layout_selector(active: Layout, area: Rect, frame: &mut Frame) {
    let spans: Vec<Span> = Layout::ALL
        .iter()
        .flat_map(|&l| {
            let style = if l == active {
                Style::new().fg(GREEN).attrs(StyleFlags::BOLD)
            } else {
                Style::new().fg(MUTED)
            };
            [Span::styled(l.label(), style), Span::raw("  ")]
        })
        .collect();

    Paragraph::new(Line::from_spans(spans)).render(area, frame);
}

fn render_track_info(name_area: Rect, artist_area: Rect, album_area: Rect, frame: &mut Frame) {
    Paragraph::new(Line::from(Span::styled(
        TRACK_NAME,
        Style::new().fg(WHITE).attrs(StyleFlags::BOLD),
    )))
    .render(name_area, frame);

    Paragraph::new(Line::from(Span::styled(
        ARTIST_NAME,
        Style::new().fg(GREEN),
    )))
    .render(artist_area, frame);

    if !album_area.is_empty() {
        Paragraph::new(Line::from(Span::styled(
            ALBUM_NAME,
            Style::new().fg(SECONDARY).attrs(StyleFlags::ITALIC),
        )))
        .render(album_area, frame);
    }
}

fn render_status(area: Rect, frame: &mut Frame) {
    let spans = vec![
        Span::styled("▶", Style::new().fg(GREEN).attrs(StyleFlags::BOLD)),
        Span::raw("  "),
        Span::styled("vol 72", Style::new().fg(BRIGHT)),
        Span::raw("  "),
        Span::styled("shuffle", Style::new().fg(GREEN).attrs(StyleFlags::BOLD)),
        Span::raw("  "),
        Span::styled("repeat all", Style::new().fg(GREEN).attrs(StyleFlags::BOLD)),
    ];
    Paragraph::new(Line::from_spans(spans)).render(area, frame);
}

fn render_help(text: &str, area: Rect, frame: &mut Frame) {
    Paragraph::new(text)
        .style(Style::new().fg(DIM))
        .render(area, frame);
}

fn format_duration(d: Duration) -> String {
    let total = d.as_secs();
    let min = total / 60;
    let sec = total % 60;
    format!("{min}:{sec:02}")
}

fn fill_bg(area: Rect, frame: &mut Frame, color: PackedRgba) {
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            frame.buffer.set(x, y, Cell::from_char(' ').with_bg(color));
        }
    }
}

fn dim_color(c: PackedRgba, factor: f64) -> PackedRgba {
    PackedRgba::rgba(
        (f64::from(c.r()) * factor) as u8,
        (f64::from(c.g()) * factor) as u8,
        (f64::from(c.b()) * factor) as u8,
        c.a(),
    )
}

#[derive(Clone, Copy)]
struct Sides {
    top: u16,
    right: u16,
    bottom: u16,
    left: u16,
}

impl Sides {
    const fn new(top: u16, right: u16, bottom: u16, left: u16) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }
}

fn apply_sides(area: Rect, sides: Sides) -> Rect {
    Rect::new(
        area.x + sides.left,
        area.y + sides.top,
        area.width.saturating_sub(sides.left + sides.right),
        area.height.saturating_sub(sides.top + sides.bottom),
    )
}

fn lerp_color(a: PackedRgba, b: PackedRgba, t: f64) -> PackedRgba {
    let t = t.clamp(0.0, 1.0);
    PackedRgba::rgba(
        lerp_u8(a.r(), b.r(), t),
        lerp_u8(a.g(), b.g(), t),
        lerp_u8(a.b(), b.b(), t),
        lerp_u8(a.a(), b.a(), t),
    )
}

fn lerp_u8(a: u8, b: u8, t: f64) -> u8 {
    let result = f64::from(a) * (1.0 - t) + f64::from(b) * t;
    result.round().clamp(0.0, 255.0) as u8
}

fn main() {
    let app = Proto {
        layout: Layout::SideBySide,
        started: Instant::now(),
        tick: 0,
        spectrum: vec![0.0; 32],
        spectrum_painter: RefCell::new(Painter::new(1, 1, Mode::Braille)),
        art_painter: RefCell::new(Painter::new(1, 1, Mode::HalfBlock)),
    };

    ftui::App::new(app)
        .screen_mode(ftui::ScreenMode::AltScreen)
        .run()
        .expect("failed to run prototype");
}
