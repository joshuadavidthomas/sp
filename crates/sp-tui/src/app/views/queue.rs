//! Queue view — upcoming tracks in the playback queue.

use ftui::Frame;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::widgets::StatefulWidget;
use ftui::widgets::Widget;
use ftui::widgets::list::List;
use ftui::widgets::list::ListItem;
use ftui::widgets::paragraph::Paragraph;

use super::super::TuiApp;
use crate::fmt::format_artists;
use crate::fmt::format_duration;
use crate::widgets;

impl TuiApp {
    pub(in crate::app) fn view_queue(&self, area: Rect, frame: &mut Frame) {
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
}
