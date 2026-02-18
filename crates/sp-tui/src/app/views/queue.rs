//! Queue view — upcoming tracks in the playback queue.

use ftui::Frame;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::widgets::StatefulWidget;
use ftui::widgets::Widget;
use ftui::widgets::paragraph::Paragraph;

use super::super::TuiApp;
use crate::widgets;
use crate::widgets::tracklist;

impl TuiApp {
    pub(in crate::app) fn view_queue(&self, area: Rect, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        let chunks = Flex::vertical()
            .constraints([
                Constraint::Fixed(1), // heading
                Constraint::Fixed(1), // spacer
                Constraint::Min(1),   // track table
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
            let table =
                tracklist::track_table(&self.queue_tracks, self.playing_track_id(), &self.theme);

            let mut state = self.queue_table_state.clone();
            StatefulWidget::render(&table, chunks[2], frame, &mut state);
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
