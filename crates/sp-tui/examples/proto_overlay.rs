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
use ftui::widgets::input::TextInput;
use ftui::widgets::list::List;
use ftui::widgets::list::ListItem;
use ftui::widgets::list::ListState;
use ftui::widgets::paragraph::Paragraph;
use ftui::widgets::progress::ProgressBar;
use ftui::widgets::toast::Toast;
use ftui::widgets::toast::ToastIcon;
use ftui::widgets::toast::ToastPosition;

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
    ("This Computer", "💻", true),
    ("Living Room Speaker", "🔊", false),
    ("Kitchen Echo", "🔊", false),
    ("iPhone", "📱", false),
    ("Bedroom TV", "📺", false),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Overlay {
    None,
    Search,
    Devices,
}

struct ActiveToast {
    toast: Toast,
    created: Instant,
}

#[derive(Debug)]
enum Msg {
    Tick,
    OpenSearch,
    OpenDevices,
    CloseOverlay,
    OverlayNext,
    OverlayPrev,
    SearchType(char),
    SearchBackspace,
    FireVolumeToast,
    FireShuffleToast,
    FireTransferToast,
    Quit,
    Ignored,
}

impl From<Event> for Msg {
    fn from(event: Event) -> Self {
        match event {
            Event::Tick => Msg::Tick,
            Event::Key(key) => {
                // Ctrl+K for search
                if key.code == KeyCode::Char('k') && key.modifiers.contains(Modifiers::CONTROL) {
                    return Msg::OpenSearch;
                }
                match key.code {
                    KeyCode::Char('q') => Msg::Quit,
                    KeyCode::Char('/') => Msg::OpenSearch,
                    KeyCode::Char('d') => Msg::OpenDevices,
                    KeyCode::Char('v') => Msg::FireVolumeToast,
                    KeyCode::Char('s') => Msg::FireShuffleToast,
                    KeyCode::Char('t') => Msg::FireTransferToast,
                    KeyCode::Escape => Msg::CloseOverlay,
                    KeyCode::Char('j') | KeyCode::Down => Msg::OverlayNext,
                    KeyCode::Char('k') | KeyCode::Up => Msg::OverlayPrev,
                    KeyCode::Backspace => Msg::SearchBackspace,
                    KeyCode::Char(c) => Msg::SearchType(c),
                    _ => Msg::Ignored,
                }
            }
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
                // Expire old toasts
                self.toasts.retain(|t| t.created.elapsed() < Duration::from_secs(3));
            }
            Msg::OpenSearch => {
                self.overlay = Overlay::Search;
                self.search_query.clear();
                self.search_list_state.select(Some(0));
            }
            Msg::OpenDevices => {
                self.overlay = Overlay::Devices;
                self.device_list_state.select(Some(0));
            }
            Msg::CloseOverlay => self.overlay = Overlay::None,
            Msg::OverlayNext => {
                let count = match self.overlay {
                    Overlay::Search => SEARCH_ITEMS.len(),
                    Overlay::Devices => DEVICES.len(),
                    Overlay::None => 0,
                };
                if count > 0 {
                    let state = match self.overlay {
                        Overlay::Search => &mut self.search_list_state,
                        Overlay::Devices => &mut self.device_list_state,
                        Overlay::None => return Cmd::none(),
                    };
                    let next = state.selected().map_or(0, |i| (i + 1).min(count - 1));
                    state.select(Some(next));
                }
            }
            Msg::OverlayPrev => {
                let state = match self.overlay {
                    Overlay::Search => &mut self.search_list_state,
                    Overlay::Devices => &mut self.device_list_state,
                    Overlay::None => return Cmd::none(),
                };
                let prev = state.selected().map_or(0, |i| i.saturating_sub(1));
                state.select(Some(prev));
            }
            Msg::SearchType(c) => {
                if self.overlay == Overlay::Search {
                    self.search_query.push(c);
                }
            }
            Msg::SearchBackspace => {
                if self.overlay == Overlay::Search {
                    self.search_query.pop();
                }
            }
            Msg::FireVolumeToast => self.add_toast("🔊 Volume 75%"),
            Msg::FireShuffleToast => self.add_toast("🔀 Shuffle on"),
            Msg::FireTransferToast => self.add_toast("📱 Transferred to Living Room"),
            Msg::Quit => return Cmd::quit(),
            Msg::Ignored => {}
        }
        Cmd::none()
    }

    fn view(&self, frame: &mut Frame) {
        let area = Rect::new(0, 0, frame.width(), frame.height());
        fill_bg(area, frame, DEEP_BG);

        // Background: fake now-playing view
        self.render_background(area, frame);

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
    fn add_toast(&mut self, message: &str) {
        self.next_toast_id += 1;
        let toast = Toast::new(message)
            .position(ToastPosition::BottomRight)
            .duration(Duration::from_secs(3))
            .style(Style::new().fg(WHITE).bg(SURFACE));
        self.toasts.push(ActiveToast {
            toast,
            created: Instant::now(),
        });
    }

    fn render_background(&self, area: Rect, frame: &mut Frame) {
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

        Paragraph::new("/ search  d devices  v/s/t toasts  q quit")
            .style(Style::new().fg(DIM))
            .render(rows[7], frame);
    }

    fn render_search_overlay(&self, area: Rect, frame: &mut Frame) {
        // Dim the background
        dim_area(area, frame, 0.3);

        // Centered overlay — Cmd+K / Spotlight style
        let overlay_w = area.width.min(60).max(30);
        let overlay_h = area.height.min(16).max(8);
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
                Span::styled("🔍 ", Style::new().fg(GREEN)),
                Span::styled("Search…", Style::new().fg(MUTED)),
            ]
        } else {
            vec![
                Span::styled("🔍 ", Style::new().fg(GREEN)),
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

        let overlay_w = area.width.min(40).max(25);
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
        // Stack toasts from bottom-right, going up
        let mut y_offset = 2_u16; // from bottom
        for active_toast in self.toasts.iter().rev() {
            let elapsed = active_toast.created.elapsed();
            if elapsed >= Duration::from_secs(3) {
                continue;
            }

            let msg = &active_toast.toast;
            let (tw, _th) = msg.calculate_dimensions();
            let toast_w = tw.min(area.width.saturating_sub(4)).max(10);
            let toast_h = 1_u16;
            let toast_x = area.right().saturating_sub(toast_w + 2);
            let toast_y = area.bottom().saturating_sub(y_offset + toast_h);

            if toast_y <= area.y {
                break;
            }

            let toast_area = Rect::new(toast_x, toast_y, toast_w, toast_h);

            // Fade effect: dim as it ages
            let age = elapsed.as_secs_f64() / 3.0;
            let alpha = if age > 0.8 {
                1.0 - (age - 0.8) / 0.2 // fade out in last 20%
            } else {
                1.0
            };

            let fg = fade_color(WHITE, alpha);
            let bg = SURFACE;
            fill_bg(toast_area, frame, bg);
            // Manually render the message text (Toast widget wants full render control,
            // but for the prototype we just show the text)
            if let Some(text) = active_toast.toast.content.message.as_ref() {
                Paragraph::new(text.as_str())
                    .style(Style::new().fg(fg))
                    .render(toast_area, frame);
            }

            y_offset += toast_h + 1;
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
    let alpha = alpha.clamp(0.0, 1.0);
    PackedRgba::rgba(
        (f64::from(c.r()) * alpha) as u8,
        (f64::from(c.g()) * alpha) as u8,
        (f64::from(c.b()) * alpha) as u8,
        c.a(),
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
