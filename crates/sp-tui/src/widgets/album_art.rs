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

    /// Sample a pixel at the given source coordinates using nearest-neighbor.
    ///
    /// Coordinates are clamped to image bounds.
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn sample(&self, x: f64, y: f64) -> PackedRgba {
        let ix = (x.round() as u32).min(self.width.saturating_sub(1));
        let iy = (y.round() as u32).min(self.height.saturating_sub(1));
        let idx = ((iy * self.width + ix) * 3) as usize;

        if idx + 2 < self.pixels.len() {
            PackedRgba::rgb(self.pixels[idx], self.pixels[idx + 1], self.pixels[idx + 2])
        } else {
            PackedRgba::rgb(0, 0, 0)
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

        // Negative / out-of-bounds should clamp, not panic
        let c = art.sample(-1.0, -1.0);
        assert_eq!(c.r(), 255); // (0,0) = red

        let c = art.sample(100.0, 100.0);
        assert_eq!(c.r(), 128); // (1,1) = gray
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
