use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;

use sp_core::PlayState;
use sp_core::PlaybackProvider;
use sp_core::PlaybackStatus;
use sp_core::RepeatMode;
use sp_core::ShuffleState;
use sp_core::Volume;
use sp_protocol::Event;
use tokio::sync::Notify;
use tokio::sync::RwLock;
use tokio::sync::broadcast;

/// Grace period during which reconcile trusts the cached status over
/// a potentially-stale Spotify API response.
const STATUS_GRACE: Duration = Duration::from_secs(3);

/// Server-side playback clock — the timing authority.
///
/// Maintains the last-known [`PlayState`] together with a monotonic
/// timestamp recording when `progress` was accurate.  The
/// [`current_state`](Self::current_state) method computes live
/// progress on the fly — no periodic mutation required.
///
/// After status-changing commands (play / pause / `play_track`),
/// a short grace period protects the cached status from stale
/// Spotify API responses (the API often lags 1–2 s behind the
/// actual player state).
///
/// In the Sonos analogy: this is the **group coordinator**.  It
/// holds the authoritative view of playback and broadcasts state
/// to follower clients (the TUI).
#[derive(Clone)]
pub(crate) struct PlaybackClock {
    inner: Arc<RwLock<Inner>>,
    reconcile_nudge: Arc<Notify>,
}

struct Inner {
    state: Option<PlayState>,

    /// Monotonic instant when `state.progress` was last accurate.
    /// Together with the current status this lets us compute live
    /// progress: `stored_progress + elapsed` when playing.
    progress_base: Option<Instant>,

    /// After a play/pause command, preserve the cached status for
    /// [`STATUS_GRACE`] to shield against stale API polls.
    status_override: Option<(PlaybackStatus, Instant)>,
}

impl PlaybackClock {
    pub(crate) fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(Inner {
                state: None,
                progress_base: None,
                status_override: None,
            })),
            reconcile_nudge: Arc::new(Notify::new()),
        }
    }

    /// Return the current state with live-computed progress.
    ///
    /// If playing, the stored progress is advanced by the wall-clock
    /// time elapsed since `progress_base`.
    pub(crate) async fn current_state(&self) -> Option<PlayState> {
        let guard = self.inner.read().await;
        let mut state = guard.state.clone()?;
        if state.status.is_playing()
            && let Some(base) = guard.progress_base
        {
            state.progress += base.elapsed();
        }
        Some(state)
    }

    /// Return the cached state (computing live progress), or fetch
    /// from the provider if the clock is empty.
    pub(crate) async fn get_or_fetch<P>(&self, provider: &P) -> Result<PlayState, P::Error>
    where
        P: PlaybackProvider,
    {
        if let Some(state) = self.current_state().await {
            return Ok(state);
        }
        // Clock empty — fetch from provider and store.
        let state = provider.state().await?;
        let mut guard = self.inner.write().await;
        guard.state = Some(state.clone());
        guard.progress_base = Some(Instant::now());
        Ok(state)
    }

    /// Sync the clock from a freshly-polled provider state.
    ///
    /// If a status-changing command was issued recently (within
    /// [`STATUS_GRACE`]), the cached status and progress are
    /// preserved so a stale API response cannot overwrite the
    /// known-correct optimistic value.
    ///
    /// Returns the state as stored — suitable for broadcasting.
    pub(crate) async fn apply_poll(&self, mut polled: PlayState) -> PlayState {
        let mut guard = self.inner.write().await;

        if let Some((status, set_at)) = guard.status_override {
            if set_at.elapsed() < STATUS_GRACE {
                match (status.is_playing(), polled.status.is_playing()) {
                    // Override says Playing, API says Paused (stale).
                    // Adjust progress forward from the paused position.
                    (true, false) => {
                        polled.progress += set_at.elapsed();
                    }
                    // Override says Paused, API says Playing (stale).
                    // Use the cached progress (frozen at pause time).
                    (false, true) => {
                        if let Some(ref cached) = guard.state {
                            polled.progress = cached.progress;
                        }
                    }
                    // Statuses agree — no adjustment needed.
                    _ => {}
                }
                polled.status = status;
            } else {
                guard.status_override = None;
            }
        }

        guard.state = Some(polled.clone());
        guard.progress_base = Some(Instant::now());
        polled
    }

    /// Signal the reconcile task to do an early poll.
    ///
    /// Used after commands whose result the TUI cannot predict
    /// locally (next, previous, `play_track`, transfer).
    pub(crate) fn nudge_reconcile(&self) {
        self.reconcile_nudge.notify_one();
    }

    // Optimistic update helpers.
    //
    // Each method mutates the stored state and, where applicable,
    // sets a status override.  Progress is "flattened" (elapsed
    // time folded into the stored value) before any status
    // transition, so the stored progress is always an accurate
    // snapshot.

    pub(crate) async fn apply_play(&self) {
        let mut guard = self.inner.write().await;
        if let Some(ref mut state) = guard.state {
            state.status = PlaybackStatus::Playing;
            guard.progress_base = Some(Instant::now());
        }
        guard.status_override = Some((PlaybackStatus::Playing, Instant::now()));
    }

    pub(crate) async fn apply_pause(&self) {
        let mut guard = self.inner.write().await;
        // Read progress_base before mutably borrowing state.
        let elapsed = guard.progress_base.map(|b| b.elapsed());
        if let Some(ref mut state) = guard.state {
            // Flatten: fold elapsed time into stored progress before
            // switching to Paused, so the frozen value is accurate.
            if state.status.is_playing()
                && let Some(dt) = elapsed
            {
                state.progress += dt;
            }
            state.status = PlaybackStatus::Paused;
        }
        guard.progress_base = Some(Instant::now());
        guard.status_override = Some((PlaybackStatus::Paused, Instant::now()));
    }

    pub(crate) async fn apply_play_pause(&self) {
        let mut guard = self.inner.write().await;
        let elapsed = guard.progress_base.map(|b| b.elapsed());
        if let Some(ref mut state) = guard.state {
            // Flatten progress if currently playing (about to pause).
            if state.status.is_playing()
                && let Some(dt) = elapsed
            {
                state.progress += dt;
            }
            let new_status = match state.status {
                PlaybackStatus::Playing => PlaybackStatus::Paused,
                PlaybackStatus::Paused => PlaybackStatus::Playing,
            };
            state.status = new_status;
            guard.progress_base = Some(Instant::now());
            guard.status_override = Some((new_status, Instant::now()));
        }
    }

    pub(crate) async fn apply_seek(&self, position: Duration) {
        let mut guard = self.inner.write().await;
        if let Some(ref mut state) = guard.state {
            state.progress = position;
            guard.progress_base = Some(Instant::now());
        }
    }

    pub(crate) async fn apply_volume(&self, volume: Volume) {
        let mut guard = self.inner.write().await;
        if let Some(ref mut state) = guard.state {
            state.volume = volume;
        }
    }

    pub(crate) async fn apply_shuffle(&self, shuffle: ShuffleState) {
        let mut guard = self.inner.write().await;
        if let Some(ref mut state) = guard.state {
            state.shuffle = shuffle;
        }
    }

    pub(crate) async fn apply_repeat(&self, mode: RepeatMode) {
        let mut guard = self.inner.write().await;
        if let Some(ref mut state) = guard.state {
            state.repeat = mode;
        }
    }

    pub(crate) async fn apply_play_track(&self) {
        let mut guard = self.inner.write().await;
        if let Some(ref mut state) = guard.state {
            state.status = PlaybackStatus::Playing;
            state.progress = Duration::ZERO;
            guard.progress_base = Some(Instant::now());
        }
        guard.status_override = Some((PlaybackStatus::Playing, Instant::now()));
    }
}

/// Periodically poll the provider and broadcast authoritative state.
///
/// This is the background source of [`Event::StateChanged`] broadcasts.
/// It corrects any drift between optimistic clock updates and the real
/// provider state (track advancement, external client changes, etc.).
///
/// The task also wakes early when the handler calls
/// [`PlaybackClock::nudge_reconcile`] after commands whose outcome the
/// TUI cannot predict locally (next, previous, `play_track`, transfer).
/// A brief delay lets Spotify's API reflect the change before we poll.
pub(crate) async fn reconcile<P>(
    clock: PlaybackClock,
    provider: Arc<P>,
    event_tx: broadcast::Sender<Event>,
    interval: Duration,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) where
    P: PlaybackProvider + 'static,
{
    let mut ticker = tokio::time::interval(interval);
    // The first tick fires immediately — skip it so we don't
    // double-fetch right after the initial GetState.
    ticker.tick().await;

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                poll_and_broadcast(&clock, &*provider, &event_tx).await;
            }
            () = clock.reconcile_nudge.notified() => {
                // Brief delay so Spotify's API can reflect the change.
                tokio::time::sleep(Duration::from_millis(500)).await;
                poll_and_broadcast(&clock, &*provider, &event_tx).await;
            }
            _ = shutdown_rx.changed() => break,
        }
    }
}

async fn poll_and_broadcast<P>(
    clock: &PlaybackClock,
    provider: &P,
    event_tx: &broadcast::Sender<Event>,
) where
    P: PlaybackProvider,
{
    match provider.state().await {
        Ok(polled) => {
            // apply_poll() applies status override if within grace period,
            // returning the state as it should be broadcast.
            let state = clock.apply_poll(polled).await;
            let _ = event_tx.send(Event::StateChanged(Box::new(state)));
        }
        Err(e) => {
            tracing::debug!("reconcile poll failed: {e}");
        }
    }
}
