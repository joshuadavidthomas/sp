//! Theme picker overlay — modal list with live preview.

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

use super::super::TuiApp;
use crate::theme;
use crate::widgets;

impl TuiApp {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub(in crate::app) fn render_theme_picker_overlay(&self, area: Rect, frame: &mut Frame) {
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
}
