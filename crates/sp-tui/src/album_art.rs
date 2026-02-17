//! Album art rendering using half-block characters.
//!
//! Renders synthetic album art as a placeholder until real image fetching
//! is implemented. Uses `HalfBlock` mode (`▀`, `▄`, `█`) for color fidelity —
//! each terminal cell represents two vertical pixels with independent colors.
//!
//! The "cover" scaling algorithm maintains aspect ratio and crops excess,
//! equivalent to CSS `object-fit: cover`. Album art is always square source
//! material, so the renderer scales to fill the destination area completely
//! and center-crops the overflow axis.

use std::cell::RefCell;

use ftui::PackedRgba;
use ftui::layout::Rect;
use ftui::render::cell::Cell;
use ftui::render::frame::Frame;
use ftui::widgets::Widget;
use ftui_extras::canvas::CanvasRef;
use ftui_extras::canvas::Mode;
use ftui_extras::canvas::Painter;

/// Source image size for the synthetic album art (square).
const ART_SOURCE_SIZE: u16 = 64;

/// Reusable painter for album art rendering.
///
/// Wrapped in `RefCell` because `view()` takes `&self` but the painter
/// needs mutable access to clear and redraw each frame.
pub struct ArtRenderer {
    painter: RefCell<Painter>,
}

impl ArtRenderer {
    /// Create a new art renderer.
    #[must_use]
    pub fn new() -> Self {
        Self {
            painter: RefCell::new(Painter::new(1, 1, Mode::HalfBlock)),
        }
    }

    /// Render album art filling the given area with "cover" scaling.
    ///
    /// The `hue_seed` value (0.0–1.0) shifts the color palette so each
    /// album has a visually distinct look. Pass a hash of the album ID
    /// or track name.
    pub fn render_cover(&self, area: Rect, hue_seed: f64, frame: &mut Frame) {
        if area.is_empty() {
            return;
        }

        let mut painter = self.painter.borrow_mut();
        painter.ensure_for_area(area, Mode::HalfBlock);
        painter.clear();

        // HalfBlock pixel dimensions: 1 col per cell, 2 rows per cell
        let px_w = area.width;
        let px_h = area.height * 2;

        // Cover scaling: find the scale factor that fills the target area
        // completely, then center-crop the source.
        let scale_x = f64::from(ART_SOURCE_SIZE) / f64::from(px_w).max(1.0);
        let scale_y = f64::from(ART_SOURCE_SIZE) / f64::from(px_h).max(1.0);
        // Use the smaller scale so the image overflows (cover), not underflows (contain)
        let scale = scale_x.min(scale_y);

        // How much of the source image is visible at this scale
        let visible_src_w = f64::from(px_w) * scale;
        let visible_src_h = f64::from(px_h) * scale;

        // Center crop offset into the source
        let src_offset_x = (f64::from(ART_SOURCE_SIZE) - visible_src_w) / 2.0;
        let src_offset_y = (f64::from(ART_SOURCE_SIZE) - visible_src_h) / 2.0;

        for py in 0..i32::from(px_h) {
            for px in 0..i32::from(px_w) {
                let src_x = src_offset_x + f64::from(px) * scale;
                let src_y = src_offset_y + f64::from(py) * scale;
                let color = sample_album_art(src_x, src_y, hue_seed);
                painter.point_colored(px, py, color);
            }
        }

        CanvasRef::from_painter(&painter).render(area, frame);
    }
}

impl Default for ArtRenderer {
    fn default() -> Self {
        Self::new()
    }
}

/// Compute a hue seed from a string (album ID, track name, etc.).
///
/// Returns a value in 0.0–1.0 suitable for [`ArtRenderer::render_cover`].
#[must_use]
pub fn hue_from_str(s: &str) -> f64 {
    // Simple hash-to-float: FNV-1a inspired, fast and well-distributed.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in s.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    // Map to 0.0–1.0. The modulo result fits in u32, so no precision loss.
    #[allow(clippy::cast_precision_loss)]
    let result = (hash % 1000) as f64 / 1000.0;
    result
}

/// Extract the dominant color from synthetic album art for a given hue seed.
///
/// Returns an accent-strength color derived from the art's palette.
/// Used for content-driven color tinting.
#[must_use]
#[allow(dead_code, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn dominant_color(hue_seed: f64) -> PackedRgba {
    // Sample the center of the diamond region where the brightest colors are.
    let color = sample_album_art(32.0, 32.0, hue_seed);
    // Boost saturation slightly for accent use.
    let r = (f64::from(color.r()) * 1.2).min(255.0) as u8;
    let g = (f64::from(color.g()) * 1.1).min(255.0) as u8;
    let b = (f64::from(color.b()) * 1.15).min(255.0) as u8;
    PackedRgba::rgb(r, g, b)
}

/// Sample the synthetic album art at source coordinates (0..64).
///
/// Generates a warm gradient with a diamond pattern, hue-shifted by `hue_seed`.
/// Stands in for real album art until image fetching is implemented.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn sample_album_art(sx: f64, sy: f64, hue_seed: f64) -> PackedRgba {
    let size = f64::from(ART_SOURCE_SIZE);
    let fx = (sx / size).clamp(0.0, 1.0);
    let fy = (sy / size).clamp(0.0, 1.0);

    // Hue rotation — shift the base palette
    let hue = hue_seed * std::f64::consts::TAU;
    let (hsin, hcos) = hue.sin_cos();

    // Base gradient with hue variation
    let base_r = 40.0 + fx * 80.0 + fy * 60.0;
    let base_g = 20.0 + fx * 40.0 + fy * 30.0;
    let base_b = 15.0 + fx * 20.0;

    // Apply hue rotation (simplified — rotate in RGB space)
    let mut r = base_r + hsin * 40.0 + hcos * 20.0;
    let mut g = base_g + hcos * 30.0 - hsin * 10.0;
    let mut b = base_b - hcos * 15.0 + hsin * 30.0;

    // Diamond pattern in center
    let cx = (fx - 0.5).abs();
    let cy = (fy - 0.5).abs();
    let diamond = cx + cy;

    if diamond < 0.25 {
        let t = 1.0 - diamond / 0.25;
        r = (r + t * (140.0 + hcos * 40.0)).min(255.0);
        g = (g + t * (100.0 + hsin * 40.0)).min(255.0);
        b = (b + t * (40.0 - hsin * 20.0 + hcos * 40.0)).min(255.0);
    } else if diamond < 0.35 {
        let t = 1.0 - (diamond - 0.25) / 0.1;
        r = (r + t * (80.0 + hcos * 30.0)).min(255.0);
        g = (g + t * (60.0 + hsin * 30.0)).min(255.0);
        b = (b + t * (50.0 + hcos * 20.0)).min(255.0);
    }

    // Clamp to valid range
    r = r.clamp(0.0, 255.0);
    g = g.clamp(0.0, 255.0);
    b = b.clamp(0.0, 255.0);

    PackedRgba::rgb(r as u8, g as u8, b as u8)
}

/// Fill a rectangular area with a solid background color.
#[allow(dead_code)] // Used by future views and tests.
pub(crate) fn fill_bg(area: Rect, frame: &mut Frame, color: PackedRgba) {
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            frame.buffer.set(x, y, Cell::from_char(' ').with_bg(color));
        }
    }
}

/// Dim a color by a factor (0.0 = black, 1.0 = unchanged).
#[allow(dead_code, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn dim_color(c: PackedRgba, factor: f64) -> PackedRgba {
    PackedRgba::rgba(
        (f64::from(c.r()) * factor) as u8,
        (f64::from(c.g()) * factor) as u8,
        (f64::from(c.b()) * factor) as u8,
        c.a(),
    )
}

/// Linearly interpolate between two colors.
#[allow(dead_code, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn lerp_color(a: PackedRgba, b: PackedRgba, t: f64) -> PackedRgba {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    PackedRgba::rgba(
        (f64::from(a.r()) * inv + f64::from(b.r()) * t).round() as u8,
        (f64::from(a.g()) * inv + f64::from(b.g()) * t).round() as u8,
        (f64::from(a.b()) * inv + f64::from(b.b()) * t).round() as u8,
        (f64::from(a.a()) * inv + f64::from(b.a()) * t).round() as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hue_from_str_deterministic() {
        let h1 = hue_from_str("album-1");
        let h2 = hue_from_str("album-1");
        assert!((h1 - h2).abs() < f64::EPSILON);
    }

    #[test]
    fn hue_from_str_different_inputs() {
        let h1 = hue_from_str("album-1");
        let h2 = hue_from_str("album-2");
        // Different inputs should produce different hues (not guaranteed but very likely)
        assert!((h1 - h2).abs() > f64::EPSILON);
    }

    #[test]
    fn hue_from_str_range() {
        for s in &["test", "hello", "album", "", "x"] {
            let h = hue_from_str(s);
            assert!((0.0..=1.0).contains(&h), "hue {h} out of range for {s:?}");
        }
    }

    #[test]
    fn dominant_color_varies_with_hue() {
        let c1 = dominant_color(0.0);
        let c2 = dominant_color(0.5);
        // Should produce visually different colors
        let dr = i16::from(c1.r()) - i16::from(c2.r());
        let dg = i16::from(c1.g()) - i16::from(c2.g());
        let db = i16::from(c1.b()) - i16::from(c2.b());
        let dist = (dr * dr + dg * dg + db * db) as f64;
        assert!(dist.sqrt() > 10.0, "colors too similar: {c1:?} vs {c2:?}");
    }

    #[test]
    fn sample_album_art_within_bounds() {
        for hue in [0.0, 0.25, 0.5, 0.75, 1.0] {
            for (sx, sy) in [(0.0, 0.0), (32.0, 32.0), (63.0, 63.0)] {
                let c = sample_album_art(sx, sy, hue);
                // All components should be valid (no overflow)
                assert!(c.r() <= 255);
                assert!(c.g() <= 255);
                assert!(c.b() <= 255);
            }
        }
    }

    #[test]
    fn lerp_color_endpoints() {
        let a = PackedRgba::rgb(0, 0, 0);
        let b = PackedRgba::rgb(255, 255, 255);
        let at_0 = lerp_color(a, b, 0.0);
        let at_1 = lerp_color(a, b, 1.0);
        assert_eq!(at_0, a);
        assert_eq!(at_1, b);
    }

    #[test]
    fn lerp_color_midpoint() {
        let a = PackedRgba::rgb(0, 0, 0);
        let b = PackedRgba::rgb(200, 100, 50);
        let mid = lerp_color(a, b, 0.5);
        assert_eq!(mid.r(), 100);
        assert_eq!(mid.g(), 50);
        assert_eq!(mid.b(), 25);
    }

    #[test]
    fn dim_color_zero_is_black() {
        let c = PackedRgba::rgb(200, 150, 100);
        let dimmed = dim_color(c, 0.0);
        assert_eq!(dimmed.r(), 0);
        assert_eq!(dimmed.g(), 0);
        assert_eq!(dimmed.b(), 0);
    }

    #[test]
    fn dim_color_one_is_unchanged() {
        let c = PackedRgba::rgb(200, 150, 100);
        let dimmed = dim_color(c, 1.0);
        assert_eq!(dimmed.r(), c.r());
        assert_eq!(dimmed.g(), c.g());
        assert_eq!(dimmed.b(), c.b());
    }
}
