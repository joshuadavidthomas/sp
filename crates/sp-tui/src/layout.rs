//! Responsive layout model for the application shell.
//!
//! The shell splits the terminal into a content area and a persistent
//! now-playing bar at the bottom. Layout decisions adapt to the terminal
//! width via [`LayoutMode`].

use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;

/// Terminal size category for responsive layout decisions.
///
/// Determines the overall shell structure based on terminal width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutMode {
    /// Terminal width > 160 columns.
    ///
    /// Two-panel layout: sidebar (library/list) + main content side by
    /// side. Now-playing bar spans full width at the bottom.
    Wide,
    /// Terminal width 80–160 columns.
    ///
    /// Single content panel with now-playing bar at bottom. The standard
    /// layout for most terminal sizes.
    Medium,
    /// Terminal width < 80 columns.
    ///
    /// Compact mode: hide album name in bar, truncate aggressively,
    /// collapse non-essential elements.
    Narrow,
}

impl LayoutMode {
    /// Determine the layout mode from terminal width.
    #[must_use]
    pub fn from_width(width: u16) -> Self {
        if width > 160 {
            Self::Wide
        } else if width >= 80 {
            Self::Medium
        } else {
            Self::Narrow
        }
    }

    /// Whether the bar should show the album name row.
    #[must_use]
    pub fn show_album_in_bar(self) -> bool {
        !matches!(self, Self::Narrow)
    }

    /// Whether controls (volume, shuffle, repeat) should show in the bar.
    #[must_use]
    pub fn show_controls_in_bar(self) -> bool {
        !matches!(self, Self::Narrow)
    }
}

/// Full now-playing bar height: separator (1) + title (1) + artist (1) + album (1) + progress (1).
pub const BAR_HEIGHT: u16 = 5;

/// Compact bar height: separator (1) + title (1) + artist (1) + progress (1).
pub const BAR_HEIGHT_COMPACT: u16 = 4;

/// Height of the bottom nav/help line.
pub const NAV_HEIGHT: u16 = 1;

/// Minimum terminal width for the TUI to render.
pub const MIN_WIDTH: u16 = 40;

/// Minimum terminal height for the TUI to render.
pub const MIN_HEIGHT: u16 = 10;

/// Compute the now-playing bar height based on layout mode and available height.
#[must_use]
pub fn bar_height(mode: LayoutMode, height: u16) -> u16 {
    if mode.show_album_in_bar() && height >= 20 {
        BAR_HEIGHT
    } else {
        BAR_HEIGHT_COMPACT
    }
}

/// Whether the terminal is too small to render anything useful.
#[must_use]
pub fn is_too_small(width: u16, height: u16) -> bool {
    width < MIN_WIDTH || height < MIN_HEIGHT
}

/// Split the terminal area into content, bar, and nav regions.
///
/// Returns `(content_area, bar_area, nav_area)`.
pub fn split_shell(area: Rect, mode: LayoutMode) -> (Rect, Rect, Rect) {
    let bar_h = bar_height(mode, area.height);
    let regions = Flex::vertical()
        .constraints([
            Constraint::Min(1),
            Constraint::Fixed(bar_h),
            Constraint::Fixed(NAV_HEIGHT),
        ])
        .split(area);
    (regions[0], regions[1], regions[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_mode_wide_above_160() {
        assert_eq!(LayoutMode::from_width(161), LayoutMode::Wide);
        assert_eq!(LayoutMode::from_width(200), LayoutMode::Wide);
    }

    #[test]
    fn layout_mode_medium_80_to_160() {
        assert_eq!(LayoutMode::from_width(80), LayoutMode::Medium);
        assert_eq!(LayoutMode::from_width(120), LayoutMode::Medium);
        assert_eq!(LayoutMode::from_width(160), LayoutMode::Medium);
    }

    #[test]
    fn layout_mode_narrow_below_80() {
        assert_eq!(LayoutMode::from_width(79), LayoutMode::Narrow);
        assert_eq!(LayoutMode::from_width(40), LayoutMode::Narrow);
        assert_eq!(LayoutMode::from_width(0), LayoutMode::Narrow);
    }

    #[test]
    fn album_row_hidden_in_narrow() {
        assert!(LayoutMode::Wide.show_album_in_bar());
        assert!(LayoutMode::Medium.show_album_in_bar());
        assert!(!LayoutMode::Narrow.show_album_in_bar());
    }

    #[test]
    fn controls_hidden_in_narrow() {
        assert!(LayoutMode::Wide.show_controls_in_bar());
        assert!(LayoutMode::Medium.show_controls_in_bar());
        assert!(!LayoutMode::Narrow.show_controls_in_bar());
    }

    #[test]
    fn bar_height_full_on_tall_medium() {
        assert_eq!(bar_height(LayoutMode::Medium, 30), BAR_HEIGHT);
        assert_eq!(bar_height(LayoutMode::Wide, 30), BAR_HEIGHT);
    }

    #[test]
    fn bar_height_compact_on_short_terminal() {
        assert_eq!(bar_height(LayoutMode::Medium, 19), BAR_HEIGHT_COMPACT);
    }

    #[test]
    fn bar_height_compact_in_narrow() {
        assert_eq!(bar_height(LayoutMode::Narrow, 30), BAR_HEIGHT_COMPACT);
    }

    #[test]
    fn is_too_small_below_minimums() {
        assert!(is_too_small(39, 24));
        assert!(is_too_small(80, 9));
        assert!(is_too_small(30, 5));
    }

    #[test]
    fn is_too_small_at_minimums() {
        assert!(!is_too_small(40, 10));
        assert!(!is_too_small(80, 24));
    }
}
