//! End-to-end roundtrip tests: domain types → protocol messages → wire format → parse.

use std::time::Duration;

use sp_core::ActiveState;
use sp_core::Album;
use sp_core::AlbumId;
use sp_core::Artist;
use sp_core::ArtistId;
use sp_core::DeviceId;
use sp_core::DeviceInfo;
use sp_core::DeviceType;
use sp_core::PlayState;
use sp_core::PlaybackStatus;
use sp_core::Playlist;
use sp_core::PlaylistId;
use sp_core::RepeatMode;
use sp_core::SearchResults;
use sp_core::ShuffleState;
use sp_core::Track;
use sp_core::TrackId;
use sp_core::Volume;
use sp_protocol::Event;
use sp_protocol::Message;
use sp_protocol::Request;
use sp_protocol::Response;

fn sample_track() -> Track {
    Track {
        id: TrackId::new("track-42".to_string()),
        name: "Bohemian Rhapsody".to_string(),
        artists: vec![Artist {
            id: ArtistId::new("artist-1".to_string()),
            name: "Queen".to_string(),
        }],
        album: Album {
            id: AlbumId::new("album-1".to_string()),
            name: "A Night at the Opera".to_string(),
            artists: vec![Artist {
                id: ArtistId::new("artist-1".to_string()),
                name: "Queen".to_string(),
            }],
            images: vec!["https://i.scdn.co/image/cover.jpg".to_string()],
        },
        duration: Duration::from_secs(355),
    }
}

fn sample_play_state() -> PlayState {
    PlayState {
        track: Some(sample_track()),
        status: PlaybackStatus::Playing,
        progress: Duration::from_secs(120),
        shuffle: ShuffleState::Off,
        repeat: RepeatMode::Track,
        volume: Volume::new(80),
    }
}

#[test]
fn play_state_through_event_message_roundtrip() {
    let state = sample_play_state();
    let event = Event::StateChanged(Box::new(state));
    let msg = Message::Event {
        event: event.clone(),
    };

    let line = msg.to_line().unwrap();
    let parsed = Message::from_line(&line).unwrap();

    assert_eq!(parsed, msg);

    // Verify we can extract the PlayState back out
    if let Message::Event {
        event: Event::StateChanged(parsed_state),
    } = parsed
    {
        assert_eq!(
            parsed_state.track.as_ref().unwrap().name,
            "Bohemian Rhapsody"
        );
        assert!(parsed_state.status.is_playing());
        assert_eq!(parsed_state.volume, Volume::new(80));
        assert_eq!(parsed_state.repeat, RepeatMode::Track);
    } else {
        panic!("expected Event::StateChanged");
    }
}

#[test]
fn request_response_correlation() {
    let req = Message::Request {
        id: 7,
        request: Request::GetState,
    };
    let resp = Message::Response {
        id: 7,
        response: Response::State(sample_play_state()),
    };

    // Both roundtrip independently
    let req_line = req.to_line().unwrap();
    let resp_line = resp.to_line().unwrap();

    let parsed_req = Message::from_line(&req_line).unwrap();
    let parsed_resp = Message::from_line(&resp_line).unwrap();

    // IDs match for correlation
    if let (Message::Request { id: req_id, .. }, Message::Response { id: resp_id, .. }) =
        (&parsed_req, &parsed_resp)
    {
        assert_eq!(req_id, resp_id);
    } else {
        panic!("expected Request and Response");
    }
}

#[test]
fn search_flow_roundtrip() {
    let req = Message::Request {
        id: 10,
        request: Request::Search {
            query: "bohemian rhapsody".to_string(),
        },
    };
    let results = SearchResults {
        tracks: vec![sample_track()],
        albums: vec![Album {
            id: AlbumId::new("album-2".to_string()),
            name: "A Night at the Opera".to_string(),
            artists: vec![Artist {
                id: ArtistId::new("artist-1".to_string()),
                name: "Queen".to_string(),
            }],
            images: vec![],
        }],
        artists: vec![Artist {
            id: ArtistId::new("artist-1".to_string()),
            name: "Queen".to_string(),
        }],
        playlists: vec![Playlist {
            id: PlaylistId::new("pl-1".to_string()),
            name: "Classic Rock".to_string(),
            owner: "spotify".to_string(),
            tracks: vec![],
        }],
    };
    let resp = Message::Response {
        id: 10,
        response: Response::SearchResults(results),
    };

    let req_parsed = Message::from_line(&req.to_line().unwrap()).unwrap();
    let resp_parsed = Message::from_line(&resp.to_line().unwrap()).unwrap();

    assert_eq!(req, req_parsed);
    assert_eq!(resp, resp_parsed);
}

#[test]
fn devices_response_roundtrip() {
    let devices = vec![
        DeviceInfo {
            id: DeviceId::new("d1".to_string()),
            name: "Desktop".to_string(),
            device_type: DeviceType::Computer,
            active: ActiveState::Active,
        },
        DeviceInfo {
            id: DeviceId::new("d2".to_string()),
            name: "Phone".to_string(),
            device_type: DeviceType::Smartphone,
            active: ActiveState::Inactive,
        },
    ];
    let msg = Message::Response {
        id: 3,
        response: Response::Devices(devices),
    };

    let line = msg.to_line().unwrap();
    let parsed = Message::from_line(&line).unwrap();
    assert_eq!(msg, parsed);
}

#[test]
fn play_state_no_track_through_event() {
    let state = PlayState {
        track: None,
        status: PlaybackStatus::Paused,
        progress: Duration::ZERO,
        shuffle: ShuffleState::Off,
        repeat: RepeatMode::Off,
        volume: Volume::new(0),
    };
    let msg = Message::Event {
        event: Event::StateChanged(Box::new(state)),
    };

    let line = msg.to_line().unwrap();
    let parsed = Message::from_line(&line).unwrap();
    assert_eq!(msg, parsed);
}
