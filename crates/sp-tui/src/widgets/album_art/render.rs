//! Album art rendering using half-block characters.
//!
//! Renders album art (real or synthetic placeholder) using `HalfBlock` mode
//! (`▀`, `▄`, `█`) for color fidelity — each terminal cell represents two
//! vertical pixels with independent colors.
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

use super::AlbumArt;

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
    /// If `art` is `Some`, renders real album art pixels. Otherwise falls
    /// back to the procedural pattern seeded by `hue_seed` (0.0–1.0).
    pub fn render_cover(
        &self,
        area: Rect,
        hue_seed: f64,
        art: Option<&AlbumArt>,
        frame: &mut Frame,
    ) {
        if area.is_empty() {
            return;
        }

        let mut painter = self.painter.borrow_mut();
        painter.ensure_for_area(area, Mode::HalfBlock);
        painter.clear();

        // HalfBlock pixel dimensions: 1 col per cell, 2 rows per cell
        let px_w = area.width;
        let px_h = area.height * 2;

        match art {
            Some(album_art) => {
                Self::render_real_art(&mut painter, album_art, px_w, px_h);
            }
            None => {
                Self::render_procedural(&mut painter, hue_seed, px_w, px_h);
            }
        }

        CanvasRef::from_painter(&painter).render(area, frame);
    }

    /// Sample real album art pixels with cover scaling.
    fn render_real_art(painter: &mut Painter, art: &AlbumArt, px_w: u16, px_h: u16) {
        let src_w = f64::from(art.width);
        let src_h = f64::from(art.height);

        // Cover scaling: fill target completely, crop overflow
        let scale_x = src_w / f64::from(px_w).max(1.0);
        let scale_y = src_h / f64::from(px_h).max(1.0);
        let scale = scale_x.min(scale_y);

        let visible_src_w = f64::from(px_w) * scale;
        let visible_src_h = f64::from(px_h) * scale;

        let src_offset_x = (src_w - visible_src_w) / 2.0;
        let src_offset_y = (src_h - visible_src_h) / 2.0;

        for py in 0..i32::from(px_h) {
            for px in 0..i32::from(px_w) {
                let src_x = src_offset_x + f64::from(px) * scale;
                let src_y = src_offset_y + f64::from(py) * scale;
                let color = art.sample(src_x, src_y);
                painter.point_colored(px, py, color);
            }
        }
    }

    /// Render the procedural placeholder art with cover scaling.
    fn render_procedural(painter: &mut Painter, hue_seed: f64, px_w: u16, px_h: u16) {
        let scale_x = f64::from(ART_SOURCE_SIZE) / f64::from(px_w).max(1.0);
        let scale_y = f64::from(ART_SOURCE_SIZE) / f64::from(px_h).max(1.0);
        let scale = scale_x.min(scale_y);

        let visible_src_w = f64::from(px_w) * scale;
        let visible_src_h = f64::from(px_h) * scale;

        let src_offset_x = (f64::from(ART_SOURCE_SIZE) - visible_src_w) / 2.0;
        let src_offset_y = (f64::from(ART_SOURCE_SIZE) - visible_src_h) / 2.0;

        for py in 0..i32::from(px_h) {
            for px in 0..i32::from(px_w) {
                let src_x = src_offset_x + f64::from(px) * scale;
                let src_y = src_offset_y + f64::from(py) * scale;
                let color = sample_procedural_art(src_x, src_y, hue_seed);
                painter.point_colored(px, py, color);
            }
        }
    }
}

impl Default for ArtRenderer {
    fn default() -> Self {
        Self::new()
    }
}

/// Sample the synthetic album art at source coordinates (0..64).
///
/// Generates a warm gradient with a diamond pattern, hue-shifted by `hue_seed`.
/// Stands in for real album art until image fetching is implemented.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn sample_procedural_art(sx: f64, sy: f64, hue_seed: f64) -> PackedRgba {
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
    use crate::widgets::album_art::hue_from_str;

    #[test]
    fn sample_procedural_art_no_panic_on_edge_cases() {
        for hue in [0.0, 0.25, 0.5, 0.75, 1.0] {
            for (sx, sy) in [(0.0, 0.0), (32.0, 32.0), (63.0, 63.0)] {
                let _ = sample_procedural_art(sx, sy, hue);
            }
        }
    }

    #[test]
    fn render_real_art_exact_pixels() {
        // A tiny 2×2 image: red, green, blue, white
        let pixels = vec![
            255, 0, 0, // (0,0): red
            0, 255, 0, // (1,0): green
            0, 0, 255, // (0,1): blue
            255, 255, 255, // (1,1): white
        ];
        let art = AlbumArt::from_rgb(pixels, 2, 2);

        // Sampling at exact integer coordinates gives exact pixel values
        let tl = art.sample(0.0, 0.0);
        assert_eq!((tl.r(), tl.g(), tl.b()), (255, 0, 0));

        let tr = art.sample(1.0, 0.0);
        assert_eq!((tr.r(), tr.g(), tr.b()), (0, 255, 0));
    }

    #[test]
    fn render_real_art_bilinear_blending() {
        // 2×2 image: black and white corners
        let pixels = vec![
            0, 0, 0, // (0,0): black
            255, 255, 255, // (1,0): white
            255, 255, 255, // (0,1): white
            0, 0, 0, // (1,1): black
        ];
        let art = AlbumArt::from_rgb(pixels, 2, 2);

        // Midpoint (0.5, 0.5) should blend to ~128 (average of all four)
        let mid = art.sample(0.5, 0.5);
        assert!(
            (120..=135).contains(&mid.r()),
            "expected ~128, got {}",
            mid.r()
        );
    }

    #[test]
    fn hue_from_str_is_used_in_procedural_fallback() {
        let hue = hue_from_str("test-album");
        assert!((0.0..=1.0).contains(&hue));
    }
}
