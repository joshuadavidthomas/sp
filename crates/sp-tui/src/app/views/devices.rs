//! Device picker view — list of available playback targets.

use ftui::Frame;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::widgets::Widget;
use ftui::widgets::list::List;
use ftui::widgets::list::ListItem;
use ftui::widgets::paragraph::Paragraph;

use super::super::TuiApp;
use crate::widgets;

impl TuiApp {
    pub(in crate::app) fn view_devices(&self, area: Rect, frame: &mut Frame) {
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

            let item_count = items.len();
            let list = List::new(items)
                .style(self.theme.list_normal())
                .highlight_style(self.theme.list_selected())
                .highlight_symbol("▶ ");

            let mut state = self.device_list_state.clone();
            widgets::render_list_with_scrollbar(
                &list,
                item_count,
                &mut state,
                &self.theme,
                chunks[2],
                frame,
            );
        }

        widgets::render_help_line(
            "j/k navigate  g/G top/bottom  Enter/␣ transfer  Esc back  q back",
            &self.theme,
            chunks[3],
            frame,
        );
        widgets::render_error_overlay(self.error.as_deref(), &self.theme, area, frame);
    }
}
