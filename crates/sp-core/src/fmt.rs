//! Display formatting helpers for core domain types.
//!
//! These are used by both the TUI and CLI, so they live here alongside
//! the types they format.

use std::time::Duration;

use crate::Artist;

/// Format a list of artists into a comma-separated display string.
///
/// Returns `"Unknown Artist"` if the list is empty.
#[must_use]
pub fn format_artists(artists: &[Artist]) -> String {
    if artists.is_empty() {
        return "Unknown Artist".to_string();
    }
    artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Format a [`Duration`] as `M:SS` (e.g., `"3:05"`).
#[must_use]
pub fn format_duration(d: Duration) -> String {
    let total_secs = d.as_secs();
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins}:{secs:02}")
}

#[cfg(test)]
mod tests {
    use crate::ArtistId;

    use super::*;

    #[test]
    fn format_duration_zero() {
        assert_eq!(format_duration(Duration::from_secs(0)), "0:00");
    }

    #[test]
    fn format_duration_seconds_only() {
        assert_eq!(format_duration(Duration::from_secs(5)), "0:05");
    }

    #[test]
    fn format_duration_minutes_and_seconds() {
        assert_eq!(format_duration(Duration::from_secs(65)), "1:05");
        assert_eq!(format_duration(Duration::from_secs(154)), "2:34");
        assert_eq!(format_duration(Duration::from_secs(355)), "5:55");
    }

    #[test]
    fn format_duration_over_one_hour() {
        assert_eq!(format_duration(Duration::from_secs(3661)), "61:01");
    }

    #[test]
    fn format_artists_single() {
        let artists = vec![Artist {
            id: ArtistId::new("a1".to_string()),
            name: "Queen".to_string(),
        }];
        assert_eq!(format_artists(&artists), "Queen");
    }

    #[test]
    fn format_artists_multiple() {
        let artists = vec![
            Artist {
                id: ArtistId::new("a1".to_string()),
                name: "Queen".to_string(),
            },
            Artist {
                id: ArtistId::new("a2".to_string()),
                name: "David Bowie".to_string(),
            },
        ];
        assert_eq!(format_artists(&artists), "Queen, David Bowie");
    }

    #[test]
    fn format_artists_empty() {
        assert_eq!(format_artists(&[]), "Unknown Artist");
    }
}
