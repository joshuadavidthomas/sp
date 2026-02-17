use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use sp_client::Client;
use sp_client::ClientError;
use sp_core::DeviceInfo;
use sp_core::PlayState;
use sp_core::PlaybackStatus;
use sp_core::RepeatMode;
use sp_core::SearchResults;
use sp_core::ShuffleState;
use sp_core::Track;
use sp_core::Volume;
use sp_core::fmt::format_artists;
use sp_core::fmt::format_duration;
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
            device.name, device.device_type,
        );
    }
}

fn format_device_list(devices: &[DeviceInfo]) -> String {
    devices
        .iter()
        .map(|d| format!("  {} ({})", d.name, d.device_type))
        .collect::<Vec<_>>()
        .join("\n")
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

#[cfg(test)]
mod tests {
    use sp_core::DeviceType;

    use super::*;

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
    fn device_type_display() {
        assert_eq!(DeviceType::Computer.to_string(), "Computer");
        assert_eq!(DeviceType::Smartphone.to_string(), "Smartphone");
        assert_eq!(DeviceType::Speaker.to_string(), "Speaker");
        assert_eq!(DeviceType::Other.to_string(), "Other");
    }
}
