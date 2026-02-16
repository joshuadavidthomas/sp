// Visualization prototype
//
// Animated visualizations using terminal rendering tricks:
//   1. Spectrum bars — bouncing EQ using block characters (▁▂▃▄▅▆▇█)
//   2. Waveform — braille canvas sine wave that morphs over time
//   3. Plasma — animated wave interference backdrop
//   4. Combined — spectrum + waveform in a now-playing context
//
// Keys:
//   1-4 — switch views
//   q   — quit
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::cast_lossless,
    clippy::many_single_char_names,
    clippy::needless_range_loop,
    clippy::manual_midpoint
)]

use std::time::Duration;

use ftui::Cmd;
use ftui::Event;
use ftui::KeyCode;
use ftui::Model;
use ftui::core::geometry::Rect;
use ftui::render::cell::Cell;
use ftui::render::cell::PackedRgba;
use ftui::render::frame::Frame;
use ftui::style::Style;
use ftui::style::StyleFlags;
use ftui::text::Line;
use ftui::text::Span;
use ftui::widgets::Widget;
use ftui::widgets::paragraph::Paragraph;

const GREEN: PackedRgba = PackedRgba::rgb(30, 215, 96);
const WHITE: PackedRgba = PackedRgba::rgb(255, 255, 255);

const SECONDARY: PackedRgba = PackedRgba::rgb(170, 170, 170);
const MUTED: PackedRgba = PackedRgba::rgb(100, 100, 100);
const DIM: PackedRgba = PackedRgba::rgb(50, 50, 50);
const DEEP_BG: PackedRgba = PackedRgba::rgb(18, 18, 24);

const SPARK_CHARS: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Spectrum,
    Waveform,
    Plasma,
    PlayerA,
    PlayerB,
    PlayerC,
}

#[derive(Debug)]
enum Msg {
    Tick,
    SetView(View),
    Quit,
    Ignored,
}

impl From<Event> for Msg {
    fn from(event: Event) -> Self {
        match event {
            Event::Tick => Msg::Tick,
            Event::Key(key) => match key.code {
                KeyCode::Char('q') => Msg::Quit,
                KeyCode::Char('1') => Msg::SetView(View::Spectrum),
                KeyCode::Char('2') => Msg::SetView(View::Waveform),
                KeyCode::Char('3') => Msg::SetView(View::Plasma),
                KeyCode::Char('4') => Msg::SetView(View::PlayerA),
                KeyCode::Char('5') => Msg::SetView(View::PlayerB),
                KeyCode::Char('6') => Msg::SetView(View::PlayerC),
                _ => Msg::Ignored,
            },
            _ => Msg::Ignored,
        }
    }
}

struct Proto {
    view: View,
    tick: u64,
    // Smoothed bar heights for the spectrum (for decay/bounce)
    bar_heights: Vec<f64>,
}

impl Model for Proto {
    type Message = Msg;

    fn init(&mut self) -> Cmd<Msg> {
        Cmd::tick(Duration::from_millis(33)) // ~30fps
    }

    fn update(&mut self, msg: Msg) -> Cmd<Msg> {
        match msg {
            Msg::Tick => {
                self.tick += 1;
                self.update_spectrum();
            }
            Msg::SetView(v) => self.view = v,
            Msg::Quit => return Cmd::quit(),
            Msg::Ignored => {}
        }
        Cmd::none()
    }

    fn view(&self, frame: &mut Frame) {
        frame.cursor_visible = false;
        let area = Rect::new(0, 0, frame.width(), frame.height());
        fill_bg(area, frame, DEEP_BG);

        match self.view {
            View::Spectrum => self.view_spectrum(area, frame),
            View::Waveform => self.view_waveform(area, frame),
            View::Plasma => self.view_plasma(area, frame),
            View::PlayerA => self.view_player_a(area, frame),
            View::PlayerB => self.view_player_b(area, frame),
            View::PlayerC => self.view_player_c(area, frame),
        }

        // Help bar
        let help_y = area.bottom().saturating_sub(1);
        Paragraph::new("1 spectrum  2 waveform  3 plasma  4-6 players  q quit")
            .style(Style::new().fg(DIM))
            .render(Rect::new(2, help_y, area.width.saturating_sub(4), 1), frame);
    }
}

impl Proto {
    fn update_spectrum(&mut self) {
        let t = self.tick as f64 * 0.1;
        let num_bars = self.bar_heights.len().max(32);
        self.bar_heights.resize(num_bars, 0.0);

        for (i, h) in self.bar_heights.iter_mut().enumerate() {
            // Each bar gets its own unique set of oscillation frequencies
            // derived from its index — no spatial correlation between neighbors.
            // Use prime-ish multipliers so bars don't sync up.
            let seed = i as f64;
            let target = ((t * (1.7 + seed * 0.13)).sin() * 0.3
                + (t * (2.3 + seed * 0.07)).sin() * 0.25
                + (t * (3.1 + seed * 0.19)).cos() * 0.2
                + (t * (0.9 + seed * 0.11)).sin() * 0.15
                + 0.4)
                .clamp(0.0, 1.0);

            // Smooth: rise fast, decay slow
            if target > *h {
                *h = *h * 0.3 + target * 0.7; // fast attack
            } else {
                *h = *h * 0.92 + target * 0.08; // slow decay
            }
        }
    }

    // View 1: Spectrum bars
    fn view_spectrum(&self, area: Rect, frame: &mut Frame) {
        let pad = 4_u16;
        let mut y = pad;
        let w = area.width.saturating_sub(pad * 2);

        Paragraph::new("Spectrum — block character EQ visualizer")
            .style(Style::new().fg(MUTED))
            .render(Rect::new(pad, y, w, 1), frame);
        y += 2;

        let bar_area_h = area.height.saturating_sub(y + 4);
        let num_bars = self.bar_heights.len().min(32);
        let bar_gap = 1_u16; // gap between bars
        let bar_w =
            ((w as usize).saturating_sub(num_bars.saturating_sub(1) * bar_gap as usize)) / num_bars;
        let bar_w = (bar_w as u16).max(1);

        for i in 0..num_bars {
            let h = self.bar_heights.get(i).copied().unwrap_or(0.0);
            let bar_h = (h * bar_area_h as f64) as u16;
            let bar_x = pad + i as u16 * (bar_w + bar_gap);

            for row in 0..bar_area_h {
                let cell_y = y + bar_area_h - 1 - row;

                if row < bar_h {
                    let ratio = row as f64 / bar_area_h as f64;
                    let r = (30.0 + ratio * 100.0) as u8;
                    let g = (215.0 - ratio * 60.0) as u8;
                    let b = (96.0 - ratio * 50.0) as u8;
                    let color = PackedRgba::rgb(r, g, b);

                    let ch = if row + 1 == bar_h { '▄' } else { '█' };
                    for bx in 0..bar_w {
                        frame.buffer.set(
                            bar_x + bx,
                            cell_y,
                            Cell::from_char(ch).with_fg(color).with_bg(DEEP_BG),
                        );
                    }
                }
            }
        }
    }

    // View 2: Waveform using braille characters
    fn view_waveform(&self, area: Rect, frame: &mut Frame) {
        let pad = 4_u16;
        let mut y = pad;
        let w = area.width.saturating_sub(pad * 2);

        Paragraph::new("Waveform — standing wave that morphs in place")
            .style(Style::new().fg(MUTED))
            .render(Rect::new(pad, y, w, 1), frame);
        y += 2;

        let wave_h = area.height.saturating_sub(y + 6);
        let t = self.tick as f64 * 0.08;

        // Braille grid: each cell is 2 dots wide × 4 dots tall
        let dots_w = w as usize * 2;
        let dots_h = wave_h as usize * 4;
        let mut dots = vec![vec![false; dots_w]; dots_h];

        // Standing wave: amplitude modulates over time, shape stays in place.
        // sin(spatial) * sin(temporal) — nodes stay fixed, antinodes breathe.
        for dx in 0..dots_w {
            let x_norm = dx as f64 / dots_w as f64;
            let pi = std::f64::consts::PI;

            // Standing wave: spatial shape fixed, amplitude breathes
            let wave1 = (x_norm * 4.0 * pi).sin() * (t * 1.3).sin();
            // Second harmonic, different temporal frequency
            let wave2 = (x_norm * 8.0 * pi).sin() * (t * 2.1).sin() * 0.3;
            // Third harmonic for texture
            let wave3 = (x_norm * 12.0 * pi).sin() * (t * 0.7).cos() * 0.15;

            let combined = (wave1 + wave2 + wave3).clamp(-1.0, 1.0);
            let dy = ((combined + 1.0) / 2.0 * (dots_h - 1) as f64) as usize;

            if dy < dots_h {
                dots[dy][dx] = true;
                if dy > 0 {
                    dots[dy - 1][dx] = true;
                }
                if dy + 1 < dots_h {
                    dots[dy + 1][dx] = true;
                }
            }
        }

        // Render braille
        render_braille(&dots, pad, y, w, wave_h, GREEN, frame);

        // Center line (dim)
        let center_y = y + wave_h / 2;
        for x in pad..pad + w {
            if let Some(cell) = frame.buffer.get(x, center_y)
                && cell.content.as_char() == Some(' ')
            {
                frame.buffer.set(
                    x,
                    center_y,
                    Cell::from_char('·').with_fg(DIM).with_bg(DEEP_BG),
                );
            }
        }
    }

    // View 3: Plasma wave interference
    fn view_plasma(&self, area: Rect, frame: &mut Frame) {
        let pad = 2_u16;
        let y = pad;
        let w = area.width.saturating_sub(pad * 2);
        let h = area.height.saturating_sub(pad + 3);

        Paragraph::new("Plasma — wave interference pattern")
            .style(Style::new().fg(MUTED))
            .render(Rect::new(pad, area.bottom().saturating_sub(3), w, 1), frame);

        let t = self.tick as f64 * 0.05;

        for cy in 0..h {
            for cx in 0..w {
                let nx = cx as f64 / w as f64 * 6.0;
                let ny = cy as f64 / h as f64 * 6.0;

                let v1 = (nx * 1.5 + t).sin();
                let v2 = (ny * 1.8 + t * 0.8).sin();
                let v3 = ((nx + ny) * 1.2 + t * 0.6).sin();
                let v4 = ((nx * nx + ny * ny).sqrt() * 2.0 - t * 1.2).sin();

                let val = (v1 + v2 + v3 + v4 + 4.0) / 8.0; // 0..1

                // Map to color: deep purple → green → bright
                let r = (val * 80.0) as u8;
                let g = (30.0 + val * 185.0) as u8;
                let b = (60.0 + (1.0 - val) * 120.0) as u8;
                let color = PackedRgba::rgb(r, g, b);

                // Use half-block to double vertical resolution
                // Process in pairs of rows
                if cy % 2 == 0 && cy + 1 < h {
                    let nx2 = cx as f64 / w as f64 * 6.0;
                    let ny2 = (cy + 1) as f64 / h as f64 * 6.0;
                    let v1b = (nx2 * 1.5 + t).sin();
                    let v2b = (ny2 * 1.8 + t * 0.8).sin();
                    let v3b = ((nx2 + ny2) * 1.2 + t * 0.6).sin();
                    let v4b = ((nx2 * nx2 + ny2 * ny2).sqrt() * 2.0 - t * 1.2).sin();
                    let val2 = (v1b + v2b + v3b + v4b + 4.0) / 8.0;

                    let r2 = (val2 * 80.0) as u8;
                    let g2 = (30.0 + val2 * 185.0) as u8;
                    let b2 = (60.0 + (1.0 - val2) * 120.0) as u8;
                    let color2 = PackedRgba::rgb(r2, g2, b2);

                    frame.buffer.set(
                        pad + cx,
                        y + cy / 2,
                        Cell::from_char('▀').with_fg(color).with_bg(color2),
                    );
                }
            }
        }
    }

    // Shared: render progress bar with time and controls on one line
    fn render_progress_controls(&self, x: u16, y: u16, bar_w: u16, frame: &mut Frame) {
        let progress = (self.tick as f64 * 0.003) % 1.0;
        let filled = (bar_w as f64 * progress) as u16;
        let elapsed_secs = (355.0 * progress) as u32;
        let elapsed = format!("{}:{:02}", elapsed_secs / 60, elapsed_secs % 60);

        // ⟨⟨  ▶  ⟩⟩   0:00 ━━━━━●━━━━ 5:55
        let controls = Line::from_spans(vec![
            Span::styled("⟨⟨", Style::new().fg(SECONDARY)),
            Span::styled("  ", Style::new()),
            Span::styled("▶", Style::new().fg(WHITE).attrs(StyleFlags::BOLD)),
            Span::styled("  ", Style::new()),
            Span::styled("⟩⟩", Style::new().fg(SECONDARY)),
        ]);
        Paragraph::new(controls).render(Rect::new(x, y, 9, 1), frame);

        let time_x = x + 12;
        Paragraph::new(Line::from(Span::styled(&elapsed, Style::new().fg(MUTED))))
            .render(Rect::new(time_x, y, 5, 1), frame);

        let bar_x = time_x + 6;
        for bx in bar_x..bar_x + filled {
            frame
                .buffer
                .set(bx, y, Cell::from_char('━').with_fg(GREEN).with_bg(DEEP_BG));
        }
        for bx in bar_x + filled..bar_x + bar_w {
            frame
                .buffer
                .set(bx, y, Cell::from_char('━').with_fg(DIM).with_bg(DEEP_BG));
        }
        if filled > 0 && filled < bar_w {
            frame.buffer.set(
                bar_x + filled,
                y,
                Cell::from_char('●').with_fg(WHITE).with_bg(DEEP_BG),
            );
        }

        let total_x = bar_x + bar_w + 1;
        Paragraph::new(Line::from(Span::styled("5:55", Style::new().fg(MUTED))))
            .render(Rect::new(total_x, y, 5, 1), frame);
    }

    // Shared: render sparkline spectrum
    fn render_sparkline(&self, x: u16, y: u16, w: u16, frame: &mut Frame) {
        let spark_w = w.min(self.bar_heights.len() as u16);
        let spark_line = Line::from_spans(
            (0..spark_w as usize)
                .map(|i| {
                    let h = self.bar_heights.get(i).copied().unwrap_or(0.0);
                    let idx = (h * 8.0).round().clamp(0.0, 8.0) as usize;
                    let r = (30.0 + h * 100.0) as u8;
                    let g = (215.0 - h * 60.0) as u8;
                    let b = (96.0 - h * 50.0) as u8;
                    Span::styled(
                        String::from(SPARK_CHARS[idx]),
                        Style::new().fg(PackedRgba::rgb(r, g, b)),
                    )
                })
                .collect::<Vec<_>>(),
        );
        Paragraph::new(spark_line).render(Rect::new(x, y, spark_w, 1), frame);
    }

    // Shared: render standing waveform
    fn render_waveform(&self, x: u16, y: u16, w: u16, h: u16, frame: &mut Frame) {
        if h < 2 {
            return;
        }
        let t = self.tick as f64 * 0.08;
        let dots_w = w as usize * 2;
        let dots_h = h as usize * 4;
        let mut dots = vec![vec![false; dots_w]; dots_h];

        for dx in 0..dots_w {
            let x_norm = dx as f64 / dots_w as f64;
            let pi = std::f64::consts::PI;
            let wave = (x_norm * 4.0 * pi).sin() * (t * 1.3).sin();
            let harmonic = (x_norm * 8.0 * pi).sin() * (t * 2.1).sin() * 0.3;
            let combined = (wave + harmonic).clamp(-1.0, 1.0);
            let dy = ((combined + 1.0) / 2.0 * (dots_h - 1) as f64) as usize;

            if dy < dots_h {
                dots[dy][dx] = true;
                if dy > 0 {
                    dots[dy - 1][dx] = true;
                }
            }
        }

        render_braille(&dots, x, y, w, h, GREEN, frame);
    }

    // Shared: render EQ bars
    fn render_eq_bars(&self, x: u16, y: u16, w: u16, h: u16, frame: &mut Frame) {
        let num_bars = 32.min(self.bar_heights.len());
        let bar_gap = 1_u16;
        let bar_w =
            ((w as usize).saturating_sub(num_bars.saturating_sub(1) * bar_gap as usize)) / num_bars;
        let bar_w = (bar_w as u16).max(1);

        for i in 0..num_bars {
            let bh = self.bar_heights.get(i).copied().unwrap_or(0.0);
            let bar_h = (bh * h as f64) as u16;
            let bar_x = x + i as u16 * (bar_w + bar_gap);

            for row in 0..h {
                let cell_y = y + h - 1 - row;
                if row < bar_h {
                    let ratio = row as f64 / h as f64;
                    let r = (30.0 + ratio * 100.0) as u8;
                    let g = (215.0 - ratio * 60.0) as u8;
                    let b = (96.0 - ratio * 50.0) as u8;
                    let color = PackedRgba::rgb(r, g, b);
                    let ch = if row + 1 == bar_h { '▄' } else { '█' };
                    for bx in 0..bar_w {
                        frame.buffer.set(
                            bar_x + bx,
                            cell_y,
                            Cell::from_char(ch).with_fg(color).with_bg(DEEP_BG),
                        );
                    }
                }
            }
        }
    }

    // Player A: big title + sparkline + progress + waveform
    fn view_player_a(&self, area: Rect, frame: &mut Frame) {
        let pad = 6_u16;
        let w = area.width.saturating_sub(pad * 2);
        let mut y = 3_u16;

        render_big_text("BOHEMIAN RHAPSODY", pad, y, WHITE, frame);
        y += 5;

        Paragraph::new(Line::from_spans(vec![
            Span::styled("Queen", Style::new().fg(SECONDARY).attrs(StyleFlags::BOLD)),
            Span::styled("  ·  ", Style::new().fg(DIM)),
            Span::styled(
                "A Night at the Opera",
                Style::new().fg(MUTED).attrs(StyleFlags::ITALIC),
            ),
        ]))
        .render(Rect::new(pad, y, w, 1), frame);
        y += 3;

        self.render_sparkline(pad, y, w, frame);
        y += 2;

        let bar_w = w.min(50);
        self.render_progress_controls(pad, y, bar_w, frame);
        y += 3;

        let wave_h = area.height.saturating_sub(y + 3);
        self.render_waveform(pad, y, w, wave_h, frame);
    }

    // Player B: centered minimal — big title + controls, nothing else
    fn view_player_b(&self, area: Rect, frame: &mut Frame) {
        let w = area.width;
        let cy = area.height / 2;

        let title = "BOHEMIAN RHAPSODY";
        let title_w = title.len() as u16 * 4;
        let title_x = w.saturating_sub(title_w) / 2;
        render_big_text(title, title_x, cy.saturating_sub(6), WHITE, frame);

        let meta = "Queen  ·  A Night at the Opera";
        let meta_x = w.saturating_sub(meta.len() as u16) / 2;
        Paragraph::new(Line::from_spans(vec![
            Span::styled("Queen", Style::new().fg(SECONDARY).attrs(StyleFlags::BOLD)),
            Span::styled("  ·  ", Style::new().fg(DIM)),
            Span::styled(
                "A Night at the Opera",
                Style::new().fg(MUTED).attrs(StyleFlags::ITALIC),
            ),
        ]))
        .render(
            Rect::new(meta_x, cy.saturating_sub(1), w.saturating_sub(meta_x), 1),
            frame,
        );

        let bar_w = w.min(50);
        let bar_x = w.saturating_sub(bar_w + 24) / 2;
        self.render_progress_controls(bar_x, cy + 2, bar_w, frame);
    }

    // Player C: play button art + compact info + EQ bars
    fn view_player_c(&self, area: Rect, frame: &mut Frame) {
        let pad = 6_u16;
        let w = area.width.saturating_sub(pad * 2);
        let mut y = 3_u16;

        Paragraph::new(Line::from(Span::styled(
            "Bohemian Rhapsody",
            Style::new().fg(WHITE).attrs(StyleFlags::BOLD),
        )))
        .render(Rect::new(pad, y, w, 1), frame);
        y += 1;

        Paragraph::new(Line::from_spans(vec![
            Span::styled("Queen", Style::new().fg(SECONDARY)),
            Span::styled("  ·  ", Style::new().fg(DIM)),
            Span::styled(
                "A Night at the Opera",
                Style::new().fg(MUTED).attrs(StyleFlags::ITALIC),
            ),
        ]))
        .render(Rect::new(pad, y, w, 1), frame);
        y += 3;

        // Block-art play button
        let play_lines = [
            "▓▓░       ",
            "▓▓▓▓░     ",
            "▓▓▓▓▓▓░   ",
            "▓▓▓▓▓▓▓▓░ ",
            "▓▓▓▓▓▓░   ",
            "▓▓▓▓░     ",
            "▓▓░       ",
        ];
        for (i, line) in play_lines.iter().enumerate() {
            for (j, ch) in line.chars().enumerate() {
                let color = match ch {
                    '▓' => GREEN,
                    '░' => PackedRgba::rgb(20, 140, 60),
                    _ => continue,
                };
                frame.buffer.set(
                    pad + j as u16,
                    y + i as u16,
                    Cell::from_char(ch).with_fg(color).with_bg(DEEP_BG),
                );
            }
        }

        // Info right of play button
        let info_x = pad + 14;
        Paragraph::new(Line::from(Span::styled(
            "Now Playing",
            Style::new().fg(GREEN).attrs(StyleFlags::BOLD),
        )))
        .render(Rect::new(info_x, y + 1, w.saturating_sub(16), 1), frame);

        let bar_w = w.saturating_sub(18).min(50);
        self.render_progress_controls(info_x, y + 3, bar_w, frame);

        self.render_sparkline(info_x, y + 5, w.saturating_sub(16), frame);

        y += 9;

        // EQ bars fill the rest
        let eq_h = area.height.saturating_sub(y + 3);
        self.render_eq_bars(pad, y, w, eq_h, frame);
    }
}

/// Render a dot grid as braille characters.
/// Each terminal cell = 2 dots wide × 4 dots tall.
// 3×5 pixel font — each letter is 3 columns × 5 rows of on/off pixels.
fn glyph(ch: char) -> [u8; 5] {
    match ch.to_ascii_uppercase() {
        'A' => [0b010, 0b101, 0b111, 0b101, 0b101],
        'B' => [0b110, 0b101, 0b110, 0b101, 0b110],
        'C' => [0b011, 0b100, 0b100, 0b100, 0b011],
        'D' => [0b110, 0b101, 0b101, 0b101, 0b110],
        'E' => [0b111, 0b100, 0b110, 0b100, 0b111],
        'F' => [0b111, 0b100, 0b110, 0b100, 0b100],
        'G' => [0b011, 0b100, 0b101, 0b101, 0b011],
        'H' => [0b101, 0b101, 0b111, 0b101, 0b101],
        'I' => [0b111, 0b010, 0b010, 0b010, 0b111],
        'J' => [0b001, 0b001, 0b001, 0b101, 0b010],
        'K' => [0b101, 0b110, 0b100, 0b110, 0b101],
        'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
        'M' | 'N' => [0b101, 0b111, 0b111, 0b101, 0b101],
        'O' | '0' => [0b010, 0b101, 0b101, 0b101, 0b010],
        'P' => [0b110, 0b101, 0b110, 0b100, 0b100],
        'Q' => [0b010, 0b101, 0b101, 0b110, 0b011],
        'R' => [0b110, 0b101, 0b110, 0b101, 0b101],
        'S' => [0b011, 0b100, 0b010, 0b001, 0b110],
        'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
        'U' => [0b101, 0b101, 0b101, 0b101, 0b010],
        'V' => [0b101, 0b101, 0b101, 0b010, 0b010],
        'W' => [0b101, 0b101, 0b111, 0b111, 0b101],
        'X' => [0b101, 0b101, 0b010, 0b101, 0b101],
        'Y' => [0b101, 0b101, 0b010, 0b010, 0b010],
        'Z' => [0b111, 0b001, 0b010, 0b100, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b110, 0b001, 0b010, 0b100, 0b111],
        '3' => [0b110, 0b001, 0b010, 0b001, 0b110],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b110, 0b001, 0b110],
        '6' => [0b011, 0b100, 0b110, 0b101, 0b010],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b010, 0b101, 0b010, 0b101, 0b010],
        '9' => [0b010, 0b101, 0b011, 0b001, 0b110],
        ':' => [0b000, 0b010, 0b000, 0b010, 0b000],
        '·' | '.' => [0b000, 0b000, 0b000, 0b000, 0b010],
        _ => [0b000, 0b000, 0b000, 0b000, 0b000],
    }
}

fn render_big_text(text: &str, x: u16, y: u16, fg: PackedRgba, frame: &mut Frame) {
    let mut cx = x;
    for ch in text.chars() {
        let g = glyph(ch);
        for term_row in 0..3_u16 {
            let top_row = (term_row * 2) as usize;
            let bot_row = top_row + 1;
            for col in 0..3_u16 {
                let bit = 0b100 >> col;
                let top_on = g.get(top_row).is_some_and(|r| r & bit != 0);
                let bot_on = g.get(bot_row).is_some_and(|r| r & bit != 0);

                let (ch_out, fg_out, bg_out) = match (top_on, bot_on) {
                    (true, true) => ('█', fg, DEEP_BG),
                    (true, false) => ('▀', fg, DEEP_BG),
                    (false, true) => ('▄', fg, DEEP_BG),
                    (false, false) => (' ', DEEP_BG, DEEP_BG),
                };
                frame.buffer.set(
                    cx + col,
                    y + term_row,
                    Cell::from_char(ch_out).with_fg(fg_out).with_bg(bg_out),
                );
            }
        }
        cx += 4;
    }
}

fn render_braille(
    dots: &[Vec<bool>],
    x_offset: u16,
    y_offset: u16,
    term_w: u16,
    term_h: u16,
    color: PackedRgba,
    frame: &mut Frame,
) {
    let dots_h = dots.len();
    let dots_w = if dots_h > 0 { dots[0].len() } else { 0 };

    for ty in 0..term_h {
        for tx in 0..term_w {
            let dx = tx as usize * 2;
            let dy = ty as usize * 4;

            // Braille dot positions:
            // (0,0) (1,0)    bits: 0x01 0x08
            // (0,1) (1,1)          0x02 0x10
            // (0,2) (1,2)          0x04 0x20
            // (0,3) (1,3)          0x40 0x80
            let mut code: u32 = 0;
            let dot = |x: usize, y: usize| -> bool {
                if x < dots_w && y < dots_h {
                    dots[y][x]
                } else {
                    false
                }
            };

            if dot(dx, dy) {
                code |= 0x01;
            }
            if dot(dx, dy + 1) {
                code |= 0x02;
            }
            if dot(dx, dy + 2) {
                code |= 0x04;
            }
            if dot(dx, dy + 3) {
                code |= 0x40;
            }
            if dot(dx + 1, dy) {
                code |= 0x08;
            }
            if dot(dx + 1, dy + 1) {
                code |= 0x10;
            }
            if dot(dx + 1, dy + 2) {
                code |= 0x20;
            }
            if dot(dx + 1, dy + 3) {
                code |= 0x80;
            }

            if code != 0 {
                let braille = char::from_u32(0x2800 + code).unwrap_or(' ');
                frame.buffer.set(
                    x_offset + tx,
                    y_offset + ty,
                    Cell::from_char(braille).with_fg(color).with_bg(DEEP_BG),
                );
            }
        }
    }
}

fn fill_bg(area: Rect, frame: &mut Frame, color: PackedRgba) {
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            frame.buffer.set(x, y, Cell::from_char(' ').with_bg(color));
        }
    }
}

fn main() {
    let model = Proto {
        view: View::Spectrum,
        tick: 0,
        bar_heights: vec![0.0; 80],
    };
    ftui::App::new(model)
        .screen_mode(ftui::ScreenMode::AltScreen)
        .run()
        .expect("failed to run prototype");
}
