// Track list prototype
//
// Explores Table widget for track listings, search results with
// separate tables per section, and a sidebar thumbnail that
// reflects the selected item.
//
// Keys:
//   1 — Track table with selection-following art
//   2 — Track table without art
//   3 — Search results (Tab between sections)
//   4 — Large dataset (500 tracks)
//   a — Toggle album art sidebar
//   Tab — Cycle focus between search sections (view 3)
//   j/k — scroll, q — quit
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::cast_lossless,
    clippy::similar_names
)]

use std::cell::RefCell;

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
use ftui::widgets::StatefulWidget;
use ftui::widgets::Widget;
use ftui::widgets::paragraph::Paragraph;
use ftui::widgets::scrollbar::Scrollbar;
use ftui::widgets::scrollbar::ScrollbarOrientation;
use ftui::widgets::scrollbar::ScrollbarState;
use ftui::widgets::table::Row;
use ftui::widgets::table::Table;
use ftui::widgets::table::TableState;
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
const HIGHLIGHT: PackedRgba = PackedRgba::rgba(30, 215, 96, 40);

struct FakeTrack {
    name: &'static str,
    artist: &'static str,
    album: &'static str,
    duration: &'static str,
    /// Each track gets a unique hue shift so the art changes per selection
    hue: f64,
}

const TRACKS: &[FakeTrack] = &[
    FakeTrack {
        name: "Bohemian Rhapsody",
        artist: "Queen",
        album: "A Night at the Opera",
        duration: "5:55",
        hue: 0.0,
    },
    FakeTrack {
        name: "Stairway to Heaven",
        artist: "Led Zeppelin",
        album: "Led Zeppelin IV",
        duration: "8:02",
        hue: 0.08,
    },
    FakeTrack {
        name: "Hotel California",
        artist: "Eagles",
        album: "Hotel California",
        duration: "6:30",
        hue: 0.15,
    },
    FakeTrack {
        name: "Comfortably Numb",
        artist: "Pink Floyd",
        album: "The Wall",
        duration: "6:22",
        hue: 0.23,
    },
    FakeTrack {
        name: "Wish You Were Here",
        artist: "Pink Floyd",
        album: "Wish You Were Here",
        duration: "5:34",
        hue: 0.30,
    },
    FakeTrack {
        name: "Sweet Child O' Mine",
        artist: "Guns N' Roses",
        album: "Appetite for Destruction",
        duration: "5:56",
        hue: 0.38,
    },
    FakeTrack {
        name: "November Rain",
        artist: "Guns N' Roses",
        album: "Use Your Illusion I",
        duration: "8:57",
        hue: 0.45,
    },
    FakeTrack {
        name: "Nothing Else Matters",
        artist: "Metallica",
        album: "Metallica",
        duration: "6:28",
        hue: 0.53,
    },
    FakeTrack {
        name: "The Unforgiven",
        artist: "Metallica",
        album: "Metallica",
        duration: "6:27",
        hue: 0.60,
    },
    FakeTrack {
        name: "Paranoid",
        artist: "Black Sabbath",
        album: "Paranoid",
        duration: "2:48",
        hue: 0.68,
    },
    FakeTrack {
        name: "Iron Man",
        artist: "Black Sabbath",
        album: "Paranoid",
        duration: "5:55",
        hue: 0.75,
    },
    FakeTrack {
        name: "Back in Black",
        artist: "AC/DC",
        album: "Back in Black",
        duration: "4:15",
        hue: 0.83,
    },
    FakeTrack {
        name: "Thunderstruck",
        artist: "AC/DC",
        album: "The Razors Edge",
        duration: "4:52",
        hue: 0.90,
    },
    FakeTrack {
        name: "Smoke on the Water",
        artist: "Deep Purple",
        album: "Machine Head",
        duration: "5:40",
        hue: 0.12,
    },
    FakeTrack {
        name: "Kashmir",
        artist: "Led Zeppelin",
        album: "Physical Graffiti",
        duration: "8:37",
        hue: 0.20,
    },
    FakeTrack {
        name: "Free Bird",
        artist: "Lynyrd Skynyrd",
        album: "Pronounced",
        duration: "9:08",
        hue: 0.35,
    },
    FakeTrack {
        name: "Dream On",
        artist: "Aerosmith",
        album: "Aerosmith",
        duration: "4:28",
        hue: 0.50,
    },
    FakeTrack {
        name: "Whole Lotta Love",
        artist: "Led Zeppelin",
        album: "Led Zeppelin II",
        duration: "5:34",
        hue: 0.65,
    },
    FakeTrack {
        name: "Born to Run",
        artist: "Bruce Springsteen",
        album: "Born to Run",
        duration: "4:30",
        hue: 0.78,
    },
    FakeTrack {
        name: "Baba O'Riley",
        artist: "The Who",
        album: "Who's Next",
        duration: "5:08",
        hue: 0.88,
    },
];

struct FakeAlbum {
    name: &'static str,
    artist: &'static str,
    year: &'static str,
    hue: f64,
}

const ALBUMS: &[FakeAlbum] = &[
    FakeAlbum {
        name: "A Night at the Opera",
        artist: "Queen",
        year: "1975",
        hue: 0.0,
    },
    FakeAlbum {
        name: "Led Zeppelin IV",
        artist: "Led Zeppelin",
        year: "1971",
        hue: 0.2,
    },
    FakeAlbum {
        name: "Hotel California",
        artist: "Eagles",
        year: "1976",
        hue: 0.4,
    },
    FakeAlbum {
        name: "The Wall",
        artist: "Pink Floyd",
        year: "1979",
        hue: 0.6,
    },
    FakeAlbum {
        name: "Appetite for Destruction",
        artist: "Guns N' Roses",
        year: "1987",
        hue: 0.8,
    },
];

struct FakeArtist {
    name: &'static str,
    genre: &'static str,
}

const ARTISTS: &[FakeArtist] = &[
    FakeArtist {
        name: "Queen",
        genre: "Rock",
    },
    FakeArtist {
        name: "Led Zeppelin",
        genre: "Hard Rock",
    },
    FakeArtist {
        name: "Pink Floyd",
        genre: "Progressive Rock",
    },
    FakeArtist {
        name: "Metallica",
        genre: "Heavy Metal",
    },
    FakeArtist {
        name: "AC/DC",
        genre: "Hard Rock",
    },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum View {
    TableWithArt,
    TableNoArt,
    InlineArt,
    SearchResults,
    LargeDataset,
}

impl View {
    const ALL: [Self; 5] = [
        Self::TableWithArt,
        Self::TableNoArt,
        Self::InlineArt,
        Self::SearchResults,
        Self::LargeDataset,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::TableWithArt => "1: Sidebar art",
            Self::TableNoArt => "2: No art",
            Self::InlineArt => "3: Inline art",
            Self::SearchResults => "4: Search",
            Self::LargeDataset => "5: 500 tracks",
        }
    }
}

#[derive(Debug)]
enum Msg {
    SelectNext,
    SelectPrev,
    SetView(View),
    ToggleArt,
    TabSection,
    Quit,
    Ignored,
}

impl From<Event> for Msg {
    fn from(event: Event) -> Self {
        match event {
            Event::Key(key) => match key.code {
                KeyCode::Char('q') => Msg::Quit,
                KeyCode::Char('j') | KeyCode::Down => Msg::SelectNext,
                KeyCode::Char('k') | KeyCode::Up => Msg::SelectPrev,
                KeyCode::Char('a') => Msg::ToggleArt,
                KeyCode::Tab => Msg::TabSection,
                KeyCode::Char('1') => Msg::SetView(View::TableWithArt),
                KeyCode::Char('2') => Msg::SetView(View::TableNoArt),
                KeyCode::Char('3') => Msg::SetView(View::InlineArt),
                KeyCode::Char('4') => Msg::SetView(View::SearchResults),
                KeyCode::Char('5') => Msg::SetView(View::LargeDataset),
                _ => Msg::Ignored,
            },
            _ => Msg::Ignored,
        }
    }
}

struct Proto {
    view: View,
    show_art: bool,
    table_state: TableState,
    search_track_state: TableState,
    search_album_state: TableState,
    search_artist_state: TableState,
    large_table_state: TableState,
    /// Which search section has focus (0=tracks, 1=albums, 2=artists)
    search_focus: usize,
    art_painter: RefCell<Painter>,
}

impl Proto {
    fn item_count(&self) -> usize {
        match self.view {
            View::TableWithArt | View::TableNoArt | View::InlineArt => TRACKS.len(),
            View::SearchResults => match self.search_focus {
                0 => TRACKS.len().min(10),
                1 => ALBUMS.len(),
                _ => ARTISTS.len(),
            },
            View::LargeDataset => 500,
        }
    }

    fn active_state_mut(&mut self) -> &mut TableState {
        match self.view {
            View::TableWithArt | View::TableNoArt | View::InlineArt => &mut self.table_state,
            View::SearchResults => match self.search_focus {
                0 => &mut self.search_track_state,
                1 => &mut self.search_album_state,
                _ => &mut self.search_artist_state,
            },
            View::LargeDataset => &mut self.large_table_state,
        }
    }

    fn active_index(&self) -> Option<usize> {
        match self.view {
            View::TableWithArt | View::TableNoArt | View::InlineArt => self.table_state.selected,
            View::SearchResults => match self.search_focus {
                0 => self.search_track_state.selected,
                1 => self.search_album_state.selected,
                _ => self.search_artist_state.selected,
            },
            View::LargeDataset => self.large_table_state.selected,
        }
    }

    /// Get the hue of the currently selected item (for art thumbnail)
    fn selected_hue(&self) -> f64 {
        match self.view {
            View::TableWithArt | View::TableNoArt | View::InlineArt => self
                .table_state
                .selected
                .and_then(|i| TRACKS.get(i))
                .map_or(0.0, |t| t.hue),
            View::SearchResults => match self.search_focus {
                0 => self
                    .search_track_state
                    .selected
                    .and_then(|i| TRACKS.get(i))
                    .map_or(0.0, |t| t.hue),
                1 => self
                    .search_album_state
                    .selected
                    .and_then(|i| ALBUMS.get(i))
                    .map_or(0.0, |a| a.hue),
                _ => 0.0,
            },
            View::LargeDataset => self
                .large_table_state
                .selected
                .map_or(0.0, |i| TRACKS[i % TRACKS.len()].hue),
        }
    }

    /// Get the album name of the currently selected item
    fn selected_album(&self) -> &str {
        match self.view {
            View::TableWithArt | View::TableNoArt | View::InlineArt => self
                .table_state
                .selected
                .and_then(|i| TRACKS.get(i))
                .map_or("", |t| t.album),
            View::SearchResults => match self.search_focus {
                0 => self
                    .search_track_state
                    .selected
                    .and_then(|i| TRACKS.get(i))
                    .map_or("", |t| t.album),
                1 => self
                    .search_album_state
                    .selected
                    .and_then(|i| ALBUMS.get(i))
                    .map_or("", |a| a.name),
                _ => "",
            },
            View::LargeDataset => self
                .large_table_state
                .selected
                .map_or("", |i| TRACKS[i % TRACKS.len()].album),
        }
    }
}

impl Model for Proto {
    type Message = Msg;

    fn init(&mut self) -> Cmd<Msg> {
        Cmd::none()
    }

    fn update(&mut self, msg: Msg) -> Cmd<Msg> {
        match msg {
            Msg::SelectNext => {
                let count = self.item_count();
                if count > 0 {
                    let next = self.active_index().map_or(0, |i| (i + 1).min(count - 1));
                    self.active_state_mut().select(Some(next));
                }
            }
            Msg::SelectPrev => {
                let prev = self.active_index().map_or(0, |i| i.saturating_sub(1));
                self.active_state_mut().select(Some(prev));
            }
            Msg::SetView(v) => self.view = v,
            Msg::ToggleArt => self.show_art = !self.show_art,
            Msg::TabSection => {
                if self.view == View::SearchResults {
                    self.search_focus = (self.search_focus + 1) % 3;
                    // Ensure new section has a selection
                    let state = match self.search_focus {
                        0 => &mut self.search_track_state,
                        1 => &mut self.search_album_state,
                        _ => &mut self.search_artist_state,
                    };
                    if state.selected.is_none() {
                        state.select(Some(0));
                    }
                }
            }
            Msg::Quit => return Cmd::quit(),
            Msg::Ignored => {}
        }
        Cmd::none()
    }

    fn view(&self, frame: &mut Frame) {
        let area = Rect::new(0, 0, frame.width(), frame.height());
        fill_bg(area, frame, DEEP_BG);

        let rows = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // view selector
                Constraint::Fixed(1), // spacer
                Constraint::Min(1),   // content
                Constraint::Fixed(1), // help
            ])
            .split(area);

        render_view_selector(self.view, self.show_art, rows[0], frame);

        match self.view {
            View::TableWithArt => self.view_track_table(rows[2], frame, true),
            View::TableNoArt | View::LargeDataset => {
                self.view_track_table(rows[2], frame, false);
            }
            View::InlineArt => self.view_inline_art_table(rows[2], frame),
            View::SearchResults => self.view_search_results(rows[2], frame),
        }

        let help = match self.view {
            View::SearchResults => "j/k scroll  Tab section  a art  1-5 views  q quit",
            _ => "j/k scroll  a toggle art  1-5 views  q quit",
        };
        Paragraph::new(help)
            .style(Style::new().fg(DIM))
            .render(rows[3], frame);
    }
}

// Art thumbnail dimensions
const ART_THUMB_H: u16 = 8;
const ART_THUMB_W: u16 = 16; // roughly square at half-block aspect

impl Proto {
    fn view_track_table(&self, area: Rect, frame: &mut Frame, with_art: bool) {
        let show_art = with_art && self.show_art && area.width > 60;

        let table_area = if show_art {
            let cols = Flex::horizontal()
                .constraints([Constraint::Fixed(ART_THUMB_W + 2), Constraint::Min(1)])
                .split(area);

            // Art sidebar — reflects selected item
            let art_area = Rect::new(
                cols[0].x,
                cols[0].y,
                ART_THUMB_W,
                ART_THUMB_H.min(cols[0].height),
            );
            self.render_art_thumbnail(art_area, frame, self.selected_hue());

            // Album label under art
            if cols[0].height > ART_THUMB_H {
                let label_area = Rect::new(cols[0].x, cols[0].y + ART_THUMB_H, ART_THUMB_W, 1);
                let album = truncate(self.selected_album(), ART_THUMB_W as usize);
                Paragraph::new(Line::from(Span::styled(
                    album,
                    Style::new().fg(MUTED).attrs(StyleFlags::ITALIC),
                )))
                .render(label_area, frame);
            }

            cols[1]
        } else {
            area
        };

        let table_and_scroll = Flex::horizontal()
            .constraints([Constraint::Min(1), Constraint::Fixed(1)])
            .split(table_area);

        let header = Row::new([
            Line::from(Span::styled("#", Style::new().fg(MUTED))),
            Line::from(Span::styled("Title", Style::new().fg(MUTED))),
            Line::from(Span::styled("Artist", Style::new().fg(MUTED))),
            Line::from(Span::styled("Album", Style::new().fg(MUTED))),
            Line::from(Span::styled("Time", Style::new().fg(MUTED))),
        ]);

        let count = if self.view == View::LargeDataset {
            500
        } else {
            TRACKS.len()
        };
        let selected = if self.view == View::LargeDataset {
            self.large_table_state.selected
        } else {
            self.table_state.selected
        };

        let rows: Vec<Row> = (0..count)
            .map(|i| {
                let t = &TRACKS[i % TRACKS.len()];
                make_track_row(i, t, selected == Some(i))
            })
            .collect();

        let table = Table::new(rows, track_widths())
            .header(header)
            .column_spacing(2)
            .style(Style::new().fg(BRIGHT))
            .highlight_style(Style::new().fg(WHITE).bg(HIGHLIGHT).attrs(StyleFlags::BOLD));

        let mut state = if self.view == View::LargeDataset {
            self.large_table_state.clone()
        } else {
            self.table_state.clone()
        };
        StatefulWidget::render(&table, table_and_scroll[0], frame, &mut state);

        render_scrollbar(
            table_and_scroll[1],
            frame,
            count,
            selected.unwrap_or(0),
            table_area.height as usize,
        );
    }

    fn view_inline_art_table(&self, area: Rect, frame: &mut Frame) {
        let table_and_scroll = Flex::horizontal()
            .constraints([Constraint::Min(1), Constraint::Fixed(1)])
            .split(area);

        // Header — extra empty column for the art
        let header = Row::new([
            Line::from(Span::styled("#", Style::new().fg(MUTED))),
            Line::default(), // art column header (blank)
            Line::from(Span::styled("Title", Style::new().fg(MUTED))),
            Line::from(Span::styled("Artist", Style::new().fg(MUTED))),
            Line::from(Span::styled("Album", Style::new().fg(MUTED))),
            Line::from(Span::styled("Time", Style::new().fg(MUTED))),
        ]);

        let rows: Vec<Row> = TRACKS
            .iter()
            .enumerate()
            .map(|(i, t)| make_inline_art_row(i, t, self.table_state.selected == Some(i)))
            .collect();

        let widths = vec![
            Constraint::Fixed(3),         // #
            Constraint::Fixed(4),         // art (4 chars wide = 4×6 px thumbnail)
            Constraint::Percentage(35.0), // title
            Constraint::Percentage(25.0), // artist
            Constraint::Percentage(25.0), // album
            Constraint::Fixed(5),         // duration
        ];

        let table = Table::new(rows, widths)
            .header(header)
            .column_spacing(1)
            .style(Style::new().fg(BRIGHT))
            .highlight_style(Style::new().fg(WHITE).bg(HIGHLIGHT).attrs(StyleFlags::BOLD));

        let mut state = self.table_state.clone();
        StatefulWidget::render(&table, table_and_scroll[0], frame, &mut state);

        render_scrollbar(
            table_and_scroll[1],
            frame,
            TRACKS.len(),
            self.table_state.selected.unwrap_or(0),
            area.height as usize,
        );
    }

    fn view_search_results(&self, area: Rect, frame: &mut Frame) {
        let show_art = self.show_art && area.width > 60;

        let content = if show_art {
            let cols = Flex::horizontal()
                .constraints([Constraint::Fixed(ART_THUMB_W + 2), Constraint::Min(1)])
                .split(area);

            let art_area = Rect::new(
                cols[0].x,
                cols[0].y,
                ART_THUMB_W,
                ART_THUMB_H.min(cols[0].height),
            );
            self.render_art_thumbnail(art_area, frame, self.selected_hue());

            if cols[0].height > ART_THUMB_H {
                let label_area = Rect::new(cols[0].x, cols[0].y + ART_THUMB_H, ART_THUMB_W, 1);
                let album = truncate(self.selected_album(), ART_THUMB_W as usize);
                Paragraph::new(Line::from(Span::styled(
                    album,
                    Style::new().fg(MUTED).attrs(StyleFlags::ITALIC),
                )))
                .render(label_area, frame);
            }

            cols[1]
        } else {
            area
        };

        // Three sections stacked vertically
        let sections = Flex::vertical()
            .constraints([
                Constraint::Percentage(45.0),
                Constraint::Percentage(30.0),
                Constraint::Percentage(25.0),
            ])
            .split(content);

        self.render_search_tracks(sections[0], frame, self.search_focus == 0);
        self.render_search_albums(sections[1], frame, self.search_focus == 1);
        self.render_search_artists(sections[2], frame, self.search_focus == 2);
    }

    fn render_search_tracks(&self, area: Rect, frame: &mut Frame, focused: bool) {
        let rows = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // heading
                Constraint::Fixed(1), // spacer
                Constraint::Min(1),   // table
            ])
            .split(area);

        render_section_heading("Tracks", 10, focused, rows[0], frame);

        let table_and_scroll = Flex::horizontal()
            .constraints([Constraint::Min(1), Constraint::Fixed(1)])
            .split(rows[2]);

        let track_rows: Vec<Row> = TRACKS[..10]
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let sel = focused && self.search_track_state.selected == Some(i);
                make_track_row(i, t, sel)
            })
            .collect();

        let table = Table::new(track_rows, track_widths())
            .column_spacing(2)
            .style(Style::new().fg(if focused { BRIGHT } else { MUTED }))
            .highlight_style(Style::new().fg(WHITE).bg(HIGHLIGHT).attrs(StyleFlags::BOLD));

        let mut state = self.search_track_state.clone();
        if !focused {
            state.select(None);
        }
        StatefulWidget::render(&table, table_and_scroll[0], frame, &mut state);

        render_scrollbar(
            table_and_scroll[1],
            frame,
            10,
            self.search_track_state.selected.unwrap_or(0),
            rows[2].height as usize,
        );
    }

    fn render_search_albums(&self, area: Rect, frame: &mut Frame, focused: bool) {
        let rows = Flex::vertical()
            .constraints([
                Constraint::Fixed(1),
                Constraint::Fixed(1),
                Constraint::Min(1),
            ])
            .split(area);

        render_section_heading("Albums", ALBUMS.len(), focused, rows[0], frame);

        let table_and_scroll = Flex::horizontal()
            .constraints([Constraint::Min(1), Constraint::Fixed(1)])
            .split(rows[2]);

        let album_rows: Vec<Row> = ALBUMS
            .iter()
            .enumerate()
            .map(|(i, a)| {
                Row::new([
                    Line::from(Span::styled(format!("{}", i + 1), Style::new().fg(MUTED))),
                    Line::from(Span::styled(
                        a.name,
                        Style::new().fg(WHITE).attrs(StyleFlags::BOLD),
                    )),
                    Line::from(Span::styled(a.artist, Style::new().fg(SECONDARY))),
                    Line::from(Span::styled(a.year, Style::new().fg(MUTED))),
                ])
            })
            .collect();

        let widths = vec![
            Constraint::Fixed(3),
            Constraint::Percentage(50.0),
            Constraint::Percentage(35.0),
            Constraint::Fixed(5),
        ];

        let table = Table::new(album_rows, widths)
            .column_spacing(2)
            .style(Style::new().fg(if focused { BRIGHT } else { MUTED }))
            .highlight_style(Style::new().fg(WHITE).bg(HIGHLIGHT).attrs(StyleFlags::BOLD));

        let mut state = self.search_album_state.clone();
        if !focused {
            state.select(None);
        }
        StatefulWidget::render(&table, table_and_scroll[0], frame, &mut state);

        render_scrollbar(
            table_and_scroll[1],
            frame,
            ALBUMS.len(),
            self.search_album_state.selected.unwrap_or(0),
            rows[2].height as usize,
        );
    }

    fn render_search_artists(&self, area: Rect, frame: &mut Frame, focused: bool) {
        let rows = Flex::vertical()
            .constraints([
                Constraint::Fixed(1),
                Constraint::Fixed(1),
                Constraint::Min(1),
            ])
            .split(area);

        render_section_heading("Artists", ARTISTS.len(), focused, rows[0], frame);

        let table_and_scroll = Flex::horizontal()
            .constraints([Constraint::Min(1), Constraint::Fixed(1)])
            .split(rows[2]);

        let artist_rows: Vec<Row> = ARTISTS
            .iter()
            .map(|a| {
                Row::new([
                    Line::from(Span::styled(
                        a.name,
                        Style::new().fg(WHITE).attrs(StyleFlags::BOLD),
                    )),
                    Line::from(Span::styled(a.genre, Style::new().fg(MUTED))),
                ])
            })
            .collect();

        let widths = vec![Constraint::Percentage(60.0), Constraint::Percentage(40.0)];

        let table = Table::new(artist_rows, widths)
            .column_spacing(2)
            .style(Style::new().fg(if focused { BRIGHT } else { MUTED }))
            .highlight_style(Style::new().fg(WHITE).bg(HIGHLIGHT).attrs(StyleFlags::BOLD));

        let mut state = self.search_artist_state.clone();
        if !focused {
            state.select(None);
        }
        StatefulWidget::render(&table, table_and_scroll[0], frame, &mut state);

        render_scrollbar(
            table_and_scroll[1],
            frame,
            ARTISTS.len(),
            self.search_artist_state.selected.unwrap_or(0),
            rows[2].height as usize,
        );
    }

    fn render_art_thumbnail(&self, area: Rect, frame: &mut Frame, hue: f64) {
        if area.is_empty() {
            return;
        }

        let mut painter = self.art_painter.borrow_mut();
        painter.ensure_for_area(area, Mode::HalfBlock);
        painter.clear();

        let px_w = area.width;
        let px_h = area.height * 2;

        // Cover scale from a 64×64 source
        let scale_x = 64.0 / f64::from(px_w).max(1.0);
        let scale_y = 64.0 / f64::from(px_h).max(1.0);
        let scale = scale_x.min(scale_y);
        let vis_w = f64::from(px_w) * scale;
        let vis_h = f64::from(px_h) * scale;
        let off_x = (64.0 - vis_w) / 2.0;
        let off_y = (64.0 - vis_h) / 2.0;

        for py in 0..i32::from(px_h) {
            for px in 0..i32::from(px_w) {
                let sx = off_x + f64::from(px) * scale;
                let sy = off_y + f64::from(py) * scale;
                let color = sample_album_art(sx, sy, hue);
                painter.point_colored(px, py, color);
            }
        }

        CanvasRef::from_painter(&painter).render(area, frame);
    }
}

fn track_widths() -> Vec<Constraint> {
    vec![
        Constraint::Fixed(3),
        Constraint::Percentage(40.0),
        Constraint::Percentage(25.0),
        Constraint::Percentage(25.0),
        Constraint::Fixed(5),
    ]
}

fn make_track_row(index: usize, track: &FakeTrack, is_playing: bool) -> Row {
    let num = if is_playing {
        Line::from(Span::styled(
            "♪",
            Style::new().fg(GREEN).attrs(StyleFlags::BOLD),
        ))
    } else {
        Line::from(Span::styled(
            format!("{}", index + 1),
            Style::new().fg(MUTED),
        ))
    };

    Row::new([
        num,
        Line::from(Span::styled(
            track.name,
            Style::new().fg(WHITE).attrs(StyleFlags::BOLD),
        )),
        Line::from(Span::styled(track.artist, Style::new().fg(SECONDARY))),
        Line::from(Span::styled(
            track.album,
            Style::new().fg(MUTED).attrs(StyleFlags::ITALIC),
        )),
        Line::from(Span::styled(track.duration, Style::new().fg(MUTED))),
    ])
}

/// Build a table row with a tiny inline album art thumbnail.
///
/// Uses half-block characters (▀) with fg=top pixel, bg=bottom pixel to
/// pack 2 vertical pixels per character row. A 3-row-tall, 4-char-wide
/// cell gives a 4×6 pixel micro-thumbnail — enough to show the album's
/// dominant color and pattern.
/// Vertically center a single line of text within a 3-row cell.
/// Returns a Text with: blank line, content line, blank line.
fn vcenter(line: Line) -> ftui::text::Text {
    ftui::text::Text::from_lines(vec![Line::default(), line, Line::default()])
}

fn make_inline_art_row(index: usize, track: &FakeTrack, is_playing: bool) -> Row {
    let num = if is_playing {
        Line::from(Span::styled(
            "♪",
            Style::new().fg(GREEN).attrs(StyleFlags::BOLD),
        ))
    } else {
        Line::from(Span::styled(
            format!("{}", index + 1),
            Style::new().fg(MUTED),
        ))
    };

    // Build 3 lines of half-block art (4 chars wide × 3 rows = 4×6 pixels)
    let art_lines: Vec<Line> = (0..3)
        .map(|row| {
            let spans: Vec<Span> = (0..4)
                .map(|col| {
                    // Map cell position to source image coordinates (64×64)
                    let sx_top = f64::from(col) * 16.0 + 8.0;
                    let sy_top = f64::from(row * 2) * (64.0 / 6.0);
                    let sy_bot = f64::from(row * 2 + 1) * (64.0 / 6.0);

                    let top_color = sample_album_art(sx_top, sy_top, track.hue);
                    let bot_color = sample_album_art(sx_top, sy_bot, track.hue);

                    // ▀ with fg=top, bg=bottom gives 2 vertical pixels per char
                    Span::styled("▀", Style::new().fg(top_color).bg(bot_color))
                })
                .collect();
            Line::from_spans(spans)
        })
        .collect();

    let art_text = ftui::text::Text::from_lines(art_lines);

    Row::new([
        vcenter(num),
        art_text,
        vcenter(Line::from(Span::styled(
            track.name,
            Style::new().fg(WHITE).attrs(StyleFlags::BOLD),
        ))),
        vcenter(Line::from(Span::styled(
            track.artist,
            Style::new().fg(SECONDARY),
        ))),
        vcenter(Line::from(Span::styled(
            track.album,
            Style::new().fg(MUTED).attrs(StyleFlags::ITALIC),
        ))),
        vcenter(Line::from(Span::styled(
            track.duration,
            Style::new().fg(MUTED),
        ))),
    ])
    .height(3)
}

fn render_section_heading(label: &str, count: usize, focused: bool, area: Rect, frame: &mut Frame) {
    let label_style = if focused {
        Style::new().fg(GREEN).attrs(StyleFlags::BOLD)
    } else {
        Style::new().fg(SECONDARY)
    };
    let count_style = if focused {
        Style::new().fg(MUTED)
    } else {
        Style::new().fg(DIM)
    };
    let indicator = if focused { "▸ " } else { "  " };

    let spans = vec![
        Span::styled(indicator, label_style),
        Span::styled(label, label_style),
        Span::styled(format!("  ({count})"), count_style),
    ];
    Paragraph::new(Line::from_spans(spans)).render(area, frame);
}

fn render_view_selector(active: View, show_art: bool, area: Rect, frame: &mut Frame) {
    let mut spans: Vec<Span> = View::ALL
        .iter()
        .flat_map(|&v| {
            let style = if v == active {
                Style::new().fg(GREEN).attrs(StyleFlags::BOLD)
            } else {
                Style::new().fg(MUTED)
            };
            [Span::styled(v.label(), style), Span::raw("  ")]
        })
        .collect();

    spans.push(Span::raw("  "));
    let art_label = if show_art { "art: on" } else { "art: off" };
    spans.push(Span::styled(
        art_label,
        Style::new().fg(if show_art { GREEN } else { MUTED }),
    ));

    Paragraph::new(Line::from_spans(spans)).render(area, frame);
}

fn render_scrollbar(
    area: Rect,
    frame: &mut Frame,
    content_len: usize,
    position: usize,
    viewport: usize,
) {
    let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .thumb_style(Style::new().fg(MUTED))
        .track_style(Style::new().fg(DIM));

    let mut state = ScrollbarState::new(content_len, position, viewport);
    StatefulWidget::render(&scrollbar, area, frame, &mut state);
}

/// Sample fake album art at source coordinates with a hue shift.
/// Each track/album gets a different hue so the thumbnail changes on selection.
fn sample_album_art(sx: f64, sy: f64, hue: f64) -> PackedRgba {
    let fx = (sx / 64.0).clamp(0.0, 1.0);
    let fy = (sy / 64.0).clamp(0.0, 1.0);

    // Base color rotated by hue
    let angle = hue * std::f64::consts::TAU;
    let base_r = 0.5 + 0.3 * (angle).cos();
    let base_g = 0.5 + 0.3 * (angle + 2.094).cos(); // +120°
    let base_b = 0.5 + 0.3 * (angle + 4.189).cos(); // +240°

    let mut r = (base_r * 120.0 + fx * 80.0 + fy * 40.0).min(255.0);
    let mut g = (base_g * 100.0 + fx * 50.0 + fy * 30.0).min(255.0);
    let mut b = (base_b * 100.0 + fx * 40.0 + fy * 20.0).min(255.0);

    // Diamond pattern
    let cx = (fx - 0.5).abs();
    let cy = (fy - 0.5).abs();
    let diamond = cx + cy;

    if diamond < 0.25 {
        let t = 1.0 - diamond / 0.25;
        r = (r + t * 100.0).min(255.0);
        g = (g + t * 100.0).min(255.0);
        b = (b + t * 60.0).min(255.0);
    } else if diamond < 0.35 {
        let t = 1.0 - (diamond - 0.25) / 0.1;
        r = (r + t * 60.0).min(255.0);
        g = (g + t * 60.0).min(255.0);
        b = (b + t * 40.0).min(255.0);
    }

    PackedRgba::rgb(r as u8, g as u8, b as u8)
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else if max > 1 {
        format!("{}…", &s[..max - 1])
    } else {
        "…".to_string()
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
    let mut table_state = TableState::default();
    table_state.select(Some(0));

    let mut search_track_state = TableState::default();
    search_track_state.select(Some(0));

    let app = Proto {
        view: View::TableWithArt,
        show_art: true,
        table_state,
        search_track_state,
        search_album_state: TableState::default(),
        search_artist_state: TableState::default(),
        large_table_state: {
            let mut s = TableState::default();
            s.select(Some(0));
            s
        },
        search_focus: 0,
        art_painter: RefCell::new(Painter::new(1, 1, Mode::HalfBlock)),
    };

    ftui::App::new(app)
        .screen_mode(ftui::ScreenMode::AltScreen)
        .run()
        .expect("failed to run prototype");
}
