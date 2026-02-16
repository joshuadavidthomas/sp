use ftui::PackedRgba;
use ftui::Style;
use ftui::StyleFlags;

// Semantic theme with palette fields, style methods, and built-in constructors.
//
// The palette is organized into five groups:
//
// - **Background levels** — layered depth from deepest to overlay highlight.
// - **Foreground levels** — five-tier text contrast hierarchy.
// - **Accent colors** — semantic accents for active, success, warning, error states.
// - **Music-specific** — progress bar, spectrum visualizer, now-playing indicator.
// - **Debug** — blue-tinted palette for debug overlay, visually distinct from the main UI.
//
// Style methods mirror the old free-function API (`track_name()`, `border()`, etc.)
// and compose palette fields into `Style` values used by the rendering layer.

/// Complete color palette and style factory for the TUI.
///
/// Each built-in theme is a constructor that returns a fully populated `Theme`.
/// Style methods combine palette fields into [`Style`] values — call them in
/// rendering code instead of constructing styles by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)] // Unused until Step 3 wires all call sites to use &Theme
pub struct Theme {
    // Background levels (darkest → lightest)
    /// Deepest background — behind everything, used for full-screen fills.
    pub bg_deep: PackedRgba,
    /// Base background — the default surface the UI sits on.
    pub bg_base: PackedRgba,
    /// Surface background — slightly raised panels, cards.
    pub bg_surface: PackedRgba,
    /// Overlay background — dimmed backdrop behind modals and popups.
    pub bg_overlay: PackedRgba,
    /// Highlight background — selection highlight (typically semi-transparent accent).
    pub bg_highlight: PackedRgba,

    // Foreground levels (brightest → dimmest)
    /// Primary foreground — track names, headers, selected items. Maximum emphasis.
    pub fg_primary: PackedRgba,
    /// Secondary foreground — body text, list items. Standard readable.
    pub fg_secondary: PackedRgba,
    /// Muted foreground — album names, supporting metadata. Recedes behind primary.
    pub fg_muted: PackedRgba,
    /// Dim foreground — timestamps, durations. De-emphasized but legible.
    pub fg_dim: PackedRgba,
    /// Disabled foreground — help text, unfocused borders. Lowest emphasis.
    pub fg_disabled: PackedRgba,

    // Accent colors
    /// Primary accent — active elements, focused borders, artist names, playing state.
    pub accent: PackedRgba,
    /// Success accent — confirmations, positive feedback.
    pub accent_success: PackedRgba,
    /// Warning accent — paused state, caution indicators.
    pub accent_warning: PackedRgba,
    /// Error accent — error messages, critical warnings.
    pub accent_error: PackedRgba,

    // Music-specific
    /// Progress bar fill color (elapsed portion).
    pub progress_bar: PackedRgba,
    /// Progress bar background color (remaining portion).
    pub progress_bar_bg: PackedRgba,
    /// Spectrum visualizer low-frequency color (bass end of gradient).
    pub spectrum_low: PackedRgba,
    /// Spectrum visualizer high-frequency color (treble end of gradient).
    pub spectrum_high: PackedRgba,
    /// Now-playing indicator color (the `♪` or `▶` glyph in track lists).
    pub now_playing_indicator: PackedRgba,

    // Debug overlay
    /// Debug panel border color.
    pub debug_border_color: PackedRgba,
    /// Debug label color (field names).
    pub debug_label: PackedRgba,
    /// Debug value color (field values, higher contrast than labels).
    pub debug_value: PackedRgba,
    /// Debug warning color (anomalous values).
    pub debug_warn: PackedRgba,
}

impl Default for Theme {
    fn default() -> Self {
        Self::spotify()
    }
}

#[allow(dead_code)] // Unused until Step 3 wires all call sites to use &Theme
impl Theme {
    // Built-in theme constructors

    /// Spotify-inspired dark theme — green accent on near-black background.
    ///
    /// This is the default theme and matches the original hardcoded palette.
    #[must_use]
    pub fn spotify() -> Self {
        Self {
            // Backgrounds
            bg_deep: PackedRgba::rgb(10, 10, 10),
            bg_base: PackedRgba::rgb(18, 18, 18),
            bg_surface: PackedRgba::rgb(30, 30, 30),
            bg_overlay: PackedRgba::rgba(0, 0, 0, 128),
            bg_highlight: PackedRgba::rgba(30, 215, 96, 40),

            // Foregrounds — five-level contrast hierarchy
            fg_primary: PackedRgba::rgb(255, 255, 255),
            fg_secondary: PackedRgba::rgb(230, 230, 230),
            fg_muted: PackedRgba::rgb(170, 170, 170),
            fg_dim: PackedRgba::rgb(100, 100, 100),
            fg_disabled: PackedRgba::rgb(60, 60, 60),

            // Accents
            accent: PackedRgba::rgb(30, 215, 96),
            accent_success: PackedRgba::rgb(30, 215, 96),
            accent_warning: PackedRgba::rgb(255, 200, 60),
            accent_error: PackedRgba::rgb(255, 85, 85),

            // Music
            progress_bar: PackedRgba::rgb(30, 215, 96),
            progress_bar_bg: PackedRgba::rgb(60, 60, 60),
            spectrum_low: PackedRgba::rgb(30, 215, 96),
            spectrum_high: PackedRgba::rgb(255, 100, 200),
            now_playing_indicator: PackedRgba::rgb(30, 215, 96),

            // Debug
            debug_border_color: PackedRgba::rgb(100, 100, 200),
            debug_label: PackedRgba::rgb(140, 140, 180),
            debug_value: PackedRgba::rgb(200, 200, 255),
            debug_warn: PackedRgba::rgb(255, 180, 60),
        }
    }

    // Style factory methods
    //
    // Each method composes palette fields into a `Style`. These mirror the
    // old free-function API and are the single source of truth for how
    // semantic roles map to visual styles.

    /// Track title — maximum emphasis, bold white.
    #[must_use]
    pub fn track_name(&self) -> Style {
        Style::new().fg(self.fg_primary).attrs(StyleFlags::BOLD)
    }

    /// Artist name — accent color, no bold.
    #[must_use]
    pub fn artist(&self) -> Style {
        Style::new().fg(self.accent)
    }

    /// Album name — muted foreground, recedes behind track and artist.
    #[must_use]
    pub fn album(&self) -> Style {
        Style::new().fg(self.fg_muted)
    }

    /// Body text — standard readable text, secondary foreground.
    #[must_use]
    pub fn body(&self) -> Style {
        Style::new().fg(self.fg_secondary)
    }

    /// Muted text — de-emphasized timestamps, metadata.
    #[must_use]
    pub fn muted(&self) -> Style {
        Style::new().fg(self.fg_dim)
    }

    /// Help text — lowest emphasis, keybinding hints.
    #[must_use]
    pub fn help(&self) -> Style {
        Style::new().fg(self.fg_disabled)
    }

    /// Error message — bold accent error, maximum urgency.
    #[must_use]
    pub fn error(&self) -> Style {
        Style::new().fg(self.accent_error).attrs(StyleFlags::BOLD)
    }

    /// Playing state indicator — bold accent.
    #[must_use]
    pub fn playing(&self) -> Style {
        Style::new().fg(self.accent).attrs(StyleFlags::BOLD)
    }

    /// Paused state indicator — warning accent, no bold.
    #[must_use]
    pub fn paused(&self) -> Style {
        Style::new().fg(self.accent_warning)
    }

    /// Unfocused border — disabled foreground, recedes.
    #[must_use]
    pub fn border(&self) -> Style {
        Style::new().fg(self.fg_disabled)
    }

    /// Focused border — accent color, draws the eye.
    #[must_use]
    pub fn border_focused(&self) -> Style {
        Style::new().fg(self.accent)
    }

    /// Selected list item — bold primary on highlight background.
    #[must_use]
    pub fn list_selected(&self) -> Style {
        Style::new()
            .fg(self.fg_primary)
            .bg(self.bg_highlight)
            .attrs(StyleFlags::BOLD)
    }

    /// Normal (unselected) list item — secondary foreground.
    #[must_use]
    pub fn list_normal(&self) -> Style {
        Style::new().fg(self.fg_secondary)
    }

    /// Active badge — bold accent, used for "Playing" badges and active filters.
    #[must_use]
    pub fn active_badge(&self) -> Style {
        Style::new().fg(self.accent).attrs(StyleFlags::BOLD)
    }

    /// Search result section header — bold accent.
    #[must_use]
    pub fn search_header(&self) -> Style {
        Style::new().fg(self.accent).attrs(StyleFlags::BOLD)
    }

    /// Progress bar — accent fill on dim background.
    #[must_use]
    pub fn progress_filled(&self) -> Style {
        Style::new().fg(self.progress_bar).bg(self.progress_bar_bg)
    }

    /// Debug panel border.
    #[must_use]
    pub fn debug_border(&self) -> Style {
        Style::new().fg(self.debug_border_color)
    }

    // Utility methods

    /// Interpolate a color between [`spectrum_low`](Self::spectrum_low) and
    /// [`spectrum_high`](Self::spectrum_high) based on `frac` (0.0 = low, 1.0 = high).
    ///
    /// Used to pre-compute per-band colors for the spectrum visualizer.
    #[must_use]
    pub fn spectrum_color(&self, frac: f64) -> PackedRgba {
        let inv = 1.0 - frac;
        let red = (f64::from(self.spectrum_low.r()) * inv
            + f64::from(self.spectrum_high.r()) * frac)
            .round()
            .clamp(0.0, 255.0);
        let green = (f64::from(self.spectrum_low.g()) * inv
            + f64::from(self.spectrum_high.g()) * frac)
            .round()
            .clamp(0.0, 255.0);
        let blue = (f64::from(self.spectrum_low.b()) * inv
            + f64::from(self.spectrum_high.b()) * frac)
            .round()
            .clamp(0.0, 255.0);
        // SAFETY: clamped to 0..=255 above
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        PackedRgba::rgb(red as u8, green as u8, blue as u8)
    }
}

// Legacy constants and free functions — kept for backward compatibility
// until all call sites in app.rs are migrated to use `&Theme` methods
// (Phase 4.5.1 Step 3). Delete this section after migration.

pub const GREEN: PackedRgba = PackedRgba::rgb(30, 215, 96);
pub const WHITE: PackedRgba = PackedRgba::rgb(255, 255, 255);
pub const BRIGHT: PackedRgba = PackedRgba::rgb(230, 230, 230);
pub const SECONDARY: PackedRgba = PackedRgba::rgb(170, 170, 170);
pub const MUTED: PackedRgba = PackedRgba::rgb(100, 100, 100);
pub const DIM: PackedRgba = PackedRgba::rgb(60, 60, 60);
pub const ERROR: PackedRgba = PackedRgba::rgb(255, 85, 85);
pub const HIGHLIGHT: PackedRgba = PackedRgba::rgba(30, 215, 96, 40);
pub const YELLOW: PackedRgba = PackedRgba::rgb(255, 200, 60);

pub const SPEC_LOW: PackedRgba = PackedRgba::rgb(30, 215, 96);
pub const SPEC_HIGH: PackedRgba = PackedRgba::rgb(255, 100, 200);

pub const DEBUG_BORDER: PackedRgba = PackedRgba::rgb(100, 100, 200);
pub const DEBUG_LABEL: PackedRgba = PackedRgba::rgb(140, 140, 180);
pub const DEBUG_VALUE: PackedRgba = PackedRgba::rgb(200, 200, 255);
pub const DEBUG_WARN: PackedRgba = PackedRgba::rgb(255, 180, 60);

#[must_use]
pub fn track_name() -> Style {
    Style::new().fg(WHITE).attrs(StyleFlags::BOLD)
}

#[must_use]
pub fn artist() -> Style {
    Style::new().fg(GREEN)
}

#[must_use]
pub fn album() -> Style {
    Style::new().fg(SECONDARY)
}

#[must_use]
pub fn body() -> Style {
    Style::new().fg(BRIGHT)
}

#[must_use]
pub fn muted() -> Style {
    Style::new().fg(MUTED)
}

#[must_use]
pub fn help() -> Style {
    Style::new().fg(DIM)
}

#[must_use]
pub fn error() -> Style {
    Style::new().fg(ERROR).attrs(StyleFlags::BOLD)
}

#[must_use]
pub fn playing() -> Style {
    Style::new().fg(GREEN).attrs(StyleFlags::BOLD)
}

#[must_use]
pub fn paused() -> Style {
    Style::new().fg(YELLOW)
}

#[must_use]
pub fn border() -> Style {
    Style::new().fg(DIM)
}

#[must_use]
pub fn border_focused() -> Style {
    Style::new().fg(GREEN)
}

#[must_use]
pub fn list_selected() -> Style {
    Style::new().fg(WHITE).bg(HIGHLIGHT).attrs(StyleFlags::BOLD)
}

#[must_use]
pub fn list_normal() -> Style {
    Style::new().fg(BRIGHT)
}

#[must_use]
pub fn active_badge() -> Style {
    Style::new().fg(GREEN).attrs(StyleFlags::BOLD)
}

#[must_use]
pub fn search_header() -> Style {
    Style::new().fg(GREEN).attrs(StyleFlags::BOLD)
}

#[must_use]
pub fn progress_filled() -> Style {
    Style::new().fg(GREEN).bg(DIM)
}

#[must_use]
pub fn debug_border() -> Style {
    Style::new().fg(DEBUG_BORDER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spotify_default_matches_legacy_constants() {
        let t = Theme::spotify();

        // Foregrounds match the legacy constants they replace
        assert_eq!(t.fg_primary, WHITE);
        assert_eq!(t.fg_secondary, BRIGHT);
        assert_eq!(t.fg_muted, SECONDARY);
        assert_eq!(t.fg_dim, MUTED);
        assert_eq!(t.fg_disabled, DIM);

        // Accent matches
        assert_eq!(t.accent, GREEN);
        assert_eq!(t.accent_warning, YELLOW);
        assert_eq!(t.accent_error, ERROR);

        // Highlight
        assert_eq!(t.bg_highlight, HIGHLIGHT);

        // Music-specific
        assert_eq!(t.progress_bar, GREEN);
        assert_eq!(t.progress_bar_bg, DIM);
        assert_eq!(t.spectrum_low, SPEC_LOW);
        assert_eq!(t.spectrum_high, SPEC_HIGH);
        assert_eq!(t.now_playing_indicator, GREEN);

        // Debug
        assert_eq!(t.debug_border_color, DEBUG_BORDER);
        assert_eq!(t.debug_label, DEBUG_LABEL);
        assert_eq!(t.debug_value, DEBUG_VALUE);
        assert_eq!(t.debug_warn, DEBUG_WARN);
    }

    #[test]
    fn default_is_spotify() {
        assert_eq!(Theme::default(), Theme::spotify());
    }

    #[test]
    fn style_methods_match_legacy_functions() {
        let t = Theme::spotify();

        // Every style method should produce the same Style as the legacy function
        assert_eq!(t.track_name(), track_name());
        assert_eq!(t.artist(), artist());
        assert_eq!(t.album(), album());
        assert_eq!(t.body(), body());
        assert_eq!(t.muted(), muted());
        assert_eq!(t.help(), help());
        assert_eq!(t.error(), error());
        assert_eq!(t.playing(), playing());
        assert_eq!(t.paused(), paused());
        assert_eq!(t.border(), border());
        assert_eq!(t.border_focused(), border_focused());
        assert_eq!(t.list_selected(), list_selected());
        assert_eq!(t.list_normal(), list_normal());
        assert_eq!(t.active_badge(), active_badge());
        assert_eq!(t.search_header(), search_header());
        assert_eq!(t.progress_filled(), progress_filled());
        assert_eq!(t.debug_border(), debug_border());
    }

    #[test]
    fn foreground_hierarchy_descends() {
        // Primary > secondary > muted > dim > disabled
        // Verify each level is dimmer than the previous (sum of RGB channels decreases).
        let t = Theme::spotify();
        let levels = [
            t.fg_primary,
            t.fg_secondary,
            t.fg_muted,
            t.fg_dim,
            t.fg_disabled,
        ];
        for pair in levels.windows(2) {
            let brighter = u32::from(pair[0].r()) + u32::from(pair[0].g()) + u32::from(pair[0].b());
            let dimmer = u32::from(pair[1].r()) + u32::from(pair[1].g()) + u32::from(pair[1].b());
            assert!(
                brighter > dimmer,
                "foreground hierarchy broken: {brighter} should be > {dimmer}"
            );
        }
    }

    #[test]
    fn spectrum_color_endpoints() {
        let t = Theme::spotify();

        // frac=0.0 → spectrum_low
        assert_eq!(t.spectrum_color(0.0), t.spectrum_low);
        // frac=1.0 → spectrum_high
        assert_eq!(t.spectrum_color(1.0), t.spectrum_high);
    }

    #[test]
    fn spectrum_color_midpoint() {
        let t = Theme::spotify();
        let mid = t.spectrum_color(0.5);

        // Midpoint should be between low and high for each channel
        let low_r = t.spectrum_low.r();
        let high_r = t.spectrum_high.r();
        let expected_r = ((f64::from(low_r) + f64::from(high_r)) / 2.0).round() as u8;
        assert_eq!(mid.r(), expected_r);
    }

    #[test]
    fn theme_is_copy() {
        let t = Theme::spotify();
        let t2 = t; // Copy
        assert_eq!(t, t2); // Both still usable
    }
}
