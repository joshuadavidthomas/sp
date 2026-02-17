//! Album art — fetching, decoding, caching, and rendering.
//!
//! Real album art is fetched from public Spotify CDN URLs, decoded to
//! RGB pixels, and rendered with half-block characters. Until the real
//! image arrives, a procedural placeholder is shown (hue-shifted per album).

pub(crate) mod cache;
pub(crate) mod fetch;
mod render;

use ftui::PackedRgba;

pub(crate) use self::render::ArtRenderer;

/// Decoded album art — raw RGB pixel buffer with dimensions.
///
/// Created by [`fetch::decode_and_resize`] or [`AlbumArt::from_rgb`].
/// Passed to [`ArtRenderer::render_cover`] for terminal rendering.
#[derive(Debug, Clone)]
pub struct AlbumArt {
    /// Raw RGB pixels, row-major, 3 bytes per pixel (R, G, B).
    pub(crate) pixels: Vec<u8>,
    /// Image width in pixels.
    pub(crate) width: u32,
    /// Image height in pixels.
    pub(crate) height: u32,
}

impl AlbumArt {
    /// Create from raw RGB pixel data.
    ///
    /// `pixels` must be exactly `width * height * 3` bytes.
    ///
    /// # Panics
    ///
    /// Panics if `pixels.len() != width * height * 3`.
    #[must_use]
    pub fn from_rgb(pixels: Vec<u8>, width: u32, height: u32) -> Self {
        assert_eq!(
            pixels.len(),
            (width * height * 3) as usize,
            "pixel buffer size mismatch: expected {}×{}×3 = {}, got {}",
            width,
            height,
            width * height * 3,
            pixels.len(),
        );
        Self {
            pixels,
            width,
            height,
        }
    }

    /// Sample a pixel at the given source coordinates using bilinear interpolation.
    ///
    /// Blends the four nearest pixels weighted by fractional distance,
    /// producing smooth gradients instead of blocky nearest-neighbor artifacts.
    /// Coordinates are clamped to image bounds.
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        clippy::many_single_char_names
    )]
    pub fn sample(&self, x: f64, y: f64) -> PackedRgba {
        let max_x = f64::from(self.width.saturating_sub(1));
        let max_y = f64::from(self.height.saturating_sub(1));
        let cx = x.clamp(0.0, max_x);
        let cy = y.clamp(0.0, max_y);

        let x0 = cx.floor() as u32;
        let y0 = cy.floor() as u32;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);

        let fx = cx - cx.floor(); // fractional x (0.0–1.0)
        let fy = cy - cy.floor(); // fractional y (0.0–1.0)

        let tl = self.pixel_at(x0, y0);
        let tr = self.pixel_at(x1, y0);
        let bl = self.pixel_at(x0, y1);
        let br = self.pixel_at(x1, y1);

        // Bilinear blend: lerp horizontally, then vertically
        let red = blerp(tl.0, tr.0, bl.0, br.0, fx, fy);
        let green = blerp(tl.1, tr.1, bl.1, br.1, fx, fy);
        let blue = blerp(tl.2, tr.2, bl.2, br.2, fx, fy);

        PackedRgba::rgb(red as u8, green as u8, blue as u8)
    }

    /// Read the raw RGB triple at integer coordinates (no bounds check beyond index).
    #[allow(clippy::cast_possible_truncation)]
    fn pixel_at(&self, x: u32, y: u32) -> (f64, f64, f64) {
        let idx = ((y * self.width + x) * 3) as usize;
        if idx + 2 < self.pixels.len() {
            (
                f64::from(self.pixels[idx]),
                f64::from(self.pixels[idx + 1]),
                f64::from(self.pixels[idx + 2]),
            )
        } else {
            (0.0, 0.0, 0.0)
        }
    }

    /// Compute the dominant color by averaging all pixels.
    ///
    /// Returns a simple mean of all RGB values — fast and sufficient
    /// for tinting the UI based on album art colors.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn dominant_color(&self) -> PackedRgba {
        if self.pixels.is_empty() {
            return PackedRgba::rgb(128, 128, 128);
        }

        let pixel_count = self.pixels.len() / 3;
        if pixel_count == 0 {
            return PackedRgba::rgb(128, 128, 128);
        }

        let (r_sum, g_sum, b_sum) =
            self.pixels
                .chunks_exact(3)
                .fold((0u64, 0u64, 0u64), |(r, g, b), px| {
                    (
                        r + u64::from(px[0]),
                        g + u64::from(px[1]),
                        b + u64::from(px[2]),
                    )
                });

        let n = pixel_count as u64;
        PackedRgba::rgb((r_sum / n) as u8, (g_sum / n) as u8, (b_sum / n) as u8)
    }
}

/// Bilinear interpolation of a single channel across four corners.
///
/// `fx`/`fy` are the fractional position within the cell (0.0–1.0).
fn blerp(tl: f64, tr: f64, bl: f64, br: f64, fx: f64, fy: f64) -> f64 {
    let top = tl + (tr - tl) * fx;
    let bot = bl + (br - bl) * fx;
    top + (bot - top) * fy
}

/// Compute a hue seed from a string (album ID, track name, etc.).
///
/// Returns a value in 0.0–1.0 suitable for the procedural art fallback.
#[must_use]
pub fn hue_from_str(s: &str) -> f64 {
    // FNV-1a inspired hash → 0.0–1.0 range.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in s.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    #[allow(clippy::cast_precision_loss)]
    let result = (hash % 1000) as f64 / 1000.0;
    result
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
    fn album_art_from_rgb_valid() {
        let pixels = vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 128, 128, 128];
        let art = AlbumArt::from_rgb(pixels, 2, 2);
        assert_eq!(art.width, 2);
        assert_eq!(art.height, 2);
    }

    #[test]
    #[should_panic(expected = "pixel buffer size mismatch")]
    fn album_art_from_rgb_wrong_size_panics() {
        let _ = AlbumArt::from_rgb(vec![0; 10], 2, 2);
    }

    #[test]
    fn album_art_sample_clamps_to_bounds() {
        let pixels = vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 128, 128, 128];
        let art = AlbumArt::from_rgb(pixels, 2, 2);

        // Negative coords clamp to (0,0) = red
        let c = art.sample(-1.0, -1.0);
        assert_eq!((c.r(), c.g(), c.b()), (255, 0, 0));

        // Way out-of-bounds clamps to (1,1) = gray
        let c = art.sample(100.0, 100.0);
        assert_eq!((c.r(), c.g(), c.b()), (128, 128, 128));
    }

    #[test]
    fn album_art_bilinear_midpoint() {
        // Uniform color → midpoint sampling returns exact color
        let pixels = vec![80, 160, 240].repeat(4);
        let art = AlbumArt::from_rgb(pixels, 2, 2);

        let mid = art.sample(0.5, 0.5);
        assert_eq!((mid.r(), mid.g(), mid.b()), (80, 160, 240));
    }

    #[test]
    fn dominant_color_uniform_image() {
        // All pixels are the same color
        let pixels = vec![100, 150, 200].repeat(16);
        let art = AlbumArt::from_rgb(pixels, 4, 4);
        let dc = art.dominant_color();
        assert_eq!(dc.r(), 100);
        assert_eq!(dc.g(), 150);
        assert_eq!(dc.b(), 200);
    }

    #[test]
    fn dominant_color_mixed() {
        // Half red, half blue → average is (127, 0, 127) roughly
        let mut pixels = Vec::new();
        for _ in 0..2 {
            pixels.extend_from_slice(&[255, 0, 0]);
        }
        for _ in 0..2 {
            pixels.extend_from_slice(&[0, 0, 255]);
        }
        let art = AlbumArt::from_rgb(pixels, 2, 2);
        let dc = art.dominant_color();
        assert_eq!(dc.r(), 127);
        assert_eq!(dc.g(), 0);
        assert_eq!(dc.b(), 127);
    }
}
