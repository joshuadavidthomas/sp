//! Debug overlay — FPS counter, frame budget, degradation info.

use std::fmt::Write as _;

use ftui::Frame;
use ftui::layout::Rect;
use ftui::widgets::Widget;
use ftui::widgets::block::Block;
use ftui::widgets::borders::BorderType;
use ftui::widgets::borders::Borders;

use super::super::ActiveView;
use super::super::DebugStats;
use super::super::TuiApp;
use crate::theme;

impl TuiApp {
    /// Render the debug overlay. Zero heap allocations.
    #[allow(clippy::too_many_lines)]
    pub(in crate::app) fn render_debug_overlay(&self, area: Rect, frame: &mut Frame) {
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
