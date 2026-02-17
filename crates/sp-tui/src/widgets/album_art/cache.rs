//! Disk cache for decoded album art.
//!
//! Caches decoded RGB pixel buffers at `$XDG_CACHE_HOME/sp/art/{hash}.rgb`
//! to avoid re-fetching and re-decoding images across TUI restarts.
//! Each file stores a minimal header (width, height as u32 LE) followed
//! by raw RGB bytes.
//!
//! Cache entries are small (~12KB for 64×64×3 + 8 byte header). No
//! eviction is implemented — 1000 albums ≈ 12MB, well within reason.

use std::fs;
use std::path::Path;
use std::path::PathBuf;

use super::AlbumArt;

/// Size of the cache header: width (4 bytes) + height (4 bytes).
const HEADER_SIZE: usize = 8;

/// Load a cached album art entry for the given URL, if it exists.
///
/// Returns `None` on cache miss or corrupt file (silently re-fetches).
pub fn load(cache_dir: &Path, url: &str) -> Option<AlbumArt> {
    let path = cache_path(cache_dir, url);
    let data = fs::read(&path).ok()?;

    if data.len() < HEADER_SIZE {
        // Corrupt — too small for header
        let _ = fs::remove_file(&path);
        return None;
    }

    let width = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    let height = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
    let expected_pixel_len = (width as usize) * (height as usize) * 3;

    if data.len() != HEADER_SIZE + expected_pixel_len {
        // Corrupt — size mismatch
        let _ = fs::remove_file(&path);
        return None;
    }

    Some(AlbumArt::from_rgb(
        data[HEADER_SIZE..].to_vec(),
        width,
        height,
    ))
}

/// Store decoded album art to disk cache.
///
/// Silently ignores write failures (cache is optional).
pub fn store(cache_dir: &Path, url: &str, art: &AlbumArt) {
    let path = cache_path(cache_dir, url);

    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let mut buf = Vec::with_capacity(HEADER_SIZE + art.pixels.len());
    buf.extend_from_slice(&art.width.to_le_bytes());
    buf.extend_from_slice(&art.height.to_le_bytes());
    buf.extend_from_slice(&art.pixels);

    let _ = fs::write(&path, &buf);
}

/// Compute the cache file path for a URL.
fn cache_path(cache_dir: &Path, url: &str) -> PathBuf {
    let hash = hash_url(url);
    cache_dir.join(format!("{hash}.rgb"))
}

/// Hash a URL to a hex string for use as a cache filename.
///
/// Uses FNV-1a (same family as `hue_from_str`) for fast, well-distributed hashing.
fn hash_url(url: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in url.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Return the cache directory path for album art.
///
/// Resolves to `$XDG_CACHE_HOME/sp/art/` (typically `~/.cache/sp/art/`).
#[must_use]
pub fn cache_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("sp").join("art"))
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    fn test_art() -> AlbumArt {
        let pixels = vec![128u8; 128 * 128 * 3];
        AlbumArt::from_rgb(pixels, 128, 128)
    }

    #[test]
    fn cache_roundtrip() {
        let dir = TempDir::new().unwrap();
        let url = "https://i.scdn.co/image/abc123";
        let art = test_art();

        // Miss before store
        assert!(load(dir.path(), url).is_none());

        // Store then load
        store(dir.path(), url, &art);
        let loaded = load(dir.path(), url).expect("cache hit after store");
        assert_eq!(loaded.width, art.width);
        assert_eq!(loaded.height, art.height);
        assert_eq!(loaded.pixels, art.pixels);
    }

    #[test]
    fn cache_hit_skips_fetch() {
        let dir = TempDir::new().unwrap();
        let url = "https://i.scdn.co/image/xyz789";
        let art = test_art();

        store(dir.path(), url, &art);

        // Should load from cache
        let loaded = load(dir.path(), url);
        assert!(loaded.is_some());
    }

    #[test]
    fn corrupt_cache_file_returns_none() {
        let dir = TempDir::new().unwrap();
        let url = "https://i.scdn.co/image/corrupt";

        // Write garbage to the cache path
        let path = cache_path(dir.path(), url);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"garbage data").unwrap();

        // Should miss (corrupt) and clean up
        assert!(load(dir.path(), url).is_none());
        assert!(!path.exists(), "corrupt file should be removed");
    }

    #[test]
    fn different_urls_get_different_paths() {
        let h1 = hash_url("https://example.com/a.jpg");
        let h2 = hash_url("https://example.com/b.jpg");
        assert_ne!(h1, h2);
    }

    #[test]
    fn store_creates_parent_dirs() {
        let dir = TempDir::new().unwrap();
        let deep_dir = dir.path().join("deep").join("nested");
        let url = "https://example.com/art.jpg";
        let art = test_art();

        store(&deep_dir, url, &art);

        let loaded = load(&deep_dir, url);
        assert!(loaded.is_some());
    }
}
