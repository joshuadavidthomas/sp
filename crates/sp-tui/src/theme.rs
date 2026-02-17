use std::fmt;

use ftui::PackedRgba;
use ftui::Style;
use ftui::StyleFlags;

/// Identifies a built-in theme by name.
///
/// Used for cycling, persistence, and the theme picker overlay.
/// Variant order defines the cycling order for the `t` keybind.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeName {
    #[default]
    Spotify,
    CatppuccinMocha,
    Nord,
    HighContrast,
}

impl ThemeName {
    /// All built-in themes in cycling order.
    pub const ALL: &[Self] = &[
        Self::Spotify,
        Self::CatppuccinMocha,
        Self::Nord,
        Self::HighContrast,
    ];

    /// The next theme in the cycling order, wrapping around.
    ///
    /// # Panics
    ///
    /// Panics if `self` is not present in [`ALL`](Self::ALL) — this is a
    /// bug, not a runtime condition, since `ALL` lists every variant.
    #[must_use]
    pub fn next(self) -> Self {
        let idx = Self::ALL
            .iter()
            .position(|&n| n == self)
            .expect("all variants are in ALL");
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    /// Human-readable display name for the theme.
    #[must_use]
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Spotify => "Spotify",
            Self::CatppuccinMocha => "Catppuccin Mocha",
            Self::Nord => "Nord",
            Self::HighContrast => "High Contrast",
        }
    }
}

impl fmt::Display for ThemeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

impl ThemeName {
    /// Config-file representation of the theme name.
    ///
    /// Lowercase, kebab-case — matches what users would write in TOML.
    #[must_use]
    pub fn as_config_str(self) -> &'static str {
        match self {
            Self::Spotify => "spotify",
            Self::CatppuccinMocha => "catppuccin-mocha",
            Self::Nord => "nord",
            Self::HighContrast => "high-contrast",
        }
    }

    /// Parse a config-file theme name string.
    ///
    /// Returns `None` for unrecognized values.
    #[must_use]
    pub fn from_config_str(s: &str) -> Option<Self> {
        match s.trim() {
            "spotify" => Some(Self::Spotify),
            "catppuccin-mocha" | "catppuccin_mocha" => Some(Self::CatppuccinMocha),
            "nord" => Some(Self::Nord),
            "high-contrast" | "high_contrast" => Some(Self::HighContrast),
            _ => None,
        }
    }
}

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

impl Theme {
    /// Construct the theme for a given [`ThemeName`].
    #[must_use]
    pub fn from_name(name: ThemeName) -> Self {
        match name {
            ThemeName::Spotify => Self::spotify(),
            ThemeName::CatppuccinMocha => Self::catppuccin_mocha(),
            ThemeName::Nord => Self::nord(),
            ThemeName::HighContrast => Self::high_contrast(),
        }
    }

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

    /// Catppuccin Mocha — pastel accents on warm dark background.
    ///
    /// Mauve as primary accent, with the full Catppuccin pastel palette
    /// for semantic colors. Warmer and softer than the Spotify theme.
    #[must_use]
    pub fn catppuccin_mocha() -> Self {
        // Catppuccin Mocha palette
        let base = PackedRgba::rgb(30, 30, 46);
        let crust = PackedRgba::rgb(17, 17, 27);
        let surface0 = PackedRgba::rgb(49, 50, 68);
        let surface1 = PackedRgba::rgb(69, 71, 90);
        let text = PackedRgba::rgb(205, 214, 244);
        let subtext1 = PackedRgba::rgb(186, 194, 222);
        let subtext0 = PackedRgba::rgb(166, 173, 200);
        let overlay1 = PackedRgba::rgb(127, 132, 156);
        let overlay0 = PackedRgba::rgb(108, 112, 134);
        let mauve = PackedRgba::rgb(203, 166, 247);
        let green = PackedRgba::rgb(166, 227, 161);
        let yellow = PackedRgba::rgb(249, 226, 175);
        let red = PackedRgba::rgb(243, 139, 168);
        let pink = PackedRgba::rgb(245, 194, 231);
        let blue = PackedRgba::rgb(137, 180, 250);

        Self {
            bg_deep: crust,
            bg_base: base,
            bg_surface: surface0,
            bg_overlay: PackedRgba::rgba(17, 17, 27, 128),
            bg_highlight: PackedRgba::rgba(203, 166, 247, 40),

            fg_primary: text,
            fg_secondary: subtext1,
            fg_muted: subtext0,
            fg_dim: overlay1,
            fg_disabled: overlay0,

            accent: mauve,
            accent_success: green,
            accent_warning: yellow,
            accent_error: red,

            progress_bar: mauve,
            progress_bar_bg: surface1,
            spectrum_low: blue,
            spectrum_high: pink,
            now_playing_indicator: mauve,

            debug_border_color: PackedRgba::rgb(137, 180, 250),
            debug_label: overlay1,
            debug_value: subtext1,
            debug_warn: yellow,
        }
    }

    /// Nord — muted blue/cyan accents on dark slate.
    ///
    /// Frost blue (nord8) as primary accent. Subdued and restrained,
    /// with the characteristic Nord blue tint across all surfaces.
    #[must_use]
    pub fn nord() -> Self {
        // Nord palette — semantic aliases for the numbered constants.
        // Polar Night (dark backgrounds)
        let polar_deep = PackedRgba::rgb(46, 52, 64); // nord0
        let polar_mid = PackedRgba::rgb(59, 66, 82); // nord1
        let polar_bright = PackedRgba::rgb(67, 76, 94); // nord2
        let polar_light = PackedRgba::rgb(76, 86, 106); // nord3
        // Snow Storm (light foregrounds)
        let snow_dim = PackedRgba::rgb(216, 222, 233); // nord4
        let snow_mid = PackedRgba::rgb(229, 233, 240); // nord5
        let snow_bright = PackedRgba::rgb(236, 239, 244); // nord6
        // Frost (blue accents)
        let frost_accent = PackedRgba::rgb(136, 192, 208); // nord8
        let frost_muted = PackedRgba::rgb(129, 161, 193); // nord9
        // Aurora (semantic colors)
        let aurora_red = PackedRgba::rgb(191, 97, 106); // nord11
        let aurora_yellow = PackedRgba::rgb(235, 203, 139); // nord13
        let aurora_green = PackedRgba::rgb(163, 190, 140); // nord14
        let aurora_purple = PackedRgba::rgb(180, 142, 173); // nord15

        Self {
            bg_deep: PackedRgba::rgb(36, 40, 50),
            bg_base: polar_deep,
            bg_surface: polar_mid,
            bg_overlay: PackedRgba::rgba(36, 40, 50, 128),
            bg_highlight: PackedRgba::rgba(136, 192, 208, 40),

            fg_primary: snow_bright,
            fg_secondary: snow_mid,
            fg_muted: snow_dim,
            fg_dim: polar_light,
            fg_disabled: polar_bright,

            accent: frost_accent,
            accent_success: aurora_green,
            accent_warning: aurora_yellow,
            accent_error: aurora_red,

            progress_bar: frost_accent,
            progress_bar_bg: polar_bright,
            spectrum_low: frost_accent,
            spectrum_high: aurora_purple,
            now_playing_indicator: frost_accent,

            debug_border_color: frost_muted,
            debug_label: polar_light,
            debug_value: snow_dim,
            debug_warn: aurora_yellow,
        }
    }

    /// High contrast — pure white on black with bold accent.
    ///
    /// Maximum readability for accessibility. No subtle grays; every
    /// foreground level is clearly distinguishable from the background.
    /// Cyan accent for high visibility without red-green dependency.
    #[must_use]
    pub fn high_contrast() -> Self {
        let white = PackedRgba::rgb(255, 255, 255);
        let light_gray = PackedRgba::rgb(200, 200, 200);
        let mid_gray = PackedRgba::rgb(150, 150, 150);
        let dark_gray = PackedRgba::rgb(100, 100, 100);
        let dim_gray = PackedRgba::rgb(70, 70, 70);
        let black = PackedRgba::rgb(0, 0, 0);
        let near_black = PackedRgba::rgb(15, 15, 15);
        let accent = PackedRgba::rgb(0, 255, 255); // Cyan — visible, no red-green issue

        Self {
            bg_deep: black,
            bg_base: near_black,
            bg_surface: PackedRgba::rgb(30, 30, 30),
            bg_overlay: PackedRgba::rgba(0, 0, 0, 180),
            bg_highlight: PackedRgba::rgba(0, 255, 255, 50),

            fg_primary: white,
            fg_secondary: light_gray,
            fg_muted: mid_gray,
            fg_dim: dark_gray,
            fg_disabled: dim_gray,

            accent,
            accent_success: PackedRgba::rgb(0, 255, 0),
            accent_warning: PackedRgba::rgb(255, 255, 0),
            accent_error: PackedRgba::rgb(255, 0, 0),

            progress_bar: accent,
            progress_bar_bg: dim_gray,
            spectrum_low: accent,
            spectrum_high: PackedRgba::rgb(255, 0, 255), // Magenta
            now_playing_indicator: accent,

            debug_border_color: accent,
            debug_label: dark_gray,
            debug_value: light_gray,
            debug_warn: PackedRgba::rgb(255, 255, 0),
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

    /// Album name in the hero view — dim, italic, recedes behind everything.
    #[must_use]
    pub fn album_hero(&self) -> Style {
        Style::new().fg(self.fg_muted).attrs(StyleFlags::ITALIC)
    }

    /// Playback status badges — subtle indicators for shuffle/repeat/volume.
    #[must_use]
    pub fn status_badge(&self) -> Style {
        Style::new().fg(self.fg_dim)
    }

    /// Active playback status badge — for enabled states (shuffle on, repeat on).
    #[must_use]
    pub fn status_badge_active(&self) -> Style {
        Style::new().fg(self.accent)
    }

    /// Hero progress bar elapsed/total time labels.
    #[must_use]
    pub fn progress_time(&self) -> Style {
        Style::new().fg(self.fg_muted)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spotify_palette_has_expected_colors() {
        let t = Theme::spotify();

        // Foregrounds — exact RGB values from the original hardcoded palette
        assert_eq!(t.fg_primary, PackedRgba::rgb(255, 255, 255));
        assert_eq!(t.fg_secondary, PackedRgba::rgb(230, 230, 230));
        assert_eq!(t.fg_muted, PackedRgba::rgb(170, 170, 170));
        assert_eq!(t.fg_dim, PackedRgba::rgb(100, 100, 100));
        assert_eq!(t.fg_disabled, PackedRgba::rgb(60, 60, 60));

        // Accent — Spotify green
        assert_eq!(t.accent, PackedRgba::rgb(30, 215, 96));
        assert_eq!(t.accent_warning, PackedRgba::rgb(255, 200, 60));
        assert_eq!(t.accent_error, PackedRgba::rgb(255, 85, 85));

        // Highlight — semi-transparent green
        assert_eq!(t.bg_highlight, PackedRgba::rgba(30, 215, 96, 40));

        // Music
        assert_eq!(t.progress_bar, PackedRgba::rgb(30, 215, 96));
        assert_eq!(t.progress_bar_bg, PackedRgba::rgb(60, 60, 60));
        assert_eq!(t.spectrum_low, PackedRgba::rgb(30, 215, 96));
        assert_eq!(t.spectrum_high, PackedRgba::rgb(255, 100, 200));
        assert_eq!(t.now_playing_indicator, PackedRgba::rgb(30, 215, 96));

        // Debug
        assert_eq!(t.debug_border_color, PackedRgba::rgb(100, 100, 200));
        assert_eq!(t.debug_label, PackedRgba::rgb(140, 140, 180));
        assert_eq!(t.debug_value, PackedRgba::rgb(200, 200, 255));
        assert_eq!(t.debug_warn, PackedRgba::rgb(255, 180, 60));
    }

    #[test]
    fn default_is_spotify() {
        assert_eq!(Theme::default(), Theme::spotify());
    }

    #[test]
    fn style_methods_compose_palette_fields() {
        let t = Theme::spotify();

        // track_name: primary fg + bold
        assert_eq!(
            t.track_name(),
            Style::new().fg(t.fg_primary).attrs(StyleFlags::BOLD)
        );
        // artist: accent fg
        assert_eq!(t.artist(), Style::new().fg(t.accent));
        // album: muted fg
        assert_eq!(t.album(), Style::new().fg(t.fg_muted));
        // body: secondary fg
        assert_eq!(t.body(), Style::new().fg(t.fg_secondary));
        // error: accent_error + bold
        assert_eq!(
            t.error(),
            Style::new().fg(t.accent_error).attrs(StyleFlags::BOLD)
        );
        // list_selected: primary + highlight bg + bold
        assert_eq!(
            t.list_selected(),
            Style::new()
                .fg(t.fg_primary)
                .bg(t.bg_highlight)
                .attrs(StyleFlags::BOLD)
        );
        // progress_filled: progress_bar fg + progress_bar_bg bg
        assert_eq!(
            t.progress_filled(),
            Style::new().fg(t.progress_bar).bg(t.progress_bar_bg)
        );
    }

    #[test]
    fn foreground_hierarchy_descends() {
        verify_foreground_hierarchy(&Theme::spotify());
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

    #[test]
    fn catppuccin_mocha_hierarchy_descends() {
        verify_foreground_hierarchy(&Theme::catppuccin_mocha());
    }

    #[test]
    fn nord_hierarchy_descends() {
        verify_foreground_hierarchy(&Theme::nord());
    }

    #[test]
    fn high_contrast_hierarchy_descends() {
        verify_foreground_hierarchy(&Theme::high_contrast());
    }

    #[test]
    fn all_themes_are_distinct() {
        let themes = [
            Theme::spotify(),
            Theme::catppuccin_mocha(),
            Theme::nord(),
            Theme::high_contrast(),
        ];
        for (i, a) in themes.iter().enumerate() {
            for (j, b) in themes.iter().enumerate() {
                if i != j {
                    assert_ne!(a, b, "themes {i} and {j} should differ");
                }
            }
        }
    }

    #[test]
    fn catppuccin_mocha_uses_pastel_accent() {
        let t = Theme::catppuccin_mocha();
        // Mauve accent — neither pure white nor pure black
        assert_ne!(t.accent, PackedRgba::rgb(255, 255, 255));
        assert_ne!(t.accent, PackedRgba::rgb(0, 0, 0));
        // Mauve has high blue channel
        assert!(t.accent.b() > 200);
    }

    #[test]
    fn nord_uses_frost_accent() {
        let t = Theme::nord();
        // Nord8 (frost blue) as accent — distinctive blue-cyan
        assert!(t.accent.b() > t.accent.r());
        assert!(t.accent.g() > t.accent.r());
    }

    #[test]
    fn high_contrast_uses_pure_endpoints() {
        let t = Theme::high_contrast();
        // Primary fg is pure white
        assert_eq!(t.fg_primary, PackedRgba::rgb(255, 255, 255));
        // Deep bg is pure black
        assert_eq!(t.bg_deep, PackedRgba::rgb(0, 0, 0));
    }

    // ThemeName tests

    #[test]
    fn theme_name_default_is_spotify() {
        assert_eq!(ThemeName::default(), ThemeName::Spotify);
    }

    #[test]
    fn theme_name_all_contains_every_variant() {
        assert_eq!(ThemeName::ALL.len(), 4);
        assert!(ThemeName::ALL.contains(&ThemeName::Spotify));
        assert!(ThemeName::ALL.contains(&ThemeName::CatppuccinMocha));
        assert!(ThemeName::ALL.contains(&ThemeName::Nord));
        assert!(ThemeName::ALL.contains(&ThemeName::HighContrast));
    }

    #[test]
    fn theme_name_next_cycles_through_all() {
        let start = ThemeName::Spotify;
        let second = start.next();
        let third = second.next();
        let fourth = third.next();
        let wrapped = fourth.next();

        assert_eq!(second, ThemeName::CatppuccinMocha);
        assert_eq!(third, ThemeName::Nord);
        assert_eq!(fourth, ThemeName::HighContrast);
        assert_eq!(wrapped, ThemeName::Spotify); // wraps
    }

    #[test]
    fn theme_name_display_names_are_readable() {
        assert_eq!(ThemeName::Spotify.display_name(), "Spotify");
        assert_eq!(
            ThemeName::CatppuccinMocha.display_name(),
            "Catppuccin Mocha"
        );
        assert_eq!(ThemeName::Nord.display_name(), "Nord");
        assert_eq!(ThemeName::HighContrast.display_name(), "High Contrast");
    }

    #[test]
    fn theme_name_display_matches_display_name() {
        for &name in ThemeName::ALL {
            assert_eq!(format!("{name}"), name.display_name());
        }
    }

    #[test]
    fn from_name_matches_constructors() {
        assert_eq!(Theme::from_name(ThemeName::Spotify), Theme::spotify());
        assert_eq!(
            Theme::from_name(ThemeName::CatppuccinMocha),
            Theme::catppuccin_mocha()
        );
        assert_eq!(Theme::from_name(ThemeName::Nord), Theme::nord());
        assert_eq!(
            Theme::from_name(ThemeName::HighContrast),
            Theme::high_contrast()
        );
    }

    // Config string round-trip tests

    #[test]
    fn config_str_roundtrip_all_themes() {
        for &name in ThemeName::ALL {
            let s = name.as_config_str();
            let parsed = ThemeName::from_config_str(s);
            assert_eq!(
                parsed,
                Some(name),
                "config str roundtrip failed for {name:?} ({s:?})"
            );
        }
    }

    #[test]
    fn config_str_values() {
        assert_eq!(ThemeName::Spotify.as_config_str(), "spotify");
        assert_eq!(
            ThemeName::CatppuccinMocha.as_config_str(),
            "catppuccin-mocha"
        );
        assert_eq!(ThemeName::Nord.as_config_str(), "nord");
        assert_eq!(ThemeName::HighContrast.as_config_str(), "high-contrast");
    }

    #[test]
    fn from_config_str_accepts_underscores() {
        assert_eq!(
            ThemeName::from_config_str("catppuccin_mocha"),
            Some(ThemeName::CatppuccinMocha)
        );
        assert_eq!(
            ThemeName::from_config_str("high_contrast"),
            Some(ThemeName::HighContrast)
        );
    }

    #[test]
    fn from_config_str_trims_whitespace() {
        assert_eq!(
            ThemeName::from_config_str("  nord  "),
            Some(ThemeName::Nord)
        );
    }

    #[test]
    fn from_config_str_unknown_returns_none() {
        assert_eq!(ThemeName::from_config_str("unknown-theme"), None);
        assert_eq!(ThemeName::from_config_str(""), None);
    }

    /// Verify that the five foreground levels strictly descend in brightness.
    fn verify_foreground_hierarchy(t: &Theme) {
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
}
