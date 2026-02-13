use std::time::Duration;

use serde::Deserialize;
use serde::Serialize;
use sp_core::RepeatMode;

/// Client-to-daemon commands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params")]
pub enum Request {
    Ping,
    Play,
    Pause,
    PlayPause,
    Next,
    Previous,
    Seek { position: Duration },
    SetVolume { volume: u8 },
    SetShuffle { shuffle: bool },
    SetRepeat { mode: RepeatMode },
    GetState,
    GetDevices,
    Transfer { device_id: String },
    Search { query: String },
    GetQueue,
}
