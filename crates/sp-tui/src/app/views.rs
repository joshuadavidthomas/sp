//! View rendering — dispatches to per-view submodules.
//!
//! Each view lives in its own file. This module wires the top-level
//! `render()` method that the ftui runtime calls every frame.

mod debug;
mod devices;
mod library_view;
mod queue;
mod search;
mod theme_picker;

use ftui::Frame;
use ftui::layout::Rect;
use ftui::widgets::Widget;
use ftui::widgets::paragraph::Paragraph;

use super::ActiveView;
use super::TuiApp;
use crate::layout;
use crate::widgets::hero;
use crate::widgets::playback_bar;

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

        // Immersive mode on now-playing: hero gets the full screen,
        // no playback bar (the hero already shows everything).
        let hide_bar = self.immersive && self.view == ActiveView::NowPlaying;

        if hide_bar {
            match self.view {
                ActiveView::NowPlaying => self.view_now_playing(area, frame),
                _ => unreachable!(),
            }
        } else {
            let (content_area, bar_area) = layout::split_shell(area, mode);

            match self.view {
                ActiveView::NowPlaying => self.view_now_playing(content_area, frame),
                ActiveView::Search => self.view_search(content_area, frame),
                ActiveView::Devices => self.view_devices(content_area, frame),
                ActiveView::Queue => self.view_queue(content_area, frame),
                ActiveView::Library => self.view_library(content_area, frame),
            }

            playback_bar::render(
                self.playback.as_ref(),
                self.display_progress(),
                &self.theme,
                mode,
                bar_area,
                frame,
            );
        }

        if self.show_debug {
            self.render_debug_overlay(area, frame);
        }

        if self.show_theme_picker {
            self.render_theme_picker_overlay(area, frame);
        }

        frame.set_cursor_visible(false);
    }

    fn view_now_playing(&self, area: Rect, frame: &mut Frame) {
        let playback = hero::PlaybackSnapshot {
            state: self.playback.as_ref(),
            error: self.error.as_deref(),
            display_progress: self.display_progress(),
            album_art: self.current_art.as_ref(),
        };
        let spectrum = hero::SpectrumState {
            bands: &self.spectrum,
            colors: &self.spectrum_colors,
            painter: &self.spectrum_painter,
        };
        hero::render(
            &playback,
            &self.theme,
            &self.art_renderer,
            &spectrum,
            self.immersive,
            area,
            frame,
        );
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
}
