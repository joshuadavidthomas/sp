// Overlay prototype
//
// Explores Modal overlays for search and device picker,
// plus Toast notifications for action feedback.
//
// Keys:
//   / or Ctrl+K — open search overlay
//   d — open device picker overlay
//   v — fire a volume toast
//   s — fire a shuffle toast
//   t — fire a transfer toast
//   Esc — close overlay
//   j/k — navigate within overlay
//   q — quit
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::cast_lossless,
    clippy::similar_names
)]

use std::time::Duration;
use std::time::Instant;

use ftui::Cmd;
use ftui::Event;
use ftui::Frame;
use ftui::KeyCode;
use ftui::Model;
use ftui::Modifiers;
use ftui::PackedRgba;
use ftui::Style;
use ftui::StyleFlags;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::render::cell::Cell;
use ftui::text::Line;
use ftui::text::Span;
use ftui::widgets::StatefulWidget;
use ftui::widgets::Widget;
use ftui::widgets::list::List;
use ftui::widgets::list::ListItem;
use ftui::widgets::list::ListState;
use ftui::widgets::paragraph::Paragraph;
use ftui::widgets::progress::ProgressBar;

// Colors
const GREEN: PackedRgba = PackedRgba::rgb(30, 215, 96);
const WHITE: PackedRgba = PackedRgba::rgb(255, 255, 255);
const BRIGHT: PackedRgba = PackedRgba::rgb(230, 230, 230);
const SECONDARY: PackedRgba = PackedRgba::rgb(170, 170, 170);
const MUTED: PackedRgba = PackedRgba::rgb(100, 100, 100);
const DIM: PackedRgba = PackedRgba::rgb(60, 60, 60);
const DEEP_BG: PackedRgba = PackedRgba::rgb(18, 18, 24);
const SURFACE: PackedRgba = PackedRgba::rgb(35, 35, 48);
const OVERLAY_BG: PackedRgba = PackedRgba::rgb(25, 25, 35);
const YELLOW: PackedRgba = PackedRgba::rgb(255, 200, 60);
const RED: PackedRgba = PackedRgba::rgb(255, 85, 85);
const BLUE: PackedRgba = PackedRgba::rgb(100, 160, 255);

const SEARCH_ITEMS: &[&str] = &[
    "Bohemian Rhapsody — Queen",
    "Stairway to Heaven — Led Zeppelin",
    "Hotel California — Eagles",
    "Comfortably Numb — Pink Floyd",
    "Wish You Were Here — Pink Floyd",
    "Sweet Child O' Mine — Guns N' Roses",
    "Nothing Else Matters — Metallica",
    "Back in Black — AC/DC",
    "Thunderstruck — AC/DC",
    "Smoke on the Water — Deep Purple",
];

const DEVICES: &[(&str, &str, bool)] = &[
    ("This Computer", "▸", true),
    ("Living Room Speaker", "♪", false),
    ("Kitchen Echo", "♪", false),
    ("iPhone", "◦", false),
    ("Bedroom TV", "◦", false),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Overlay {
    None,
    Search,
    Devices,
}

#[derive(Clone, Copy)]
enum ToastLevel {
    Info,
    Success,
    Warning,
    Danger,
}

impl ToastLevel {
    fn accent(self) -> PackedRgba {
        match self {
            Self::Info => BLUE,
            Self::Success => GREEN,
            Self::Warning => YELLOW,
            Self::Danger => RED,
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::Info => "i",
            Self::Success => "·",
            Self::Warning => "!",
            Self::Danger => "×",
        }
    }
}

struct ActiveToast {
    title: String,
    message: String,
    level: ToastLevel,
    created: Instant,
}

#[derive(Debug)]
enum Msg {
    Tick,
    Key(RawKey),
    Ignored,
}

/// Raw key event — dispatched in `update()` based on overlay state.
#[derive(Debug, Clone, Copy)]
struct RawKey {
    code: KeyCode,
    ctrl: bool,
}

impl From<Event> for Msg {
    fn from(event: Event) -> Self {
        match event {
            Event::Tick => Msg::Tick,
            Event::Key(key) => Msg::Key(RawKey {
                code: key.code,
                ctrl: key.modifiers.contains(Modifiers::CTRL),
            }),
            _ => Msg::Ignored,
        }
    }
}

struct Proto {
    overlay: Overlay,
    search_query: String,
    search_list_state: ListState,
    device_list_state: ListState,
    toasts: Vec<ActiveToast>,
    next_toast_id: u64,
    tick: u64,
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
                self.toasts
                    .retain(|t| t.created.elapsed() < Duration::from_secs(4));
            }
            Msg::Key(key) => return self.handle_key(key),
            Msg::Ignored => {}
        }
        Cmd::none()
    }

    fn view(&self, frame: &mut Frame) {
        // Hide cursor by default
        frame.cursor_visible = false;

        let area = Rect::new(0, 0, frame.width(), frame.height());
        fill_bg(area, frame, DEEP_BG);

        // Background: fake now-playing view
        Self::render_background(area, frame);

        // Overlay on top
        match self.overlay {
            Overlay::None => {}
            Overlay::Search => self.render_search_overlay(area, frame),
            Overlay::Devices => self.render_device_overlay(area, frame),
        }

        // Toasts on top of everything
        self.render_toasts(area, frame);
    }
}

impl Proto {
    fn handle_key(&mut self, key: RawKey) -> Cmd<Msg> {
        // Ctrl+K always opens search
        if key.ctrl && key.code == KeyCode::Char('k') {
            self.overlay = Overlay::Search;
            self.search_query.clear();
            self.search_list_state.select(Some(0));
            return Cmd::none();
        }

        match self.overlay {
            // Search overlay: most keys type into the query
            Overlay::Search => match key.code {
                KeyCode::Escape => self.overlay = Overlay::None,
                KeyCode::Char('j') | KeyCode::Down => {
                    self.list_next(&mut self.search_list_state.clone(), SEARCH_ITEMS.len());
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    self.list_prev(&mut self.search_list_state.clone());
                }
                KeyCode::Backspace => {
                    self.search_query.pop();
                }
                KeyCode::Char(c) => self.search_query.push(c),
                _ => {}
            },
            // Device overlay: navigation only
            Overlay::Devices => match key.code {
                KeyCode::Escape | KeyCode::Char('q') => self.overlay = Overlay::None,
                KeyCode::Char('j') | KeyCode::Down => {
                    self.list_next(&mut self.device_list_state.clone(), DEVICES.len());
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    self.list_prev(&mut self.device_list_state.clone());
                }
                _ => {}
            },
            // No overlay: global shortcuts
            Overlay::None => match key.code {
                KeyCode::Char('q') => return Cmd::quit(),
                KeyCode::Char('/') => {
                    self.overlay = Overlay::Search;
                    self.search_query.clear();
                    self.search_list_state.select(Some(0));
                }
                KeyCode::Char('d') => {
                    self.overlay = Overlay::Devices;
                    self.device_list_state.select(Some(0));
                }
                KeyCode::Char('v') => self.add_toast("Volume", "Set to 75%", ToastLevel::Info),
                KeyCode::Char('s') => self.add_toast(
                    "Shuffle",
                    "Playback shuffle has been enabled for the current queue",
                    ToastLevel::Success,
                ),
                KeyCode::Char('t') => self.add_toast(
                    "Transfer",
                    "Playback transferred to Living Room Speaker",
                    ToastLevel::Info,
                ),
                KeyCode::Char('w') => self.add_toast(
                    "No Device",
                    "Could not find an active playback device on your account",
                    ToastLevel::Warning,
                ),
                KeyCode::Char('e') => self.add_toast(
                    "Connection Lost",
                    "The connection to Spotify was interrupted. Retrying in 5s...",
                    ToastLevel::Danger,
                ),
                _ => {}
            },
        }
        Cmd::none()
    }

    fn list_next(&mut self, state: &mut ListState, count: usize) {
        if count > 0 {
            let next = state.selected().map_or(0, |i| (i + 1).min(count - 1));
            // Update the real state, not the clone
            match self.overlay {
                Overlay::Search => self.search_list_state.select(Some(next)),
                Overlay::Devices => self.device_list_state.select(Some(next)),
                Overlay::None => {}
            }
        }
    }

    fn list_prev(&mut self, state: &mut ListState) {
        let prev = state.selected().map_or(0, |i| i.saturating_sub(1));
        match self.overlay {
            Overlay::Search => self.search_list_state.select(Some(prev)),
            Overlay::Devices => self.device_list_state.select(Some(prev)),
            Overlay::None => {}
        }
    }

    fn add_toast(&mut self, title: &str, message: &str, level: ToastLevel) {
        self.next_toast_id += 1;
        self.toasts.push(ActiveToast {
            title: title.to_string(),
            message: message.to_string(),
            level,
            created: Instant::now(),
        });
    }

    fn render_background(area: Rect, frame: &mut Frame) {
        let rows = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // track name
                Constraint::Fixed(1), // artist
                Constraint::Fixed(1), // album
                Constraint::Fixed(2), // spacer
                Constraint::Fixed(1), // progress
                Constraint::Fixed(1), // status
                Constraint::Min(0),   // space
                Constraint::Fixed(1), // help
            ])
            .split(pad(area, 2, 3));

        Paragraph::new(Line::from(Span::styled(
            "Bohemian Rhapsody",
            Style::new().fg(WHITE).attrs(StyleFlags::BOLD),
        )))
        .render(rows[0], frame);

        Paragraph::new(Line::from(Span::styled("Queen", Style::new().fg(GREEN))))
            .render(rows[1], frame);

        Paragraph::new(Line::from(Span::styled(
            "A Night at the Opera",
            Style::new().fg(SECONDARY).attrs(StyleFlags::ITALIC),
        )))
        .render(rows[2], frame);

        ProgressBar::new()
            .ratio(0.35)
            .label("2:04  5:55")
            .style(Style::new().fg(BRIGHT))
            .gauge_style(Style::new().fg(GREEN).bg(DIM))
            .render(rows[4], frame);

        let status_spans = vec![
            Span::styled("▶", Style::new().fg(GREEN).attrs(StyleFlags::BOLD)),
            Span::raw("  "),
            Span::styled("vol 72", Style::new().fg(BRIGHT)),
        ];
        Paragraph::new(Line::from_spans(status_spans)).render(rows[5], frame);

        Paragraph::new("/ search  d devices  v/s/t/w/e toasts  q quit")
            .style(Style::new().fg(DIM))
            .render(rows[7], frame);
    }

    fn render_search_overlay(&self, area: Rect, frame: &mut Frame) {
        // Dim the background
        dim_area(area, frame, 0.3);

        // Centered overlay — Cmd+K / Spotlight style
        let overlay_w = area.width.clamp(30, 60);
        let overlay_h = area.height.clamp(8, 16);
        let overlay_x = area.x + (area.width.saturating_sub(overlay_w)) / 2;
        let overlay_y = area.y + area.height / 5; // Upper third, not centered
        let overlay = Rect::new(overlay_x, overlay_y, overlay_w, overlay_h);

        // Overlay background
        fill_bg(overlay, frame, OVERLAY_BG);
        draw_border(overlay, frame, DIM);

        let inner = pad_rect(overlay, 1, 2);
        let rows = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // search input
                Constraint::Fixed(1), // separator
                Constraint::Min(1),   // results
            ])
            .split(inner);

        // Search input
        let prompt = if self.search_query.is_empty() {
            vec![
                Span::styled("> ", Style::new().fg(GREEN)),
                Span::styled("Search…", Style::new().fg(MUTED)),
            ]
        } else {
            vec![
                Span::styled("> ", Style::new().fg(GREEN)),
                Span::styled(&self.search_query, Style::new().fg(WHITE)),
                Span::styled("│", Style::new().fg(GREEN)), // fake cursor
            ]
        };
        Paragraph::new(Line::from_spans(prompt)).render(rows[0], frame);

        // Thin separator
        for x in rows[1].x..rows[1].right() {
            frame
                .buffer
                .set(x, rows[1].y, Cell::from_char('─').with_fg(DIM));
        }

        // Results
        let filtered: Vec<&str> = if self.search_query.is_empty() {
            SEARCH_ITEMS.to_vec()
        } else {
            let q = self.search_query.to_lowercase();
            SEARCH_ITEMS
                .iter()
                .copied()
                .filter(|s| s.to_lowercase().contains(&q))
                .collect()
        };

        if filtered.is_empty() {
            Paragraph::new("No results")
                .style(Style::new().fg(MUTED))
                .render(rows[2], frame);
        } else {
            let items: Vec<ListItem> = filtered.iter().map(|&s| ListItem::new(s)).collect();

            let list = List::new(items)
                .style(Style::new().fg(BRIGHT))
                .highlight_style(
                    Style::new()
                        .fg(WHITE)
                        .bg(PackedRgba::rgba(30, 215, 96, 40))
                        .attrs(StyleFlags::BOLD),
                );

            let mut state = self.search_list_state.clone();
            StatefulWidget::render(&list, rows[2], frame, &mut state);
        }
    }

    fn render_device_overlay(&self, area: Rect, frame: &mut Frame) {
        dim_area(area, frame, 0.3);

        let overlay_w = area.width.clamp(25, 40);
        let overlay_h = (DEVICES.len() as u16 + 4).min(area.height);
        let overlay_x = area.x + (area.width.saturating_sub(overlay_w)) / 2;
        let overlay_y = area.y + (area.height.saturating_sub(overlay_h)) / 2;
        let overlay = Rect::new(overlay_x, overlay_y, overlay_w, overlay_h);

        fill_bg(overlay, frame, OVERLAY_BG);
        draw_border(overlay, frame, DIM);

        let inner = pad_rect(overlay, 1, 2);
        let rows = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // title
                Constraint::Fixed(1), // separator
                Constraint::Min(1),   // device list
            ])
            .split(inner);

        Paragraph::new(Line::from(Span::styled(
            "Connect to a device",
            Style::new().fg(WHITE).attrs(StyleFlags::BOLD),
        )))
        .render(rows[0], frame);

        for x in rows[1].x..rows[1].right() {
            frame
                .buffer
                .set(x, rows[1].y, Cell::from_char('─').with_fg(DIM));
        }

        let items: Vec<ListItem> = DEVICES
            .iter()
            .map(|(name, icon, active)| {
                let style = if *active {
                    Style::new().fg(GREEN).attrs(StyleFlags::BOLD)
                } else {
                    Style::new().fg(BRIGHT)
                };
                let suffix = if *active { "  ●" } else { "" };
                ListItem::new(Line::from(Span::styled(
                    format!("{icon}  {name}{suffix}"),
                    style,
                )))
            })
            .collect();

        let list = List::new(items)
            .style(Style::new().fg(BRIGHT))
            .highlight_style(
                Style::new()
                    .fg(WHITE)
                    .bg(PackedRgba::rgba(30, 215, 96, 40))
                    .attrs(StyleFlags::BOLD),
            );

        let mut state = self.device_list_state.clone();
        StatefulWidget::render(&list, rows[2], frame, &mut state);
    }

    fn render_toasts(&self, area: Rect, frame: &mut Frame) {
        let toast_w: u16 = 40; // consistent width
        let pad_h: u16 = 2; // horizontal padding (each side)
        let pad_v: u16 = 1; // vertical padding (top and bottom)
        let content_w = toast_w.saturating_sub(pad_h * 2 + 1) as usize; // -1 for left edge
        let mut y_offset = 2_u16;

        for active_toast in self.toasts.iter().rev() {
            let elapsed = active_toast.created.elapsed();
            if elapsed >= Duration::from_secs(4) {
                continue;
            }

            // Word-wrap the message into lines that fit content_w
            let wrapped = wrap_text(&active_toast.message, content_w);
            // title (1) + blank line between title and body (1) + wrapped lines
            let body_lines = wrapped.len() as u16;
            let inner_h = 1 + 1 + body_lines; // title + gap + body
            let outer_h = inner_h + pad_v * 2;

            let outer_x = area.right().saturating_sub(toast_w + 2);
            let outer_y = area.bottom().saturating_sub(y_offset + outer_h);
            if outer_y <= area.y {
                break;
            }

            let outer = Rect::new(outer_x, outer_y, toast_w, outer_h);

            // Fade effect
            let age = elapsed.as_secs_f64() / 4.0;
            let alpha = if age > 0.92 {
                1.0 - (age - 0.92) / 0.08
            } else {
                1.0
            };

            let accent = active_toast.level.accent();
            let prefix = active_toast.level.prefix();
            let fg = fade_color(WHITE, alpha);
            let fg_muted = fade_color(SECONDARY, alpha);
            let accent_fg = fade_color(accent, alpha);
            let bg = blend_color(SURFACE, DEEP_BG, alpha);
            fill_bg(outer, frame, bg);

            // Colored left edge
            for y in outer.y..outer.bottom() {
                frame.buffer.set(
                    outer.x,
                    y,
                    Cell::from_char('▌').with_fg(accent_fg).with_bg(bg),
                );
            }

            let content_x = outer.x + pad_h;
            let content_y = outer.y + pad_v;

            // Title line: prefix + title
            let title_line = Line::from_spans(vec![
                Span::styled(prefix, Style::new().fg(accent_fg).attrs(StyleFlags::BOLD)),
                Span::styled(" ", Style::new()),
                Span::styled(
                    active_toast.title.as_str(),
                    Style::new().fg(fg).attrs(StyleFlags::BOLD),
                ),
            ]);
            Paragraph::new(title_line)
                .render(Rect::new(content_x, content_y, content_w as u16, 1), frame);

            // Wrapped body lines
            for (i, line) in wrapped.iter().enumerate() {
                let line_y = content_y + 2 + i as u16; // +2 = title + gap
                Paragraph::new(line.as_str())
                    .style(Style::new().fg(fg_muted))
                    .render(Rect::new(content_x, line_y, content_w as u16, 1), frame);
            }

            y_offset += outer_h + 1;
        }
    }
}

/// Word-wrap text to fit within `max_width` characters.
/// Breaks on word boundaries when possible, hard-breaks long words.
fn wrap_text(text: &str, max_width: usize) -> Vec<String> {
    if max_width == 0 {
        return vec![];
    }
    let mut lines = Vec::new();
    let mut current = String::new();

    for word in text.split_whitespace() {
        if current.is_empty() {
            if word.len() > max_width {
                // Hard-break long words
                let mut remaining = word;
                while remaining.len() > max_width {
                    lines.push(remaining[..max_width].to_string());
                    remaining = &remaining[max_width..];
                }
                current = remaining.to_string();
            } else {
                current = word.to_string();
            }
        } else if current.len() + 1 + word.len() <= max_width {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(current);
            current = word.to_string();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn fill_bg(area: Rect, frame: &mut Frame, color: PackedRgba) {
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            frame.buffer.set(x, y, Cell::from_char(' ').with_bg(color));
        }
    }
}

fn dim_area(area: Rect, frame: &mut Frame, factor: f64) {
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            if let Some(cell) = frame.buffer.get(x, y) {
                let mut c = *cell;
                c.fg = dim_color(c.fg, factor);
                c.bg = dim_color(c.bg, factor);
                frame.buffer.set(x, y, c);
            }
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

fn fade_color(c: PackedRgba, alpha: f64) -> PackedRgba {
    blend_color(c, DEEP_BG, alpha)
}

/// Lerp from `to` (alpha=0) to `from` (alpha=1).
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn blend_color(from: PackedRgba, to: PackedRgba, alpha: f64) -> PackedRgba {
    let a = alpha.clamp(0.0, 1.0);
    let lerp = |f: u8, t: u8| -> u8 { (f64::from(t) + (f64::from(f) - f64::from(t)) * a) as u8 };
    PackedRgba::rgb(
        lerp(from.r(), to.r()),
        lerp(from.g(), to.g()),
        lerp(from.b(), to.b()),
    )
}

fn draw_border(area: Rect, frame: &mut Frame, color: PackedRgba) {
    if area.width < 2 || area.height < 2 {
        return;
    }
    let right = area.right() - 1;
    let bottom = area.bottom() - 1;

    // Corners
    frame
        .buffer
        .set(area.x, area.y, Cell::from_char('╭').with_fg(color));
    frame
        .buffer
        .set(right, area.y, Cell::from_char('╮').with_fg(color));
    frame
        .buffer
        .set(area.x, bottom, Cell::from_char('╰').with_fg(color));
    frame
        .buffer
        .set(right, bottom, Cell::from_char('╯').with_fg(color));

    // Horizontal edges
    for x in (area.x + 1)..right {
        frame
            .buffer
            .set(x, area.y, Cell::from_char('─').with_fg(color));
        frame
            .buffer
            .set(x, bottom, Cell::from_char('─').with_fg(color));
    }

    // Vertical edges
    for y in (area.y + 1)..bottom {
        frame
            .buffer
            .set(area.x, y, Cell::from_char('│').with_fg(color));
        frame
            .buffer
            .set(right, y, Cell::from_char('│').with_fg(color));
    }
}

fn pad(area: Rect, v: u16, h: u16) -> Rect {
    Rect::new(
        area.x + h,
        area.y + v,
        area.width.saturating_sub(h * 2),
        area.height.saturating_sub(v * 2),
    )
}

fn pad_rect(area: Rect, v: u16, h: u16) -> Rect {
    pad(area, v, h)
}

fn main() {
    let app = Proto {
        overlay: Overlay::None,
        search_query: String::new(),
        search_list_state: ListState::default(),
        device_list_state: ListState::default(),
        toasts: Vec::new(),
        next_toast_id: 0,
        tick: 0,
    };

    ftui::App::new(app)
        .screen_mode(ftui::ScreenMode::AltScreen)
        .run()
        .expect("failed to run prototype");
}
