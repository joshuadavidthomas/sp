// Typography prototype
//
// What can terminals do beyond plain text? Explores:
//   1. Block-character "big text" (3×5 glyphs using ▀▄█ )
//   2. Color-as-weight hierarchy (bright > secondary > muted > dim)
//   3. Spacing/padding as emphasis
//   4. All ANSI attributes: bold, italic, dim, underline, strikethrough
//
// Keys:
//   1-4 — switch views
//   q   — quit
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::cast_lossless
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
const BRIGHT: PackedRgba = PackedRgba::rgb(230, 230, 230);
const SECONDARY: PackedRgba = PackedRgba::rgb(170, 170, 170);
const MUTED: PackedRgba = PackedRgba::rgb(100, 100, 100);
const DIM: PackedRgba = PackedRgba::rgb(50, 50, 50);
const DEEP_BG: PackedRgba = PackedRgba::rgb(18, 18, 24);

// 3×5 pixel font — each letter is 3 columns × 5 rows of on/off pixels.
// Rendered using half-block chars (▀▄█ ) to pack 2 rows per terminal row,
// so a 5-row glyph takes 3 terminal rows (rows 0+1, 2+3, 4+blank).
// Each entry: [row0, row1, row2, row3, row4] where each u8 has bits for 3 cols.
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
        '!' => [0b010, 0b010, 0b010, 0b000, 0b010],
        '?' => [0b110, 0b001, 0b010, 0b000, 0b010],
        '-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        '\'' => [0b010, 0b010, 0b000, 0b000, 0b000],
        '.' => [0b000, 0b000, 0b000, 0b000, 0b010],
        ',' => [0b000, 0b000, 0b000, 0b010, 0b100],
        ':' => [0b000, 0b010, 0b000, 0b010, 0b000],
        _ => [0b000, 0b000, 0b000, 0b000, 0b000], // space / unknown
    }
}

/// Render big text at (x, y) using half-block characters.
/// Returns the total width consumed (for cursor advancement).
fn render_big_text(text: &str, x: u16, y: u16, fg: PackedRgba, frame: &mut Frame) -> u16 {
    let mut cx = x;
    for ch in text.chars() {
        let g = glyph(ch);
        // 5 pixel rows → 3 terminal rows (row pairs: 0+1, 2+3, 4+blank)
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
        cx += 4; // 3 char width + 1 gap
    }
    cx - x
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    BigText,
    Hierarchy,
    Attributes,
    Combined,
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
                KeyCode::Char('1') => Msg::SetView(View::BigText),
                KeyCode::Char('2') => Msg::SetView(View::Hierarchy),
                KeyCode::Char('3') => Msg::SetView(View::Attributes),
                KeyCode::Char('4') => Msg::SetView(View::Combined),
                _ => Msg::Ignored,
            },
            _ => Msg::Ignored,
        }
    }
}

struct Proto {
    view: View,
}

impl Model for Proto {
    type Message = Msg;

    fn init(&mut self) -> Cmd<Msg> {
        Cmd::tick(Duration::from_millis(100))
    }

    fn update(&mut self, msg: Msg) -> Cmd<Msg> {
        match msg {
            Msg::SetView(v) => self.view = v,
            Msg::Quit => return Cmd::quit(),
            Msg::Tick | Msg::Ignored => {}
        }
        Cmd::none()
    }

    fn view(&self, frame: &mut Frame) {
        frame.cursor_visible = false;
        let area = Rect::new(0, 0, frame.width(), frame.height());
        fill_bg(area, frame, DEEP_BG);

        match self.view {
            View::BigText => Self::view_big_text(area, frame),
            View::Hierarchy => Self::view_hierarchy(area, frame),
            View::Attributes => Self::view_attributes(area, frame),
            View::Combined => Self::view_combined(area, frame),
        }

        // Help bar
        let help_y = area.bottom().saturating_sub(1);
        Paragraph::new("1 big text  2 hierarchy  3 attributes  4 combined  q quit")
            .style(Style::new().fg(DIM))
            .render(Rect::new(2, help_y, area.width.saturating_sub(4), 1), frame);
    }
}

impl Proto {
    // View 1: Big block-character text
    fn view_big_text(area: Rect, frame: &mut Frame) {
        let pad = 4_u16;
        let mut y = pad;

        // Title label
        Paragraph::new("Block-character big text (3x5 glyphs, half-block rendering)")
            .style(Style::new().fg(MUTED))
            .render(
                Rect::new(pad, y, area.width.saturating_sub(pad * 2), 1),
                frame,
            );
        y += 2;

        // Track name — BIG
        render_big_text("BOHEMIAN", pad, y, WHITE, frame);
        y += 4;
        render_big_text("RHAPSODY", pad, y, WHITE, frame);
        y += 5;

        // Artist — normal bold
        Paragraph::new(Line::from(Span::styled(
            "Queen",
            Style::new().fg(SECONDARY).attrs(StyleFlags::BOLD),
        )))
        .render(
            Rect::new(pad, y, area.width.saturating_sub(pad * 2), 1),
            frame,
        );
        y += 1;

        // Album — dim italic
        Paragraph::new(Line::from(Span::styled(
            "A Night at the Opera",
            Style::new().fg(MUTED).attrs(StyleFlags::ITALIC),
        )))
        .render(
            Rect::new(pad, y, area.width.saturating_sub(pad * 2), 1),
            frame,
        );
        y += 3;

        // Big text in accent color
        render_big_text("5:55", pad, y, GREEN, frame);
        y += 4;

        // Big text in muted
        render_big_text("PLAYING", pad, y, DIM, frame);
    }

    // View 2: Color-as-weight hierarchy
    fn view_hierarchy(area: Rect, frame: &mut Frame) {
        let pad = 4_u16;
        let mut y = pad;
        let w = area.width.saturating_sub(pad * 2);

        Paragraph::new("Color and weight hierarchy — no font sizes needed")
            .style(Style::new().fg(MUTED))
            .render(Rect::new(pad, y, w, 1), frame);
        y += 3;

        let levels: &[(&str, &str, PackedRgba, StyleFlags)] = &[
            ("fg_primary", "Bohemian Rhapsody", WHITE, StyleFlags::BOLD),
            (
                "fg_bright",
                "A Night at the Opera",
                BRIGHT,
                StyleFlags::NONE,
            ),
            ("fg_secondary", "Queen", SECONDARY, StyleFlags::NONE),
            ("fg_muted", "1975 · 5:55", MUTED, StyleFlags::NONE),
            ("fg_dim", "Added 3 days ago", DIM, StyleFlags::NONE),
            ("accent", "Now Playing", GREEN, StyleFlags::BOLD),
            ("accent+dim", "Paused", GREEN, StyleFlags::DIM),
        ];

        for (label, example, color, attrs) in levels {
            // Label on left
            Paragraph::new(Line::from(Span::styled(*label, Style::new().fg(DIM))))
                .render(Rect::new(pad, y, 16, 1), frame);

            // Example text
            Paragraph::new(Line::from(Span::styled(
                *example,
                Style::new().fg(*color).attrs(*attrs),
            )))
            .render(Rect::new(pad + 18, y, w.saturating_sub(18), 1), frame);

            y += 2;
        }

        y += 1;

        // Spacing demo
        Paragraph::new("Spacing as emphasis — same color, different padding:")
            .style(Style::new().fg(MUTED))
            .render(Rect::new(pad, y, w, 1), frame);
        y += 2;

        // Tight
        Paragraph::new(Line::from(Span::styled(
            "Tight: no breathing room",
            Style::new().fg(WHITE),
        )))
        .render(Rect::new(pad, y, w, 1), frame);
        y += 1;
        Paragraph::new(Line::from(Span::styled(
            "every line stacked",
            Style::new().fg(SECONDARY),
        )))
        .render(Rect::new(pad, y, w, 1), frame);
        y += 1;
        Paragraph::new(Line::from(Span::styled(
            "feels like a log file",
            Style::new().fg(MUTED),
        )))
        .render(Rect::new(pad, y, w, 1), frame);
        y += 3;

        // Spacious
        Paragraph::new(Line::from(Span::styled(
            "Spacious: room to breathe",
            Style::new().fg(WHITE).attrs(StyleFlags::BOLD),
        )))
        .render(Rect::new(pad + 4, y, w.saturating_sub(4), 1), frame);
        y += 3;
        Paragraph::new(Line::from(Span::styled(
            "generous gaps between elements",
            Style::new().fg(SECONDARY),
        )))
        .render(Rect::new(pad + 4, y, w.saturating_sub(4), 1), frame);
        y += 3;
        Paragraph::new(Line::from(Span::styled(
            "feels intentional, designed",
            Style::new().fg(MUTED),
        )))
        .render(Rect::new(pad + 4, y, w.saturating_sub(4), 1), frame);
    }

    // View 3: All ANSI text attributes
    fn view_attributes(area: Rect, frame: &mut Frame) {
        let pad = 4_u16;
        let mut y = pad;
        let w = area.width.saturating_sub(pad * 2);

        Paragraph::new("Terminal text attributes — what the terminal actually gives us")
            .style(Style::new().fg(MUTED))
            .render(Rect::new(pad, y, w, 1), frame);
        y += 3;

        let attrs: &[(&str, StyleFlags)] = &[
            ("Normal text — baseline", StyleFlags::NONE),
            ("Bold text — heavier weight", StyleFlags::BOLD),
            ("Italic text — emphasis, album names", StyleFlags::ITALIC),
            (
                "Bold + Italic — strong emphasis",
                StyleFlags::BOLD.union(StyleFlags::ITALIC),
            ),
            ("Dim text — de-emphasized, timestamps", StyleFlags::DIM),
            ("Underline — links, interactive", StyleFlags::UNDERLINE),
            (
                "Strikethrough — unavailable tracks",
                StyleFlags::STRIKETHROUGH,
            ),
        ];

        for (text, flags) in attrs {
            Paragraph::new(Line::from(Span::styled(
                *text,
                Style::new().fg(WHITE).attrs(*flags),
            )))
            .render(Rect::new(pad, y, w, 1), frame);
            y += 2;
        }

        y += 1;

        // Combined with color
        Paragraph::new("Combined with color hierarchy:")
            .style(Style::new().fg(MUTED))
            .render(Rect::new(pad, y, w, 1), frame);
        y += 2;

        let combos: Vec<Line> = vec![
            Line::from_spans(vec![
                Span::styled(
                    "Bohemian Rhapsody",
                    Style::new().fg(WHITE).attrs(StyleFlags::BOLD),
                ),
                Span::styled("  ·  ", Style::new().fg(DIM)),
                Span::styled("Queen", Style::new().fg(SECONDARY)),
                Span::styled("  ·  ", Style::new().fg(DIM)),
                Span::styled(
                    "A Night at the Opera",
                    Style::new().fg(MUTED).attrs(StyleFlags::ITALIC),
                ),
            ]),
            Line::from_spans(vec![
                Span::styled("▶ ", Style::new().fg(GREEN)),
                Span::styled(
                    "Now Playing",
                    Style::new().fg(GREEN).attrs(StyleFlags::BOLD),
                ),
                Span::styled("  3:24 / 5:55", Style::new().fg(MUTED)),
            ]),
            Line::from_spans(vec![
                Span::styled(
                    "Track Unavailable",
                    Style::new().fg(MUTED).attrs(StyleFlags::STRIKETHROUGH),
                ),
                Span::styled(
                    "  (not in your region)",
                    Style::new().fg(DIM).attrs(StyleFlags::ITALIC),
                ),
            ]),
        ];

        for line in combos {
            Paragraph::new(line).render(Rect::new(pad, y, w, 1), frame);
            y += 2;
        }
    }

    // View 4: Combined — big title + hierarchy underneath
    fn view_combined(area: Rect, frame: &mut Frame) {
        let pad = 6_u16;
        let mut y = 3_u16;
        let w = area.width.saturating_sub(pad * 2);

        // Big track name
        render_big_text("COMFORTABLY", pad, y, WHITE, frame);
        y += 4;
        render_big_text("NUMB", pad, y, WHITE, frame);
        y += 5;

        // Artist — bold, slightly indented
        Paragraph::new(Line::from(Span::styled(
            "Pink Floyd",
            Style::new().fg(BRIGHT).attrs(StyleFlags::BOLD),
        )))
        .render(Rect::new(pad, y, w, 1), frame);
        y += 2;

        // Album — italic secondary
        Paragraph::new(Line::from(Span::styled(
            "The Wall",
            Style::new().fg(SECONDARY).attrs(StyleFlags::ITALIC),
        )))
        .render(Rect::new(pad, y, w, 1), frame);
        y += 1;

        // Year + duration — muted
        Paragraph::new(Line::from(Span::styled(
            "1979 · 6:54",
            Style::new().fg(MUTED),
        )))
        .render(Rect::new(pad, y, w, 1), frame);
        y += 4;

        // Progress bar area
        let bar_w = w.min(60);
        // Filled portion
        let filled = (bar_w as f64 * 0.45) as u16;
        for x in pad..pad + filled {
            frame
                .buffer
                .set(x, y, Cell::from_char('━').with_fg(GREEN).with_bg(DEEP_BG));
        }
        // Empty portion
        for x in pad + filled..pad + bar_w {
            frame
                .buffer
                .set(x, y, Cell::from_char('━').with_fg(DIM).with_bg(DEEP_BG));
        }
        // Knob
        if filled > 0 && filled < bar_w {
            frame.buffer.set(
                pad + filled,
                y,
                Cell::from_char('●').with_fg(WHITE).with_bg(DEEP_BG),
            );
        }
        y += 1;

        // Time labels
        let time_line = Line::from_spans(vec![Span::styled("3:07", Style::new().fg(MUTED))]);
        Paragraph::new(time_line).render(Rect::new(pad, y, 10, 1), frame);

        let end_time = "6:54";
        let end_x = pad + bar_w - end_time.len() as u16;
        Paragraph::new(Line::from(Span::styled(end_time, Style::new().fg(MUTED))))
            .render(Rect::new(end_x, y, 10, 1), frame);
        y += 3;

        // Playback controls using terminal glyphs
        let controls = Line::from_spans(vec![
            Span::styled("⟨⟨", Style::new().fg(SECONDARY)),
            Span::styled("    ", Style::new()),
            Span::styled("▶", Style::new().fg(WHITE).attrs(StyleFlags::BOLD)),
            Span::styled("    ", Style::new()),
            Span::styled("⟩⟩", Style::new().fg(SECONDARY)),
        ]);
        Paragraph::new(controls).render(Rect::new(pad, y, w, 1), frame);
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
        view: View::BigText,
    };
    ftui::App::new(model)
        .screen_mode(ftui::ScreenMode::AltScreen)
        .run()
        .expect("failed to run prototype");
}
