# sp

A personal music TUI client for Linux. Spotify first, provider-agnostic by design.

> **Status:** Early development. The daemon, TUI, and CLI are not yet functional. Foundation crates (domain types, protocol, Spotify provider) are implemented and tested.

## What it does

`sp` is a terminal music player built around a client-server architecture:

- **Daemon** runs in the background, owns playback and Spotify state
- **TUI** attaches and detaches without interrupting music
- **CLI** commands for scripting and quick control (`sp next`, `sp status`)
- **Spotify Connect** — appears as a device in your Spotify apps

```
sp                    # Launch TUI
sp play               # Toggle play/pause
sp next               # Skip track
sp status             # Print what's playing
sp auth login         # Authenticate with Spotify
```

## Prerequisites

- Linux
- Rust 1.93+ (nightly toolchain, pinned in `rust-toolchain.toml`)
- A [Spotify Premium](https://www.spotify.com/premium/) account
- A Spotify Developer app ([setup guide](docs/spotify-setup.md))
- PulseAudio, ALSA, or another supported audio backend

## Getting Started

1. **Create a Spotify Developer app** — follow the [Spotify setup guide](docs/spotify-setup.md)

2. **Build**

   ```bash
   cargo build --release
   ```

3. **Authenticate**

   ```bash
   sp auth login
   ```

   This opens your browser for Spotify authorization. After approving, credentials are cached locally and you won't need to log in again.

4. **Start the daemon**

   ```bash
   sp daemon start
   ```

5. **Use it**

   ```bash
   sp              # Open the TUI
   sp status       # What's playing?
   sp next         # Skip
   ```

## Project Structure

```
crates/
├── sp/             # Binary — TUI client + CLI subcommands
├── sp-core/        # Shared types — track, album, artist, playlist, provider traits
├── sp-protocol/    # Shared protocol — messages, events, serialization
├── sp-spotify/     # Spotify provider — librespot + rspotify, auth, playback
├── sp-client/      # Client library — connects to daemon over Unix socket
├── sp-server/      # Server library — socket listener, request dispatch
├── sp-daemon/      # Daemon runtime — wires server + provider together
└── sp-tui/         # TUI layer — views, keybindings, layout
```

Provider-agnostic crates never import Spotify code. Adding a new provider (Plex, Jellyfin, local files) means adding a crate — nothing else changes.

## Configuration

Config file at `$XDG_CONFIG_HOME/sp/config.toml`:

```toml
[daemon]
auto_start = true

[playback]
backend = "pulseaudio"    # pulseaudio | alsa | rodio
bitrate = 320             # 96 | 160 | 320
device_name = "sp"        # Spotify Connect device name
gapless = true

[ui]
screen_mode = "inline"    # inline | fullscreen
vim_keys = true
```

## Documentation

- [Spotify Developer App Setup](docs/spotify-setup.md)

## License

MIT
