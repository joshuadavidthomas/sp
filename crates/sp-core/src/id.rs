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
