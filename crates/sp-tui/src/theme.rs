use ftui::PackedRgba;
use ftui::Style;
use ftui::StyleFlags;

// Palette — green-accented dark theme
pub const GREEN: PackedRgba = PackedRgba::rgb(30, 215, 96);
pub const WHITE: PackedRgba = PackedRgba::rgb(255, 255, 255);
pub const BRIGHT: PackedRgba = PackedRgba::rgb(230, 230, 230);
pub const SECONDARY: PackedRgba = PackedRgba::rgb(170, 170, 170);
pub const MUTED: PackedRgba = PackedRgba::rgb(100, 100, 100);
pub const DIM: PackedRgba = PackedRgba::rgb(60, 60, 60);
pub const ERROR: PackedRgba = PackedRgba::rgb(255, 85, 85);
pub const HIGHLIGHT: PackedRgba = PackedRgba::rgba(30, 215, 96, 40);
pub const YELLOW: PackedRgba = PackedRgba::rgb(255, 200, 60);

// Spectrum visualizer colors
pub const SPEC_LOW: PackedRgba = PackedRgba::rgb(30, 215, 96);
pub const SPEC_HIGH: PackedRgba = PackedRgba::rgb(255, 100, 200);

// Text styles
pub fn track_name() -> Style {
    Style::new().fg(WHITE).attrs(StyleFlags::BOLD)
}

pub fn artist() -> Style {
    Style::new().fg(GREEN)
}

pub fn album() -> Style {
    Style::new().fg(SECONDARY)
}

pub fn body() -> Style {
    Style::new().fg(BRIGHT)
}

pub fn muted() -> Style {
    Style::new().fg(MUTED)
}

pub fn help() -> Style {
    Style::new().fg(DIM)
}

pub fn error() -> Style {
    Style::new().fg(ERROR).attrs(StyleFlags::BOLD)
}

pub fn playing() -> Style {
    Style::new().fg(GREEN).attrs(StyleFlags::BOLD)
}

pub fn paused() -> Style {
    Style::new().fg(YELLOW)
}

pub fn border() -> Style {
    Style::new().fg(DIM)
}

pub fn border_focused() -> Style {
    Style::new().fg(GREEN)
}

pub fn list_selected() -> Style {
    Style::new().fg(WHITE).bg(HIGHLIGHT).attrs(StyleFlags::BOLD)
}

pub fn list_normal() -> Style {
    Style::new().fg(BRIGHT)
}

pub fn active_badge() -> Style {
    Style::new().fg(GREEN).attrs(StyleFlags::BOLD)
}

pub fn search_header() -> Style {
    Style::new().fg(GREEN).attrs(StyleFlags::BOLD)
}

pub fn progress_filled() -> Style {
    Style::new().fg(GREEN).bg(DIM)
}

// Debug overlay styles
pub const DEBUG_BORDER: PackedRgba = PackedRgba::rgb(100, 100, 200);
pub const DEBUG_LABEL: PackedRgba = PackedRgba::rgb(140, 140, 180);
pub const DEBUG_VALUE: PackedRgba = PackedRgba::rgb(200, 200, 255);
pub const DEBUG_WARN: PackedRgba = PackedRgba::rgb(255, 180, 60);

pub fn debug_border() -> Style {
    Style::new().fg(DEBUG_BORDER)
}

pub fn debug_label() -> Style {
    Style::new().fg(DEBUG_LABEL)
}

pub fn debug_value() -> Style {
    Style::new().fg(DEBUG_VALUE)
}

pub fn debug_warn() -> Style {
    Style::new().fg(DEBUG_WARN).attrs(StyleFlags::BOLD)
}
