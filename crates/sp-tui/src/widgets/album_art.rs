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
    fn sample_album_art_no_panic_on_edge_cases() {
        // Exercises corner coordinates and extreme hue values.
        // The real invariant is "no panic from the floating-point arithmetic."
        for hue in [0.0, 0.25, 0.5, 0.75, 1.0] {
            for (sx, sy) in [(0.0, 0.0), (32.0, 32.0), (63.0, 63.0)] {
                let _ = sample_album_art(sx, sy, hue);
            }
        }
    }
}
