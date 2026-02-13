use std::fmt;

use serde::Deserialize;
use serde::Serialize;

macro_rules! define_id {
    ($name:ident, $doc:expr) => {
        #[doc = $doc]
        #[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub struct $name(String);

        impl $name {
            #[must_use]
            pub fn new(raw: String) -> Self {
                Self(raw)
            }

            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

define_id!(TrackId, "Opaque track identifier.");
define_id!(AlbumId, "Opaque album identifier.");
define_id!(ArtistId, "Opaque artist identifier.");
define_id!(PlaylistId, "Opaque playlist identifier.");
define_id!(DeviceId, "Opaque device identifier.");

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::hash::DefaultHasher;
    use std::hash::Hash;
    use std::hash::Hasher;

    use super::*;

    fn hash_of<T: Hash>(val: &T) -> u64 {
        let mut hasher = DefaultHasher::new();
        val.hash(&mut hasher);
        hasher.finish()
    }

    // TrackId

    #[test]
    fn track_id_new_and_as_str() {
        let id = TrackId::new("spotify:track:abc".to_string());
        assert_eq!(id.as_str(), "spotify:track:abc");
    }

    #[test]
    fn track_id_display() {
        let id = TrackId::new("spotify:track:abc".to_string());
        assert_eq!(id.to_string(), "spotify:track:abc");
    }

    #[test]
    fn track_id_serde_roundtrip() {
        let id = TrackId::new("track-123".to_string());
        let json = serde_json::to_string(&id).unwrap();
        let parsed: TrackId = serde_json::from_str(&json).unwrap();
        assert_eq!(id, parsed);
    }

    #[test]
    fn track_id_equality() {
        let a = TrackId::new("same".to_string());
        let b = TrackId::new("same".to_string());
        assert_eq!(a, b);
    }

    #[test]
    fn track_id_inequality() {
        let a = TrackId::new("one".to_string());
        let b = TrackId::new("two".to_string());
        assert_ne!(a, b);
    }

    #[test]
    fn track_id_hash_consistent() {
        let a = TrackId::new("same".to_string());
        let b = TrackId::new("same".to_string());
        assert_eq!(hash_of(&a), hash_of(&b));
    }

    #[test]
    fn track_id_usable_in_hash_set() {
        let mut set = HashSet::new();
        set.insert(TrackId::new("a".to_string()));
        set.insert(TrackId::new("a".to_string()));
        set.insert(TrackId::new("b".to_string()));
        assert_eq!(set.len(), 2);
    }

    // AlbumId

    #[test]
    fn album_id_new_and_as_str() {
        let id = AlbumId::new("album-xyz".to_string());
        assert_eq!(id.as_str(), "album-xyz");
    }

    #[test]
    fn album_id_serde_roundtrip() {
        let id = AlbumId::new("album-123".to_string());
        let json = serde_json::to_string(&id).unwrap();
        let parsed: AlbumId = serde_json::from_str(&json).unwrap();
        assert_eq!(id, parsed);
    }

    // ArtistId

    #[test]
    fn artist_id_new_and_as_str() {
        let id = ArtistId::new("artist-xyz".to_string());
        assert_eq!(id.as_str(), "artist-xyz");
    }

    #[test]
    fn artist_id_serde_roundtrip() {
        let id = ArtistId::new("artist-123".to_string());
        let json = serde_json::to_string(&id).unwrap();
        let parsed: ArtistId = serde_json::from_str(&json).unwrap();
        assert_eq!(id, parsed);
    }

    // PlaylistId

    #[test]
    fn playlist_id_new_and_as_str() {
        let id = PlaylistId::new("playlist-xyz".to_string());
        assert_eq!(id.as_str(), "playlist-xyz");
    }

    #[test]
    fn playlist_id_serde_roundtrip() {
        let id = PlaylistId::new("playlist-123".to_string());
        let json = serde_json::to_string(&id).unwrap();
        let parsed: PlaylistId = serde_json::from_str(&json).unwrap();
        assert_eq!(id, parsed);
    }

    // DeviceId

    #[test]
    fn device_id_new_and_as_str() {
        let id = DeviceId::new("device-xyz".to_string());
        assert_eq!(id.as_str(), "device-xyz");
    }

    #[test]
    fn device_id_serde_roundtrip() {
        let id = DeviceId::new("device-123".to_string());
        let json = serde_json::to_string(&id).unwrap();
        let parsed: DeviceId = serde_json::from_str(&json).unwrap();
        assert_eq!(id, parsed);
    }
}
