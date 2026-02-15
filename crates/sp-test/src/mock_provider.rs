use std::sync::Mutex;
use std::time::Duration;

use sp_core::DeviceId;
use sp_core::DeviceInfo;
use sp_core::MusicProvider;
use sp_core::PlayState;
use sp_core::PlaybackProvider;
use sp_core::PlaybackStatus;
use sp_core::RepeatMode;
use sp_core::SearchResults;
use sp_core::ShuffleState;
use sp_core::Track;
use sp_core::TrackId;
use sp_core::Volume;

/// Error type for [`MockProvider`].
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct MockError(String);

/// A test double for `PlaybackProvider + MusicProvider`.
///
/// All state is stored in `Mutex` fields for interior mutability.
/// Use [`set_fail`](Self::set_fail) to make the next provider call
/// return an error.
pub struct MockProvider {
    pub state: Mutex<PlayState>,
    pub devices: Mutex<Vec<DeviceInfo>>,
    pub tracks: Mutex<Vec<Track>>,
    fail_next: Mutex<Option<String>>,
}

impl MockProvider {
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Mutex::new(PlayState {
                track: None,
                status: PlaybackStatus::Paused,
                progress: Duration::ZERO,
                shuffle: ShuffleState::Off,
                repeat: RepeatMode::Off,
                volume: Volume::new(50),
            }),
            devices: Mutex::new(vec![]),
            tracks: Mutex::new(vec![]),
            fail_next: Mutex::new(None),
        }
    }

    /// Make the next provider method call return an error with this message.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    pub fn set_fail(&self, msg: &str) {
        *self.fail_next.lock().unwrap() = Some(msg.to_string());
    }

    fn check_fail(&self) -> Result<(), MockError> {
        if let Some(msg) = self.fail_next.lock().unwrap().take() {
            Err(MockError(msg))
        } else {
            Ok(())
        }
    }
}

impl Default for MockProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl PlaybackProvider for MockProvider {
    type Error = MockError;

    async fn play(&self) -> Result<(), Self::Error> {
        self.check_fail()?;
        self.state.lock().unwrap().status = PlaybackStatus::Playing;
        Ok(())
    }

    async fn pause(&self) -> Result<(), Self::Error> {
        self.check_fail()?;
        self.state.lock().unwrap().status = PlaybackStatus::Paused;
        Ok(())
    }

    async fn next(&self) -> Result<(), Self::Error> {
        self.check_fail()?;
        Ok(())
    }

    async fn previous(&self) -> Result<(), Self::Error> {
        self.check_fail()?;
        Ok(())
    }

    async fn seek(&self, position: Duration) -> Result<(), Self::Error> {
        self.check_fail()?;
        self.state.lock().unwrap().progress = position;
        Ok(())
    }

    async fn set_volume(&self, volume: Volume) -> Result<(), Self::Error> {
        self.check_fail()?;
        self.state.lock().unwrap().volume = volume;
        Ok(())
    }

    async fn set_shuffle(&self, shuffle: ShuffleState) -> Result<(), Self::Error> {
        self.check_fail()?;
        self.state.lock().unwrap().shuffle = shuffle;
        Ok(())
    }

    async fn set_repeat(&self, mode: RepeatMode) -> Result<(), Self::Error> {
        self.check_fail()?;
        self.state.lock().unwrap().repeat = mode;
        Ok(())
    }

    async fn state(&self) -> Result<PlayState, Self::Error> {
        self.check_fail()?;
        Ok(self.state.lock().unwrap().clone())
    }

    async fn devices(&self) -> Result<Vec<DeviceInfo>, Self::Error> {
        self.check_fail()?;
        Ok(self.devices.lock().unwrap().clone())
    }

    async fn transfer(&self, _device_id: &DeviceId) -> Result<(), Self::Error> {
        self.check_fail()?;
        Ok(())
    }

    async fn play_track(&self, _track_id: &TrackId) -> Result<(), Self::Error> {
        self.check_fail()?;
        self.state.lock().unwrap().status = PlaybackStatus::Playing;
        Ok(())
    }
}

impl MusicProvider for MockProvider {
    type Error = MockError;

    async fn search(&self, _query: &str) -> Result<SearchResults, Self::Error> {
        self.check_fail()?;
        Ok(SearchResults {
            tracks: self.tracks.lock().unwrap().clone(),
            albums: vec![],
            artists: vec![],
            playlists: vec![],
        })
    }

    async fn queue(&self) -> Result<Vec<Track>, Self::Error> {
        self.check_fail()?;
        Ok(self.tracks.lock().unwrap().clone())
    }
}
