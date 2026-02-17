//! View rendering — all TUI views and overlays.
//!
//! Each view is a method on [`TuiApp`] that writes to the frame buffer.
//! Views are pure functions of the current state — no mutations.

use std::fmt::Write as _;

use ftui::Frame;
use ftui::Style;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::text::Line;
use ftui::text::Span;
use ftui::widgets::StatefulWidget;
use ftui::widgets::Widget;
use ftui::widgets::block::Block;
use ftui::widgets::borders::BorderType;
use ftui::widgets::borders::Borders;
use ftui::widgets::list::List;
use ftui::widgets::list::ListItem;
use ftui::widgets::list::ListState;
use ftui::widgets::paragraph::Paragraph;

use super::ActiveView;
use super::DebugStats;
use super::LibraryView;
use super::SearchEntry;
use super::TuiApp;
use crate::fmt::format_artists;
use crate::fmt::format_duration;
use crate::layout;
use crate::now_playing_bar;
use crate::now_playing_view;
use crate::theme;
use crate::widgets;

impl TuiApp {
    /// Render the full UI to the frame.
    pub(super) fn render(&self, frame: &mut Frame) {
        let area = Rect::new(0, 0, frame.width(), frame.height());

        if layout::is_too_small(area.width, area.height) {
            self.render_too_small(area, frame);
            frame.set_cursor_visible(false);
            return;
        }

        let mode = layout::LayoutMode::from_width(area.width);
        let (content_area, bar_area) = layout::split_shell(area, mode);

        match self.view {
            ActiveView::NowPlaying => self.view_now_playing(content_area, frame),
            ActiveView::Search => self.view_search(content_area, frame),
            ActiveView::Devices => self.view_devices(content_area, frame),
            ActiveView::Queue => self.view_queue(content_area, frame),
            ActiveView::Library => self.view_library(content_area, frame),
        }

        now_playing_bar::render(
            self.playback.as_ref(),
            self.display_progress(),
            &self.theme,
            mode,
            bar_area,
            frame,
        );

        if self.show_debug {
            self.render_debug_overlay(area, frame);
        }

        if self.show_theme_picker {
            self.render_theme_picker_overlay(area, frame);
        }

        frame.set_cursor_visible(false);
    }

    fn view_now_playing(&self, area: Rect, frame: &mut Frame) {
        let playback = now_playing_view::PlaybackSnapshot {
            state: self.playback.as_ref(),
            error: self.error.as_deref(),
            display_progress: self.display_progress(),
        };
        let spectrum = now_playing_view::SpectrumState {
            bands: &self.spectrum,
            colors: &self.spectrum_colors,
            painter: &self.spectrum_painter,
        };
        now_playing_view::render(
            &playback,
            &self.theme,
            &self.art_renderer,
            &spectrum,
            area,
            frame,
        );
    }

    fn view_search(&self, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        let chunks = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // search input
                Constraint::Fixed(1), // spacer
                Constraint::Min(1),   // results
                Constraint::Fixed(1), // help
            ])
            .split(area);

        let mut input = self.search_input.clone();
        input = input
            .with_style(Style::new().fg(self.theme.fg_primary))
            .with_cursor_style(Style::new().fg(self.theme.accent))
            .with_placeholder("Search…")
            .with_placeholder_style(self.theme.muted());
        input.render(chunks[0], frame);

        if self.search_entries.is_empty() {
            let msg = if self.search_input.value().is_empty() {
                "Type to search"
            } else {
                "No results"
            };
            Paragraph::new(msg)
                .style(self.theme.muted())
                .render(chunks[2], frame);
        } else {
            let items: Vec<ListItem> = self
                .search_entries
                .iter()
                .map(|entry| match entry {
                    SearchEntry::Header(label) => {
                        ListItem::new(Line::from(Span::styled(label, self.theme.search_header())))
                    }
                    SearchEntry::Track { display, .. }
                    | SearchEntry::Album { display }
                    | SearchEntry::Artist { display }
                    | SearchEntry::Playlist { display } => ListItem::new(format!("  {display}")),
                })
                .collect();

            let list = List::new(items)
                .style(self.theme.list_normal())
                .highlight_style(self.theme.list_selected())
                .highlight_symbol("▶ ");

            let mut state = self.search_list_state.clone();
            StatefulWidget::render(&list, chunks[2], frame, &mut state);
        }

        let help = if self.search_focused {
            "Enter search  Tab/↓ results  Esc cancel"
        } else {
            "/ search  j/k navigate  Enter/␣ play  Esc back  q back"
        };
        widgets::render_help_line(help, &self.theme, chunks[3], frame);
        widgets::render_error_overlay(self.error.as_deref(), &self.theme, area, frame);
    }

    fn view_devices(&self, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        let chunks = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // heading
                Constraint::Fixed(1), // spacer
                Constraint::Min(1),   // device list
                Constraint::Fixed(1), // help
            ])
            .split(area);

        Paragraph::new(" Devices")
            .style(self.theme.track_name())
            .render(chunks[0], frame);

        if self.devices.is_empty() {
            Paragraph::new("No devices found")
                .style(self.theme.muted())
                .render(chunks[2], frame);
        } else {
            let items: Vec<ListItem> = self
                .devices
                .iter()
                .map(|dev| {
                    let active = if dev.active.is_active() {
                        " ● active"
                    } else {
                        ""
                    };
                    ListItem::new(format!("{} ({}){active}", dev.name, dev.device_type,))
                })
                .collect();

            let list = List::new(items)
                .style(self.theme.list_normal())
                .highlight_style(self.theme.list_selected())
                .highlight_symbol("▶ ");

            let mut state = self.device_list_state.clone();
            StatefulWidget::render(&list, chunks[2], frame, &mut state);
        }

        widgets::render_help_line(
            "j/k navigate  Enter/␣ transfer  Esc back  q back",
            &self.theme,
            chunks[3],
            frame,
        );
        widgets::render_error_overlay(self.error.as_deref(), &self.theme, area, frame);
    }

    fn view_queue(&self, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        let chunks = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // heading
                Constraint::Fixed(1), // spacer
                Constraint::Min(1),   // track list
                Constraint::Fixed(1), // help
            ])
            .split(area);

        Paragraph::new(" Queue")
            .style(self.theme.track_name())
            .render(chunks[0], frame);

        if self.queue_tracks.is_empty() {
            Paragraph::new("Queue is empty")
                .style(self.theme.muted())
                .render(chunks[2], frame);
        } else {
            let items: Vec<ListItem> = self
                .queue_tracks
                .iter()
                .enumerate()
                .map(|(i, track)| {
                    let name = &track.name;
                    let artists = format_artists(&track.artists);
                    let dur = format_duration(track.duration);
                    let num = i + 1;
                    ListItem::new(format!("{num:>3}  {name} — {artists}  ({dur})"))
                })
                .collect();

            let list = List::new(items)
                .style(self.theme.list_normal())
                .highlight_style(self.theme.list_selected())
                .highlight_symbol("▶ ");

            let mut state = self.queue_list_state.clone();
            StatefulWidget::render(&list, chunks[2], frame, &mut state);
        }

        widgets::render_help_line(
            "j/k navigate  Enter/␣ play  Esc back  q back",
            &self.theme,
            chunks[3],
            frame,
        );
        widgets::render_error_overlay(self.error.as_deref(), &self.theme, area, frame);
    }

    fn view_library(&self, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        let chunks = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // tab bar / breadcrumb
                Constraint::Fixed(1), // spacer
                Constraint::Min(1),   // list
                Constraint::Fixed(1), // help
            ])
            .split(area);

        if self.library_breadcrumb.is_empty() {
            let tab_spans = vec![
                Span::styled(
                    " 1 Tracks ",
                    if self.library_view == LibraryView::SavedTracks {
                        self.theme.active_badge()
                    } else {
                        self.theme.body()
                    },
                ),
                Span::raw("  "),
                Span::styled(
                    " 2 Albums ",
                    if self.library_view == LibraryView::SavedAlbums {
                        self.theme.active_badge()
                    } else {
                        self.theme.body()
                    },
                ),
                Span::raw("  "),
                Span::styled(
                    " 3 Playlists ",
                    if self.library_view == LibraryView::SavedPlaylists {
                        self.theme.active_badge()
                    } else {
                        self.theme.body()
                    },
                ),
            ];
            Paragraph::new(Line::from_spans(tab_spans)).render(chunks[0], frame);
        } else {
            let crumb_text = self.library_breadcrumb_text();
            Paragraph::new(crumb_text)
                .style(self.theme.muted())
                .render(chunks[0], frame);
        }

        match self.library_view {
            LibraryView::SavedTracks
            | LibraryView::AlbumTracks { .. }
            | LibraryView::PlaylistTracks { .. } => {
                self.render_library_tracks(chunks[2], frame);
            }
            LibraryView::SavedAlbums | LibraryView::ArtistAlbums { .. } => {
                self.render_library_albums(chunks[2], frame);
            }
            LibraryView::SavedPlaylists => {
                self.render_library_playlists(chunks[2], frame);
            }
        }

        let help = match self.library_view {
            LibraryView::SavedTracks => {
                "j/k navigate  Enter/␣ play  1/2/3 tabs  h/⌫ back  Esc now playing  q back"
            }
            LibraryView::SavedAlbums | LibraryView::SavedPlaylists => {
                "j/k navigate  Enter/␣ open  1/2/3 tabs  h/⌫ back  Esc now playing  q back"
            }
            LibraryView::AlbumTracks { .. } | LibraryView::PlaylistTracks { .. } => {
                "j/k navigate  Enter/␣ play  h/⌫ back  q back"
            }
            LibraryView::ArtistAlbums { .. } => "j/k navigate  Enter/␣ open  h/⌫ back  q back",
        };
        widgets::render_help_line(help, &self.theme, chunks[3], frame);
        widgets::render_error_overlay(self.error.as_deref(), &self.theme, area, frame);
    }

    fn library_breadcrumb_text(&self) -> String {
        let mut parts: Vec<&str> = vec!["Library"];
        for crumb in &self.library_breadcrumb {
            parts.push(library_view_label(&crumb.view));
        }
        parts.push(library_view_label(&self.library_view));
        parts.join(" › ")
    }

    fn render_library_tracks(&self, area: Rect, frame: &mut Frame) {
        if self.library_tracks.is_empty() {
            let msg = match self.library_view {
                LibraryView::SavedTracks => "No saved tracks",
                LibraryView::AlbumTracks { .. } | LibraryView::PlaylistTracks { .. } => "No tracks",
                _ => "No items",
            };
            Paragraph::new(msg)
                .style(self.theme.muted())
                .render(area, frame);
            return;
        }

        let items: Vec<ListItem> = self
            .library_tracks
            .iter()
            .enumerate()
            .map(|(i, track)| {
                let name = &track.name;
                let artists = format_artists(&track.artists);
                let dur = format_duration(track.duration);
                let num = i + 1;
                ListItem::new(format!("{num:>3}  {name} — {artists}  ({dur})"))
            })
            .collect();

        let list = List::new(items)
            .style(self.theme.list_normal())
            .highlight_style(self.theme.list_selected())
            .highlight_symbol("▶ ");

        #[allow(clippy::cast_possible_truncation)]
        if self.library_tracks.len() < self.library_tracks_total as usize {
            let split = Flex::vertical()
                .constraints([Constraint::Min(1), Constraint::Fixed(1)])
                .split(area);

            let mut state = self.library_tracks_list_state.clone();
            StatefulWidget::render(&list, split[0], frame, &mut state);

            let info = format!(
                "Showing {}/{} — scroll down to load more",
                self.library_tracks.len(),
                self.library_tracks_total
            );
            Paragraph::new(info)
                .style(self.theme.muted())
                .render(split[1], frame);
        } else {
            let mut state = self.library_tracks_list_state.clone();
            StatefulWidget::render(&list, area, frame, &mut state);
        }
    }

    fn render_library_albums(&self, area: Rect, frame: &mut Frame) {
        if self.library_albums.is_empty() {
            let msg = match self.library_view {
                LibraryView::SavedAlbums => "No saved albums",
                LibraryView::ArtistAlbums { .. } => "No albums",
                _ => "No items",
            };
            Paragraph::new(msg)
                .style(self.theme.muted())
                .render(area, frame);
            return;
        }

        let items: Vec<ListItem> = self
            .library_albums
            .iter()
            .map(|album| {
                let display = if album.artists.is_empty() {
                    album.name.clone()
                } else {
                    format!("{} — {}", album.name, format_artists(&album.artists))
                };
                ListItem::new(format!("  {display}"))
            })
            .collect();

        let list = List::new(items)
            .style(self.theme.list_normal())
            .highlight_style(self.theme.list_selected())
            .highlight_symbol("▶ ");

        #[allow(clippy::cast_possible_truncation)]
        if self.library_albums.len() < self.library_albums_total as usize {
            let split = Flex::vertical()
                .constraints([Constraint::Min(1), Constraint::Fixed(1)])
                .split(area);

            let mut state = self.library_albums_list_state.clone();
            StatefulWidget::render(&list, split[0], frame, &mut state);

            let info = format!(
                "Showing {}/{} — scroll down to load more",
                self.library_albums.len(),
                self.library_albums_total
            );
            Paragraph::new(info)
                .style(self.theme.muted())
                .render(split[1], frame);
        } else {
            let mut state = self.library_albums_list_state.clone();
            StatefulWidget::render(&list, area, frame, &mut state);
        }
    }

    fn render_library_playlists(&self, area: Rect, frame: &mut Frame) {
        if self.library_playlists.is_empty() {
            Paragraph::new("No saved playlists")
                .style(self.theme.muted())
                .render(area, frame);
            return;
        }

        let items: Vec<ListItem> = self
            .library_playlists
            .iter()
            .map(|playlist| {
                let display = format!("{} — {}", playlist.name, playlist.owner);
                ListItem::new(format!("  {display}"))
            })
            .collect();

        let list = List::new(items)
            .style(self.theme.list_normal())
            .highlight_style(self.theme.list_selected())
            .highlight_symbol("▶ ");

        #[allow(clippy::cast_possible_truncation)]
        if self.library_playlists.len() < self.library_playlists_total as usize {
            let split = Flex::vertical()
                .constraints([Constraint::Min(1), Constraint::Fixed(1)])
                .split(area);

            let mut state = self.library_playlists_list_state.clone();
            StatefulWidget::render(&list, split[0], frame, &mut state);

            let info = format!(
                "Showing {}/{} — scroll down to load more",
                self.library_playlists.len(),
                self.library_playlists_total
            );
            Paragraph::new(info)
                .style(self.theme.muted())
                .render(split[1], frame);
        } else {
            let mut state = self.library_playlists_list_state.clone();
            StatefulWidget::render(&list, area, frame, &mut state);
        }
    }

    fn render_too_small(&self, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }
        let msg = format!(
            "Terminal too small ({}×{} minimum)",
            layout::MIN_WIDTH,
            layout::MIN_HEIGHT
        );
        let y = area.y + area.height / 2;
        if y < area.bottom() {
            let msg_area = Rect::new(area.x, y, area.width, 1);
            Paragraph::new(msg)
                .style(self.theme.muted())
                .render(msg_area, frame);
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn render_theme_picker_overlay(&self, area: Rect, frame: &mut Frame) {
        let themes = theme::ThemeName::ALL;
        let item_count = themes.len() as u16;
        let panel_h = (item_count + 5).min(area.height);
        let panel_w = 30u16.min(area.width.saturating_sub(4));
        if panel_w < 10 || panel_h < 5 {
            return;
        }

        // Dim the background.
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                if let Some(cell) = frame.buffer.get(x, y) {
                    let mut c = *cell;
                    c.fg = widgets::dim_color(c.fg, 0.3);
                    c.bg = widgets::dim_color(c.bg, 0.3);
                    frame.buffer.set(x, y, c);
                }
            }
        }

        let panel_x = area.x + (area.width.saturating_sub(panel_w)) / 2;
        let panel_y = area.y + (area.height.saturating_sub(panel_h)) / 2;
        let panel = Rect::new(panel_x, panel_y, panel_w, panel_h);

        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .title(" Theme ")
            .style(self.theme.border_focused());
        let inner = block.inner(panel);
        for y in panel.y..panel.bottom() {
            for x in panel.x..panel.right() {
                frame.buffer.set(
                    x,
                    y,
                    ftui::Cell::from_char(' ').with_bg(self.theme.bg_surface),
                );
            }
        }
        block.render(panel, frame);

        if inner.is_empty() {
            return;
        }

        let chunks = Flex::vertical()
            .constraints([
                Constraint::Min(1),   // theme list
                Constraint::Fixed(1), // help line
            ])
            .split(inner);

        let items: Vec<ListItem> = themes
            .iter()
            .map(|name| {
                let active = *name == self.theme_name;
                let marker = if active { " ●" } else { "" };
                let label = format!(" {}{marker}", name.display_name());
                let style = if active {
                    self.theme.active_badge()
                } else {
                    self.theme.list_normal()
                };
                ListItem::new(Line::from(Span::styled(label, style)))
            })
            .collect();

        let list = List::new(items)
            .style(Style::new().bg(self.theme.bg_surface))
            .highlight_style(self.theme.list_selected());
        let mut state = ListState::default();
        state.select(Some(self.theme_picker_selected));
        StatefulWidget::render(&list, chunks[0], frame, &mut state);

        widgets::render_help_line(
            "j/k navigate  ↵ confirm  esc cancel",
            &self.theme,
            chunks[1],
            frame,
        );
    }

    /// Render the debug overlay. Zero heap allocations.
    #[allow(clippy::too_many_lines)]
    fn render_debug_overlay(&self, area: Rect, frame: &mut Frame) {
        let panel_w: u16 = 40;
        let panel_h: u16 = 12;
        if area.width < panel_w + 2 || area.height < panel_h + 2 {
            return;
        }

        let x0 = area.right().saturating_sub(panel_w + 1);
        let y0 = area.y + 1;
        let inner_x = x0 + 1;
        let inner_w = panel_w.saturating_sub(2);

        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .title(" Debug (F1) ")
            .style(self.theme.debug_border());
        let panel_area = Rect::new(x0, y0, panel_w, panel_h);
        for y in y0..y0.saturating_add(panel_h) {
            for x in x0..x0.saturating_add(panel_w) {
                frame.buffer.set(x, y, ftui::Cell::from_char(' '));
            }
        }
        block.render(panel_area, frame);

        let mut row = y0 + 1;
        let mut fmt = StackFmt::new();
        let stats = &self.debug_stats;

        write_label(
            &mut frame.buffer,
            inner_x,
            row,
            "FPS: ",
            &self.theme,
            inner_w,
        );
        fmt.clear();
        let _ = write!(fmt, "{}", stats.fps);
        write_value(
            &mut frame.buffer,
            inner_x + 5,
            row,
            fmt.as_str(),
            &self.theme,
            inner_w.saturating_sub(5),
        );
        row += 1;

        let view_name = match self.view {
            ActiveView::NowPlaying => "Now Playing",
            ActiveView::Search => "Search",
            ActiveView::Devices => "Devices",
            ActiveView::Queue => "Queue",
            ActiveView::Library => "Library",
        };
        write_label(
            &mut frame.buffer,
            inner_x,
            row,
            "View: ",
            &self.theme,
            inner_w,
        );
        write_value(
            &mut frame.buffer,
            inner_x + 6,
            row,
            view_name,
            &self.theme,
            inner_w.saturating_sub(6),
        );
        row += 1;

        let deg = frame.degradation;
        write_label(
            &mut frame.buffer,
            inner_x,
            row,
            "Degradation: ",
            &self.theme,
            inner_w,
        );
        let deg_color = if deg.is_full() {
            self.theme.debug_value
        } else {
            self.theme.debug_warn
        };
        write_colored(
            &mut frame.buffer,
            inner_x + 13,
            row,
            deg.as_str(),
            deg_color,
            inner_w.saturating_sub(13),
        );
        row += 1;

        row = render_debug_budget(
            &mut frame.buffer,
            &mut fmt,
            stats,
            &self.theme,
            inner_x,
            row,
            inner_w,
        );

        if let Ok(painter) = self.spectrum_painter.try_borrow() {
            let (pw, ph) = painter.size();
            if pw > 0 && ph > 0 {
                fmt.clear();
                let _ = write!(fmt, "Spectrum: {pw}x{ph} sub-px");
                write_value(
                    &mut frame.buffer,
                    inner_x,
                    row,
                    fmt.as_str(),
                    &self.theme,
                    inner_w,
                );
            }
        }
    }
}

fn library_view_label(view: &LibraryView) -> &str {
    match view {
        LibraryView::SavedTracks => "Tracks",
        LibraryView::SavedAlbums => "Albums",
        LibraryView::SavedPlaylists => "Playlists",
        LibraryView::AlbumTracks { album_name, .. } => album_name,
        LibraryView::ArtistAlbums { artist_name, .. } => artist_name,
        LibraryView::PlaylistTracks { playlist_name, .. } => playlist_name,
    }
}

fn render_debug_budget(
    buf: &mut ftui::Buffer,
    fmt: &mut StackFmt,
    stats: &DebugStats,
    theme: &theme::Theme,
    x: u16,
    mut row: u16,
    w: u16,
) -> u16 {
    if !stats.has_budget {
        write_label(buf, x, row, "Budget: no data yet", theme, w);
        return row + 1;
    }

    let frame_ms = stats.frame_time_us / 1000.0;
    let budget_ms = stats.budget_us / 1000.0;
    let over = frame_ms > budget_ms;

    write_label(buf, x, row, "Frame: ", theme, w);
    fmt.clear();
    let _ = write!(fmt, "{frame_ms:.2}ms / {budget_ms:.1}ms");
    let color = if over {
        theme.debug_warn
    } else {
        theme.debug_value
    };
    write_colored(buf, x + 7, row, fmt.as_str(), color, w.saturating_sub(7));
    row += 1;

    fmt.clear();
    let _ = write!(fmt, "PID: {:.3}  E: {:.2}", stats.pid_output, stats.e_value);
    write_value(buf, x, row, fmt.as_str(), theme, w);
    row += 1;

    let decision_str = stats.decision.as_str();
    let decision_color = match stats.decision {
        ftui::render::budget::BudgetDecision::Hold => theme.debug_value,
        _ => theme.debug_warn,
    };
    write_label(buf, x, row, "Decision: ", theme, w);
    write_colored(
        buf,
        x + 10,
        row,
        decision_str,
        decision_color,
        w.saturating_sub(10),
    );
    row += 1;

    if stats.in_warmup {
        write_label(buf, x, row, "  (e-process warming up)", theme, w);
        row += 1;
    }

    fmt.clear();
    let _ = write!(fmt, "Frame #{}", stats.frame_idx);
    write_label(buf, x, row, fmt.as_str(), theme, w);
    row + 1
}

// Stack-allocated formatter for the debug overlay (128 bytes).
struct StackFmt {
    buf: [u8; 128],
    len: usize,
}

impl StackFmt {
    fn new() -> Self {
        Self {
            buf: [0; 128],
            len: 0,
        }
    }

    fn clear(&mut self) {
        self.len = 0;
    }

    fn as_str(&self) -> &str {
        std::str::from_utf8(&self.buf[..self.len]).unwrap_or("?")
    }
}

impl std::fmt::Write for StackFmt {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let bytes = s.as_bytes();
        let avail = self.buf.len() - self.len;
        let n = bytes.len().min(avail);
        self.buf[self.len..self.len + n].copy_from_slice(&bytes[..n]);
        self.len += n;
        Ok(())
    }
}

fn write_label(
    buf: &mut ftui::Buffer,
    x: u16,
    y: u16,
    text: &str,
    theme: &theme::Theme,
    max_w: u16,
) {
    write_colored(buf, x, y, text, theme.debug_label, max_w);
}

fn write_value(
    buf: &mut ftui::Buffer,
    x: u16,
    y: u16,
    text: &str,
    theme: &theme::Theme,
    max_w: u16,
) {
    write_colored(buf, x, y, text, theme.debug_value, max_w);
}

fn write_colored(
    buf: &mut ftui::Buffer,
    x: u16,
    y: u16,
    text: &str,
    fg: ftui::PackedRgba,
    max_w: u16,
) {
    for (i, ch) in text.chars().enumerate() {
        let col = x.saturating_add(u16::try_from(i).unwrap_or(u16::MAX));
        if i >= usize::from(max_w) {
            break;
        }
        buf.set(col, y, ftui::Cell::from_char(ch).with_fg(fg));
    }
}
