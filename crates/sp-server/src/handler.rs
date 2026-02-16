use sp_core::LibraryProvider;
use sp_core::MusicProvider;
use sp_core::PlaybackProvider;
use sp_protocol::Event;
use sp_protocol::Request;
use sp_protocol::Response;
use sp_protocol::ResponseError;
use tokio::sync::broadcast;

use crate::clock::PlaybackClock;

/// Dispatch a [`Request`] to the appropriate provider method and return
/// the corresponding [`Response`].
///
/// After state-mutating commands whose outcome is predictable (play,
/// pause, seek, volume, shuffle, repeat) the handler applies an
/// optimistic update to the [`PlaybackClock`] and immediately broadcasts
/// the updated state to all TUI clients.
///
/// For unpredictable commands (next, previous, transfer) the handler
/// nudges the reconcile task for an early poll instead — the TUI will
/// update once the real provider state is known (~500 ms).
#[allow(clippy::too_many_lines)]
pub(crate) async fn handle_request<P>(
    request: &Request,
    provider: &P,
    clock: &PlaybackClock,
    event_tx: &broadcast::Sender<Event>,
) -> Response
where
    P: PlaybackProvider + MusicProvider + LibraryProvider,
{
    match request {
        Request::Ping => Response::Pong,

        Request::Play => match provider.play().await {
            Ok(()) => {
                clock.apply_play().await;
                broadcast_state(clock, event_tx).await;
                Response::Ok
            }
            Err(e) => playback_failed(e),
        },

        Request::Pause => match provider.pause().await {
            Ok(()) => {
                clock.apply_pause().await;
                broadcast_state(clock, event_tx).await;
                Response::Ok
            }
            Err(e) => playback_failed(e),
        },

        Request::PlayPause => {
            let state = match clock.get_or_fetch(provider).await {
                Ok(s) => s,
                Err(e) => return playback_failed(e),
            };
            let result = if state.status.is_playing() {
                provider.pause().await
            } else {
                provider.play().await
            };
            match result {
                Ok(()) => {
                    clock.apply_play_pause().await;
                    broadcast_state(clock, event_tx).await;
                    Response::Ok
                }
                Err(e) => playback_failed(e),
            }
        }

        Request::Next => match provider.next().await {
            Ok(()) => {
                clock.nudge_reconcile();
                Response::Ok
            }
            Err(e) => playback_failed(e),
        },

        Request::Previous => match provider.previous().await {
            Ok(()) => {
                clock.nudge_reconcile();
                Response::Ok
            }
            Err(e) => playback_failed(e),
        },

        Request::Seek { position } => match provider.seek(*position).await {
            Ok(()) => {
                clock.apply_seek(*position).await;
                broadcast_state(clock, event_tx).await;
                Response::Ok
            }
            Err(e) => playback_failed(e),
        },

        Request::SetVolume { volume } => match provider.set_volume(*volume).await {
            Ok(()) => {
                clock.apply_volume(*volume).await;
                broadcast_state(clock, event_tx).await;
                Response::Ok
            }
            Err(e) => playback_failed(e),
        },

        Request::SetShuffle { shuffle } => match provider.set_shuffle(*shuffle).await {
            Ok(()) => {
                clock.apply_shuffle(*shuffle).await;
                broadcast_state(clock, event_tx).await;
                Response::Ok
            }
            Err(e) => playback_failed(e),
        },

        Request::SetRepeat { mode } => match provider.set_repeat(*mode).await {
            Ok(()) => {
                clock.apply_repeat(*mode).await;
                broadcast_state(clock, event_tx).await;
                Response::Ok
            }
            Err(e) => playback_failed(e),
        },

        Request::GetState => match clock.get_or_fetch(provider).await {
            Ok(state) => Response::State(state),
            Err(e) => playback_failed(e),
        },

        Request::GetDevices => match provider.devices().await {
            Ok(devices) => Response::Devices(devices),
            Err(e) => playback_failed(e),
        },

        Request::Transfer { device_id } => match provider.transfer(device_id).await {
            Ok(()) => {
                clock.nudge_reconcile();
                Response::Ok
            }
            Err(e) => playback_failed(e),
        },

        Request::Search { query } => match provider.search(query).await {
            Ok(results) => Response::SearchResults(results),
            Err(e) => internal_error(e),
        },

        Request::GetQueue => match provider.queue().await {
            Ok(tracks) => Response::Queue(tracks),
            Err(e) => internal_error(e),
        },

        Request::PlayTrack { track_id } => match provider.play_track(track_id).await {
            Ok(()) => {
                clock.apply_play_track().await;
                clock.nudge_reconcile();
                Response::Ok
            }
            Err(e) => playback_failed(e),
        },

        Request::GetSavedTracks { offset, limit } => {
            match provider.saved_tracks(*offset, *limit).await {
                Ok((tracks, total)) => Response::SavedTracks { tracks, total },
                Err(e) => internal_error(e),
            }
        }

        Request::GetSavedAlbums { offset, limit } => {
            match provider.saved_albums(*offset, *limit).await {
                Ok((albums, total)) => Response::SavedAlbums { albums, total },
                Err(e) => internal_error(e),
            }
        }

        Request::GetAlbumTracks { album_id } => match provider.album_tracks(album_id).await {
            Ok(tracks) => Response::AlbumTracks(tracks),
            Err(e) => internal_error(e),
        },

        Request::GetArtistAlbums { artist_id } => match provider.artist_albums(artist_id).await {
            Ok(albums) => Response::ArtistAlbums(albums),
            Err(e) => internal_error(e),
        },

        Request::GetSavedPlaylists { offset, limit } => {
            match provider.saved_playlists(*offset, *limit).await {
                Ok((playlists, total)) => Response::SavedPlaylists { playlists, total },
                Err(e) => internal_error(e),
            }
        }

        Request::GetPlaylistTracks { playlist_id } => {
            match provider.playlist_tracks(playlist_id).await {
                Ok(tracks) => Response::PlaylistTracks(tracks),
                Err(e) => internal_error(e),
            }
        }
    }
}

/// Read the current state from the clock (with live progress) and
/// broadcast it to all connected clients.
async fn broadcast_state(clock: &PlaybackClock, event_tx: &broadcast::Sender<Event>) {
    if let Some(state) = clock.current_state().await {
        let _ = event_tx.send(Event::StateChanged(Box::new(state)));
    }
}

fn playback_failed(e: impl std::fmt::Display) -> Response {
    Response::Error(ResponseError::PlaybackFailed {
        reason: e.to_string(),
    })
}

fn internal_error(e: impl std::fmt::Display) -> Response {
    Response::Error(ResponseError::Internal {
        reason: e.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sp_core::DeviceId;
    use sp_core::PlaybackStatus;
    use sp_core::RepeatMode;
    use sp_core::ShuffleState;
    use sp_core::Volume;
    use sp_protocol::ResponseError;
    use sp_test::MockProvider;

    use super::*;

    fn setup() -> (
        MockProvider,
        PlaybackClock,
        broadcast::Sender<Event>,
        broadcast::Receiver<Event>,
    ) {
        let provider = MockProvider::new();
        let clock = PlaybackClock::new();
        let (tx, rx) = broadcast::channel(16);
        (provider, clock, tx, rx)
    }

    /// Seed the clock so optimistic updates have something to patch.
    async fn seed(clock: &PlaybackClock, provider: &MockProvider) {
        let state = provider.state.lock().unwrap().clone();
        clock.apply_poll(state).await;
    }

    #[tokio::test]
    async fn ping_returns_pong() {
        let (provider, clock, tx, _rx) = setup();
        let resp = handle_request(&Request::Ping, &provider, &clock, &tx).await;
        assert_eq!(resp, Response::Pong);
    }

    #[tokio::test]
    async fn play_sets_playing_and_broadcasts() {
        let (provider, clock, tx, mut rx) = setup();
        seed(&clock, &provider).await;

        let resp = handle_request(&Request::Play, &provider, &clock, &tx).await;
        assert_eq!(resp, Response::Ok);
        assert_eq!(
            provider.state.lock().unwrap().status,
            PlaybackStatus::Playing
        );

        let event = rx.try_recv().unwrap();
        match event {
            Event::StateChanged(s) => assert_eq!(s.status, PlaybackStatus::Playing),
            _ => panic!("expected StateChanged"),
        }
    }

    #[tokio::test]
    async fn pause_clears_playing_and_broadcasts() {
        let (provider, clock, tx, mut rx) = setup();
        provider.state.lock().unwrap().status = PlaybackStatus::Playing;
        seed(&clock, &provider).await;

        let resp = handle_request(&Request::Pause, &provider, &clock, &tx).await;
        assert_eq!(resp, Response::Ok);
        assert_eq!(
            provider.state.lock().unwrap().status,
            PlaybackStatus::Paused
        );

        let event = rx.try_recv().unwrap();
        match event {
            Event::StateChanged(s) => assert_eq!(s.status, PlaybackStatus::Paused),
            _ => panic!("expected StateChanged"),
        }
    }

    #[tokio::test]
    async fn play_pause_toggles_on() {
        let (provider, clock, tx, _rx) = setup();
        assert_eq!(
            provider.state.lock().unwrap().status,
            PlaybackStatus::Paused
        );
        seed(&clock, &provider).await;

        let resp = handle_request(&Request::PlayPause, &provider, &clock, &tx).await;
        assert_eq!(resp, Response::Ok);
        assert_eq!(
            provider.state.lock().unwrap().status,
            PlaybackStatus::Playing
        );
    }

    #[tokio::test]
    async fn play_pause_toggles_off() {
        let (provider, clock, tx, _rx) = setup();
        provider.state.lock().unwrap().status = PlaybackStatus::Playing;
        seed(&clock, &provider).await;

        let resp = handle_request(&Request::PlayPause, &provider, &clock, &tx).await;
        assert_eq!(resp, Response::Ok);
        assert_eq!(
            provider.state.lock().unwrap().status,
            PlaybackStatus::Paused
        );
    }

    #[tokio::test]
    async fn play_pause_broadcasts_correct_status() {
        let (provider, clock, tx, mut rx) = setup();
        seed(&clock, &provider).await;

        // Starts paused → should broadcast Playing
        handle_request(&Request::PlayPause, &provider, &clock, &tx).await;
        let event = rx.try_recv().unwrap();
        match event {
            Event::StateChanged(s) => assert_eq!(s.status, PlaybackStatus::Playing),
            _ => panic!("expected StateChanged"),
        }
    }

    #[tokio::test]
    async fn next_returns_ok() {
        let (provider, clock, tx, _rx) = setup();
        seed(&clock, &provider).await;
        let resp = handle_request(&Request::Next, &provider, &clock, &tx).await;
        assert_eq!(resp, Response::Ok);
    }

    #[tokio::test]
    async fn previous_returns_ok() {
        let (provider, clock, tx, _rx) = setup();
        seed(&clock, &provider).await;
        let resp = handle_request(&Request::Previous, &provider, &clock, &tx).await;
        assert_eq!(resp, Response::Ok);
    }

    #[tokio::test]
    async fn seek_updates_progress() {
        let (provider, clock, tx, _rx) = setup();
        seed(&clock, &provider).await;
        let pos = Duration::from_secs(42);

        let resp = handle_request(&Request::Seek { position: pos }, &provider, &clock, &tx).await;
        assert_eq!(resp, Response::Ok);
        assert_eq!(provider.state.lock().unwrap().progress, pos);
    }

    #[tokio::test]
    async fn set_volume_updates_volume() {
        let (provider, clock, tx, _rx) = setup();
        seed(&clock, &provider).await;
        let resp = handle_request(
            &Request::SetVolume {
                volume: Volume::new(75),
            },
            &provider,
            &clock,
            &tx,
        )
        .await;
        assert_eq!(resp, Response::Ok);
        assert_eq!(provider.state.lock().unwrap().volume, Volume::new(75));
    }

    #[tokio::test]
    async fn set_shuffle_updates_shuffle() {
        let (provider, clock, tx, _rx) = setup();
        seed(&clock, &provider).await;
        let resp = handle_request(
            &Request::SetShuffle {
                shuffle: ShuffleState::On,
            },
            &provider,
            &clock,
            &tx,
        )
        .await;
        assert_eq!(resp, Response::Ok);
        assert_eq!(provider.state.lock().unwrap().shuffle, ShuffleState::On);
    }

    #[tokio::test]
    async fn set_repeat_updates_mode() {
        let (provider, clock, tx, _rx) = setup();
        seed(&clock, &provider).await;
        let resp = handle_request(
            &Request::SetRepeat {
                mode: RepeatMode::Track,
            },
            &provider,
            &clock,
            &tx,
        )
        .await;
        assert_eq!(resp, Response::Ok);
        assert_eq!(provider.state.lock().unwrap().repeat, RepeatMode::Track);
    }

    #[tokio::test]
    async fn get_state_returns_state() {
        let (provider, clock, tx, _rx) = setup();
        provider.state.lock().unwrap().volume = Volume::new(42);

        let resp = handle_request(&Request::GetState, &provider, &clock, &tx).await;
        match resp {
            Response::State(state) => assert_eq!(state.volume, Volume::new(42)),
            other => panic!("expected State, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn get_devices_returns_devices() {
        let (provider, clock, tx, _rx) = setup();
        let resp = handle_request(&Request::GetDevices, &provider, &clock, &tx).await;
        assert_eq!(resp, Response::Devices(vec![]));
    }

    #[tokio::test]
    async fn transfer_returns_ok() {
        let (provider, clock, tx, _rx) = setup();
        seed(&clock, &provider).await;
        let resp = handle_request(
            &Request::Transfer {
                device_id: DeviceId::new("dev1".to_string()),
            },
            &provider,
            &clock,
            &tx,
        )
        .await;
        assert_eq!(resp, Response::Ok);
    }

    #[tokio::test]
    async fn search_returns_results() {
        let (provider, clock, tx, _rx) = setup();
        let resp = handle_request(
            &Request::Search {
                query: "test".to_string(),
            },
            &provider,
            &clock,
            &tx,
        )
        .await;
        assert_eq!(
            resp,
            Response::SearchResults(sp_core::SearchResults {
                tracks: vec![],
                albums: vec![],
                artists: vec![],
                playlists: vec![],
            })
        );
    }

    #[tokio::test]
    async fn get_queue_returns_tracks() {
        let (provider, clock, tx, _rx) = setup();
        let resp = handle_request(&Request::GetQueue, &provider, &clock, &tx).await;
        assert_eq!(resp, Response::Queue(vec![]));
    }

    #[tokio::test]
    async fn play_track_starts_playback() {
        let (provider, clock, tx, _rx) = setup();
        seed(&clock, &provider).await;
        let resp = handle_request(
            &Request::PlayTrack {
                track_id: sp_core::TrackId::new("track123".to_string()),
            },
            &provider,
            &clock,
            &tx,
        )
        .await;
        assert_eq!(resp, Response::Ok);
        assert_eq!(
            provider.state.lock().unwrap().status,
            PlaybackStatus::Playing
        );
    }

    #[tokio::test]
    async fn play_error_returns_playback_failed() {
        let (provider, clock, tx, _rx) = setup();
        provider.set_fail("device offline");

        let resp = handle_request(&Request::Play, &provider, &clock, &tx).await;
        assert_eq!(
            resp,
            Response::Error(ResponseError::PlaybackFailed {
                reason: "device offline".to_string(),
            })
        );
    }

    #[tokio::test]
    async fn get_saved_tracks_returns_tracks() {
        let (provider, clock, tx, _rx) = setup();
        let resp = handle_request(
            &Request::GetSavedTracks {
                offset: 0,
                limit: 50,
            },
            &provider,
            &clock,
            &tx,
        )
        .await;
        assert_eq!(
            resp,
            Response::SavedTracks {
                tracks: vec![],
                total: 0,
            }
        );
    }

    #[tokio::test]
    async fn get_saved_albums_returns_albums() {
        let (provider, clock, tx, _rx) = setup();
        let resp = handle_request(
            &Request::GetSavedAlbums {
                offset: 0,
                limit: 50,
            },
            &provider,
            &clock,
            &tx,
        )
        .await;
        assert_eq!(
            resp,
            Response::SavedAlbums {
                albums: vec![],
                total: 0,
            }
        );
    }

    #[tokio::test]
    async fn get_album_tracks_returns_tracks() {
        let (provider, clock, tx, _rx) = setup();
        let resp = handle_request(
            &Request::GetAlbumTracks {
                album_id: sp_core::AlbumId::new("album1".to_string()),
            },
            &provider,
            &clock,
            &tx,
        )
        .await;
        assert_eq!(resp, Response::AlbumTracks(vec![]));
    }

    #[tokio::test]
    async fn get_artist_albums_returns_albums() {
        let (provider, clock, tx, _rx) = setup();
        let resp = handle_request(
            &Request::GetArtistAlbums {
                artist_id: sp_core::ArtistId::new("artist1".to_string()),
            },
            &provider,
            &clock,
            &tx,
        )
        .await;
        assert_eq!(resp, Response::ArtistAlbums(vec![]));
    }

    #[tokio::test]
    async fn get_saved_tracks_error_returns_internal() {
        let (provider, clock, tx, _rx) = setup();
        provider.set_fail("api timeout");

        let resp = handle_request(
            &Request::GetSavedTracks {
                offset: 0,
                limit: 50,
            },
            &provider,
            &clock,
            &tx,
        )
        .await;
        assert_eq!(
            resp,
            Response::Error(ResponseError::Internal {
                reason: "api timeout".to_string(),
            })
        );
    }

    #[tokio::test]
    async fn get_saved_playlists_returns_playlists() {
        let (provider, clock, tx, _rx) = setup();
        let resp = handle_request(
            &Request::GetSavedPlaylists {
                offset: 0,
                limit: 50,
            },
            &provider,
            &clock,
            &tx,
        )
        .await;
        assert_eq!(
            resp,
            Response::SavedPlaylists {
                playlists: vec![],
                total: 0,
            }
        );
    }

    #[tokio::test]
    async fn get_playlist_tracks_returns_tracks() {
        let (provider, clock, tx, _rx) = setup();
        let resp = handle_request(
            &Request::GetPlaylistTracks {
                playlist_id: sp_core::PlaylistId::new("pl1".to_string()),
            },
            &provider,
            &clock,
            &tx,
        )
        .await;
        assert_eq!(resp, Response::PlaylistTracks(vec![]));
    }

    #[tokio::test]
    async fn search_error_returns_internal() {
        let (provider, clock, tx, _rx) = setup();
        provider.set_fail("api timeout");

        let resp = handle_request(
            &Request::Search {
                query: "test".to_string(),
            },
            &provider,
            &clock,
            &tx,
        )
        .await;
        assert_eq!(
            resp,
            Response::Error(ResponseError::Internal {
                reason: "api timeout".to_string(),
            })
        );
    }
}
