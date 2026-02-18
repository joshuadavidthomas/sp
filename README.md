# sp

A personal music TUI client for Linux with a provider-agnostic architecture. Currently supports Spotify via [librespot](https://github.com/librespot-org/librespot) and the [Spotify Web API](https://developer.spotify.com/documentation/web-api).

> **Disclaimer:** This is an unofficial, personal project. It is not endorsed by, affiliated with, or supported by any music service. Use at your own risk. Requires your own Premium account and developer credentials — no credentials are bundled or shared.

> **Status:** Early development. Core playback, the TUI, CLI, and daemon are functional. Library browsing, search, queue management, and spectrum visualization are implemented. Rough edges remain — expect breaking changes.

## What it does

`sp` is a terminal music player built around a client-server architecture:

- **Daemon** runs in the background, owns playback and provider state
- **TUI** attaches and detaches without interrupting music
- **CLI** commands for scripting and quick control
- **Spectrum visualizer** — real-time FFT audio analysis in the TUI
- **Provider-agnostic** — music service backends are pluggable; core crates have no provider-specific code

```
sp                    # Launch TUI
sp play               # Toggle play/pause
sp next               # Skip track
sp prev               # Previous track
sp status             # Print what's playing
sp search chill vibes # Search for tracks
sp queue              # Show playback queue
sp volume             # Show current volume
sp volume 75          # Set volume to 75%
sp devices            # List available devices
sp transfer kitchen   # Move playback to a device
sp auth login         # Authenticate with provider
sp daemon start -d    # Start daemon in background
```

## Prerequisites

- Linux
- Rust 1.93+ (pinned in `rust-toolchain.toml`)
- A [Spotify Premium](https://www.spotify.com/premium/) account
- A Spotify Developer app with your own Client ID ([setup guide](docs/spotify-setup.md))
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

   This opens your browser for authorization. After approving, credentials are cached locally and you won't need to log in again.

4. **Start the daemon**

   ```bash
   sp daemon start --detach
   ```

   Or run in the foreground (logs to stderr):

   ```bash
   sp daemon start
   ```

5. **Use it**

   ```bash
   sp              # Open the TUI
   sp status       # What's playing?
   sp next         # Skip
   ```

   The daemon auto-starts when you run player commands (configurable).

## TUI

The TUI has five views, accessible via keybindings:

| Key | View |
|-----|------|
| `Esc` | Now Playing |
| `/` | Search |
| `u` | Queue |
| `d` | Device Picker |
| `l` | Library (saved tracks, albums, playlists) |

Playback controls work from any view:

| Key | Action |
|-----|--------|
| `Space` | Play/pause |
| `n` / `p` | Next / previous track |
| `+` / `-` | Volume up/down |
| `s` | Toggle shuffle |
| `r` | Cycle repeat mode |
| `i` | Immersive mode (Now Playing only) |
| `t` / `T` | Cycle theme / open theme picker |

Library navigation uses `j`/`k` (or arrows), `Enter` to drill in, `h`/`Backspace` to go back, and `1`/`2`/`3` to switch between saved tracks, albums, and playlists.

## Architecture

The project is split into provider-agnostic core crates and provider-specific backends. Core crates define traits; backends implement them. Adding a new music service means adding a crate — nothing else changes.

```
crates/
├── sp/             # Binary — TUI client + CLI subcommands
├── sp-core/        # Shared types — track, album, artist, provider traits
├── sp-protocol/    # Shared protocol — messages, events, serialization
├── sp-spectrum/    # Audio analysis — FFT, frequency binning, ring buffer
├── sp-client/      # Client library — connects to daemon over Unix socket
├── sp-server/      # Server library — socket listener, request dispatch
├── sp-daemon/      # Daemon runtime — wires server + providers together
├── sp-tui/         # TUI layer — views, keybindings, layout
├── sp-spotify/     # Provider — Spotify (librespot + rspotify)
└── sp-test/        # Test utilities — mock provider for integration tests
```

## Configuration

Config file at `$XDG_CONFIG_HOME/sp/config.toml`:

```toml
[spotify]
client_id = "your-spotify-client-id"

[daemon]
auto_start = true    # auto-start daemon on player commands (default: true)
```

## Documentation

- [Spotify Setup Guide](docs/spotify-setup.md)

## License

sp is licensed under the MIT license. See the [`LICENSE`](LICENSE) file for more information.
