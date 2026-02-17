//! Image fetching, decoding, and resizing for album art.
//!
//! Fetches album art from public Spotify CDN URLs, decodes JPEG/PNG to
//! raw RGB pixels, and resizes to a terminal-friendly resolution (64×64).
//! All operations are async and designed to run in background tasks via
//! `Cmd::task`, with the TUI showing a procedural placeholder until the
//! real image arrives.

use std::io::Cursor;

use image::ImageReader;
use image::imageops::FilterType;

use super::AlbumArt;

/// Target dimension for decoded album art (square).
///
/// On a 200-col terminal with 40% art area, the `HalfBlock` pixel grid
/// is ~80×80. 128×128 gives comfortable headroom for bilinear sampling
/// without upscaling artifacts, at only ~48KB per image.
const TARGET_SIZE: u32 = 128;

/// Errors that can occur during album art fetching and decoding.
#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("HTTP request failed: {source}")]
    Http {
        #[source]
        source: reqwest::Error,
    },

    #[error("image decode failed: {source}")]
    Decode {
        #[source]
        source: image::ImageError,
    },
}

/// Pick the best image URL from a list of Spotify image URLs.
///
/// Spotify provides multiple sizes (typically 640px, 300px, 64px),
/// ordered largest-first. We pick the 300px version if available — the
/// 640px source is overkill for 128×128 decode and wastes bandwidth.
/// Falls back to the largest available.
///
/// Returns `None` if the list is empty.
#[must_use]
pub fn pick_image_url(images: &[String]) -> Option<&str> {
    if images.is_empty() {
        return None;
    }
    // Spotify typically provides [640, 300, 64], ordered largest-first.
    // Pick index 1 (300px) when available — good source for 128×128 decode
    // without the bandwidth cost of 640px. Fall back to first if only one.
    let idx = usize::from(images.len() >= 2);
    Some(&images[idx])
}

/// Fetch and decode album art from a URL.
///
/// Downloads the image via HTTP GET, decodes JPEG/PNG, resizes to
/// 64×64, and returns the raw RGB pixel buffer.
///
/// This is a blocking function intended to be called from a
/// `Cmd::task` closure (which runs on a background thread with
/// `block_on`).
pub fn fetch_album_art(
    url: &str,
    client: &reqwest::blocking::Client,
) -> Result<AlbumArt, FetchError> {
    let bytes = client
        .get(url)
        .send()
        .map_err(|source| FetchError::Http { source })?
        .bytes()
        .map_err(|source| FetchError::Http { source })?;

    decode_and_resize(&bytes)
}

/// Decode image bytes and resize to the target dimensions.
///
/// Accepts any format supported by the `image` crate (JPEG, PNG).
/// Returns the decoded and resized pixel data as an [`AlbumArt`].
pub fn decode_and_resize(bytes: &[u8]) -> Result<AlbumArt, FetchError> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| FetchError::Decode {
            source: image::ImageError::IoError(e),
        })?;

    let img = reader
        .decode()
        .map_err(|source| FetchError::Decode { source })?;

    let resized = img.resize_exact(TARGET_SIZE, TARGET_SIZE, FilterType::Lanczos3);

    let rgb = resized.into_rgb8();
    let (width, height) = rgb.dimensions();

    Ok(AlbumArt::from_rgb(rgb.into_raw(), width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Create a minimal valid 2×2 PNG in memory.
    fn tiny_png() -> Vec<u8> {
        use image::RgbImage;

        let mut img = RgbImage::new(2, 2);
        img.put_pixel(0, 0, image::Rgb([255, 0, 0]));
        img.put_pixel(1, 0, image::Rgb([0, 255, 0]));
        img.put_pixel(0, 1, image::Rgb([0, 0, 255]));
        img.put_pixel(1, 1, image::Rgb([255, 255, 255]));

        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        buf.into_inner()
    }

    /// Create a minimal 100×100 JPEG in memory.
    fn small_jpeg() -> Vec<u8> {
        use image::RgbImage;

        let img = RgbImage::from_fn(100, 100, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8])
        });

        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Jpeg).unwrap();
        buf.into_inner()
    }

    #[test]
    fn decode_png_produces_correct_dimensions() {
        let png = tiny_png();
        let art = decode_and_resize(&png).unwrap();
        assert_eq!(art.width, TARGET_SIZE);
        assert_eq!(art.height, TARGET_SIZE);
    }

    #[test]
    fn decode_jpeg_produces_correct_dimensions() {
        let jpeg = small_jpeg();
        let art = decode_and_resize(&jpeg).unwrap();
        assert_eq!(art.width, TARGET_SIZE);
        assert_eq!(art.height, TARGET_SIZE);
    }

    #[test]
    fn decoded_pixels_are_nonzero() {
        let jpeg = small_jpeg();
        let art = decode_and_resize(&jpeg).unwrap();
        // At least some pixels should be non-black
        let has_nonzero = art
            .pixels
            .chunks(3)
            .any(|px| px[0] > 0 || px[1] > 0 || px[2] > 0);
        assert!(has_nonzero, "decoded image should have non-zero pixels");
    }

    #[test]
    fn decode_invalid_bytes_returns_error() {
        let result = decode_and_resize(b"not an image");
        assert!(result.is_err());
    }

    #[test]
    fn pick_image_url_empty_returns_none() {
        assert!(pick_image_url(&[]).is_none());
    }

    #[test]
    fn pick_image_url_single_returns_it() {
        let urls = vec!["https://example.com/art.jpg".to_string()];
        assert_eq!(pick_image_url(&urls), Some("https://example.com/art.jpg"));
    }

    #[test]
    fn pick_image_url_two_picks_smaller() {
        let urls = vec![
            "https://example.com/640.jpg".to_string(),
            "https://example.com/300.jpg".to_string(),
        ];
        assert_eq!(pick_image_url(&urls), Some("https://example.com/300.jpg"));
    }

    #[test]
    fn pick_image_url_three_picks_300px() {
        let urls = vec![
            "https://example.com/640.jpg".to_string(),
            "https://example.com/300.jpg".to_string(),
            "https://example.com/64.jpg".to_string(),
        ];
        // Picks index 1 (300px) — good source for 128×128 decode
        assert_eq!(pick_image_url(&urls), Some("https://example.com/300.jpg"));
    }

    #[test]
    fn resize_to_target_dimensions() {
        // 300×300 source → 64×64
        use image::RgbImage;

        let img = RgbImage::from_fn(300, 300, |_, _| image::Rgb([128, 64, 32]));
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        let bytes = buf.into_inner();

        let art = decode_and_resize(&bytes).unwrap();
        assert_eq!(art.width, TARGET_SIZE);
        assert_eq!(art.height, TARGET_SIZE);
        assert_eq!(art.pixels.len(), (TARGET_SIZE * TARGET_SIZE * 3) as usize);
    }
}
