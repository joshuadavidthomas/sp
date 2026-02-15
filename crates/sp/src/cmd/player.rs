use std::time::Duration;

use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use sp_client::Client;
use sp_client::ClientError;
use sp_core::Artist;
use sp_core::DeviceInfo;
use sp_core::DeviceType;
use sp_core::PlayState;
use sp_core::PlaybackStatus;
use sp_core::RepeatMode;
use sp_core::SearchResults;
use sp_core::ShuffleState;
use sp_core::Track;
use sp_core::Volume;
use sp_protocol::Request;
use sp_protocol::Response;
use sp_protocol::ResponseError;

use crate::cmd::daemon::SpawnOutcome;
use crate::config;
use crate::paths::RuntimePaths;

/// Connect to the daemon, auto-starting it if configured and needed.
///
/// 1. Tries to connect to the existing daemon socket.
/// 2. If that fails and `daemon.auto_start` is `true` (the default),
///    spawns the daemon in the background and retries the connection.
/// 3. If auto-start is disabled, returns an error with a hint.
async fn connect() -> Result<Client> {
    let runtime = RuntimePaths::resolve()?;

    // Fast path: daemon is already running.
    let connect_err = match Client::connect(&runtime.socket).await {
        Ok(client) => return Ok(client),
        Err(e) => e,
    };

    // Daemon not reachable — check whether we should auto-start.
    if !config::load_auto_start() {
        return Err(match connect_err {
            ClientError::Connect { path, source } => anyhow::anyhow!(
                "could not connect to daemon at {}: {source}\n\n\
                 hint: is the daemon running? start it with `sp daemon start`",
                path.display()
            ),
            other => other.into(),
        });
    }

    // Auto-start the daemon in the background.
    eprintln!("starting daemon...");
    let outcome = tokio::task::spawn_blocking(super::daemon::spawn_daemon_background)
        .await
        .context("daemon spawn task panicked")??;

    match outcome {
        SpawnOutcome::Ready { .. } => {}
        SpawnOutcome::TimedOut { pid } => {
            bail!(
                "auto-started daemon (pid {pid}) but it did not become ready in time\n\n\
                 hint: check `sp daemon status` or logs for details"
            );
        }
    }

    // Connect to the newly started daemon.
    Client::connect(&runtime.socket).await.map_err(|e| match e {
        ClientError::Connect { path, source } => anyhow::anyhow!(
            "auto-started daemon but could not connect at {}: {source}",
            path.display()
        ),
        other => other.into(),
    })
}

async fn send(client: &Client, request: Request) -> Result<Response> {
    client.request(request).await.map_err(|e| match e {
        ClientError::Server(ResponseError::NotAuthenticated) => {
            anyhow::anyhow!("not authenticated — run `sp auth login` first")
        }
        ClientError::Server(ResponseError::PlaybackFailed { reason }) => {
            anyhow::anyhow!("{reason}")
        }
        other => other.into(),
    })
}

/// Toggle play/pause.
pub async fn play() -> Result<()> {
    let client = connect().await?;
    send(&client, Request::PlayPause).await?;
    Ok(())
}

/// Skip to the next track.
pub async fn next() -> Result<()> {
    let client = connect().await?;
    send(&client, Request::Next).await?;
    Ok(())
}

/// Go back to the previous track.
pub async fn prev() -> Result<()> {
    let client = connect().await?;
    send(&client, Request::Previous).await?;
    Ok(())
}

/// Print current playback status.
pub async fn status() -> Result<()> {
    let client = connect().await?;
    let response = send(&client, Request::GetState).await?;
    match response {
        Response::State(state) => print_status(&state),
        other => bail!("unexpected response: {other:?}"),
    }
    Ok(())
}

/// Search for tracks, albums, artists, and playlists, then print results.
pub async fn search(query: &str) -> Result<()> {
    let client = connect().await?;
    let response = send(
        &client,
        Request::Search {
            query: query.to_string(),
        },
    )
    .await?;
    match response {
        Response::SearchResults(results) => print_search_results(query, &results),
        other => bail!("unexpected response: {other:?}"),
    }
    Ok(())
}

/// Print the playback queue.
pub async fn queue() -> Result<()> {
    let client = connect().await?;
    let response = send(&client, Request::GetQueue).await?;
    match response {
        Response::Queue(tracks) => print_queue(&tracks),
        other => bail!("unexpected response: {other:?}"),
    }
    Ok(())
}

/// Get or set the volume.
pub async fn volume(level: Option<u8>) -> Result<()> {
    let client = connect().await?;
    if let Some(level) = level {
        send(
            &client,
            Request::SetVolume {
                volume: Volume::new(level),
            },
        )
        .await?;
    } else {
        let response = send(&client, Request::GetState).await?;
        match response {
            Response::State(state) => println!("{}", state.volume),
            other => bail!("unexpected response: {other:?}"),
        }
    }
    Ok(())
}

/// List available playback devices.
pub async fn devices() -> Result<()> {
    let client = connect().await?;
    let response = send(&client, Request::GetDevices).await?;
    match response {
        Response::Devices(devices) => print_devices(&devices),
        other => bail!("unexpected response: {other:?}"),
    }
    Ok(())
}

/// Transfer playback to a device by name or ID.
pub async fn transfer(device: &str) -> Result<()> {
    let client = connect().await?;

    let response = send(&client, Request::GetDevices).await?;
    let devices = match response {
        Response::Devices(devices) => devices,
        other => bail!("unexpected response: {other:?}"),
    };

    // Match by name (case-insensitive) first, then by exact ID.
    let device_info = devices
        .iter()
        .find(|d| d.name.eq_ignore_ascii_case(device))
        .or_else(|| devices.iter().find(|d| d.id.as_str() == device));

    let Some(device_info) = device_info else {
        if devices.is_empty() {
            bail!("no devices available");
        }
        bail!(
            "device not found: {device}\n\navailable devices:\n{}",
            format_device_list(&devices)
        );
    };

    send(
        &client,
        Request::Transfer {
            device_id: device_info.id.clone(),
        },
    )
    .await?;
    println!("transferred playback to {}", device_info.name);
    Ok(())
}

fn print_status(state: &PlayState) {
    match &state.track {
        Some(track) => {
            println!("{} — {}", track.name, format_artists(&track.artists));
            println!("{}", track.album.name);
            println!(
                "{} {} / {} | {} | shuffle {} | repeat {}",
                format_status_icon(state.status),
                format_duration(state.progress),
                format_duration(track.duration),
                state.volume,
                format_shuffle(state.shuffle),
                format_repeat(state.repeat),
            );
        }
        None => {
            println!("Nothing playing");
        }
    }
}

fn print_search_results(query: &str, results: &SearchResults) {
    let total = results.tracks.len()
        + results.albums.len()
        + results.artists.len()
        + results.playlists.len();
    if total == 0 {
        println!("No results for \"{query}\"");
        return;
    }

    let mut printed = false;

    if !results.tracks.is_empty() {
        println!("Tracks:");
        for (i, track) in results.tracks.iter().enumerate() {
            println!(
                "  {}. {} — {} ({})",
                i + 1,
                track.name,
                format_artists(&track.artists),
                format_duration(track.duration),
            );
        }
        printed = true;
    }

    if !results.albums.is_empty() {
        if printed {
            println!();
        }
        println!("Albums:");
        for (i, album) in results.albums.iter().enumerate() {
            if album.artists.is_empty() {
                println!("  {}. {}", i + 1, album.name);
            } else {
                println!(
                    "  {}. {} — {}",
                    i + 1,
                    album.name,
                    format_artists(&album.artists)
                );
            }
        }
        printed = true;
    }

    if !results.artists.is_empty() {
        if printed {
            println!();
        }
        println!("Artists:");
        for (i, artist) in results.artists.iter().enumerate() {
            println!("  {}. {}", i + 1, artist.name);
        }
        printed = true;
    }

    if !results.playlists.is_empty() {
        if printed {
            println!();
        }
        println!("Playlists:");
        for (i, playlist) in results.playlists.iter().enumerate() {
            println!("  {}. {} — {}", i + 1, playlist.name, playlist.owner);
        }
    }
}

fn print_queue(tracks: &[Track]) {
    if tracks.is_empty() {
        println!("Queue is empty");
        return;
    }
    for (i, track) in tracks.iter().enumerate() {
        println!(
            "  {}. {} — {} ({})",
            i + 1,
            track.name,
            format_artists(&track.artists),
            format_duration(track.duration),
        );
    }
}

fn print_devices(devices: &[DeviceInfo]) {
    if devices.is_empty() {
        println!("No devices available");
        return;
    }
    for device in devices {
        let marker = if device.active.is_active() {
            "* "
        } else {
            "  "
        };
        let active_label = if device.active.is_active() {
            " [active]"
        } else {
            ""
        };
        println!(
            "{marker}{} ({}){active_label}",
            device.name,
            format_device_type(device.device_type),
        );
    }
}

fn format_device_list(devices: &[DeviceInfo]) -> String {
    devices
        .iter()
        .map(|d| format!("  {} ({})", d.name, format_device_type(d.device_type)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn format_artists(artists: &[Artist]) -> String {
    if artists.is_empty() {
        return "Unknown Artist".to_string();
    }
    artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_duration(d: Duration) -> String {
    let total_secs = d.as_secs();
    let minutes = total_secs / 60;
    let seconds = total_secs % 60;
    format!("{minutes}:{seconds:02}")
}

fn format_status_icon(status: PlaybackStatus) -> &'static str {
    match status {
        PlaybackStatus::Playing => "▶",
        PlaybackStatus::Paused => "⏸",
    }
}

fn format_shuffle(shuffle: ShuffleState) -> &'static str {
    match shuffle {
        ShuffleState::Off => "off",
        ShuffleState::On => "on",
    }
}

fn format_repeat(repeat: RepeatMode) -> &'static str {
    match repeat {
        RepeatMode::Off => "off",
        RepeatMode::Track => "track",
        RepeatMode::Context => "context",
    }
}

fn format_device_type(dt: DeviceType) -> &'static str {
    match dt {
        DeviceType::Computer => "Computer",
        DeviceType::Smartphone => "Smartphone",
        DeviceType::Speaker => "Speaker",
        DeviceType::Other => "Other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_duration_zero() {
        assert_eq!(format_duration(Duration::ZERO), "0:00");
    }

    #[test]
    fn format_duration_seconds_only() {
        assert_eq!(format_duration(Duration::from_secs(45)), "0:45");
    }

    #[test]
    fn format_duration_minutes_and_seconds() {
        assert_eq!(format_duration(Duration::from_secs(210)), "3:30");
    }

    #[test]
    fn format_duration_pads_seconds() {
        assert_eq!(format_duration(Duration::from_secs(61)), "1:01");
    }

    #[test]
    fn format_artists_single() {
        let artists = vec![Artist {
            id: sp_core::ArtistId::new("a1".to_string()),
            name: "Adele".to_string(),
        }];
        assert_eq!(format_artists(&artists), "Adele");
    }

    #[test]
    fn format_artists_multiple() {
        let artists = vec![
            Artist {
                id: sp_core::ArtistId::new("a1".to_string()),
                name: "Artist One".to_string(),
            },
            Artist {
                id: sp_core::ArtistId::new("a2".to_string()),
                name: "Artist Two".to_string(),
            },
        ];
        assert_eq!(format_artists(&artists), "Artist One, Artist Two");
    }

    #[test]
    fn format_artists_empty() {
        assert_eq!(format_artists(&[]), "Unknown Artist");
    }

    #[test]
    fn format_status_icons() {
        assert_eq!(format_status_icon(PlaybackStatus::Playing), "▶");
        assert_eq!(format_status_icon(PlaybackStatus::Paused), "⏸");
    }

    #[test]
    fn format_shuffle_values() {
        assert_eq!(format_shuffle(ShuffleState::Off), "off");
        assert_eq!(format_shuffle(ShuffleState::On), "on");
    }

    #[test]
    fn format_repeat_values() {
        assert_eq!(format_repeat(RepeatMode::Off), "off");
        assert_eq!(format_repeat(RepeatMode::Track), "track");
        assert_eq!(format_repeat(RepeatMode::Context), "context");
    }

    #[test]
    fn format_device_type_values() {
        assert_eq!(format_device_type(DeviceType::Computer), "Computer");
        assert_eq!(format_device_type(DeviceType::Smartphone), "Smartphone");
        assert_eq!(format_device_type(DeviceType::Speaker), "Speaker");
        assert_eq!(format_device_type(DeviceType::Other), "Other");
    }
}
