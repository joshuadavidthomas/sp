//! Search view — text input with grouped results list.

use ftui::Frame;
use ftui::Style;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::text::Line;
use ftui::text::Span;
use ftui::widgets::StatefulWidget;
use ftui::widgets::Widget;
use ftui::widgets::list::List;
use ftui::widgets::list::ListItem;
use ftui::widgets::paragraph::Paragraph;

use super::super::SearchEntry;
use super::super::TuiApp;
use crate::widgets;

impl TuiApp {
    pub(in crate::app) fn view_search(&self, area: Rect, frame: &mut Frame) {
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
}
