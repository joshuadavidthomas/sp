# sp

A personal Spotify TUI client for Linux. Optimized for feel, not features.

## Goals

- Fast to launch, fast to type (`sp`)
- UX that feels right — layout, navigation, and keybindings are mine to own
- Always-on daemon handles playback, state, and Spotify Connect
- TUI is a thin client that attaches/detaches without interrupting music
- CLI commands are another thin client for scripting and quick control
- Inline terminal mode preferred (scrollback-friendly, no alt-screen hijack)

## Non-Goals

- Public release / broad compatibility
- Feature parity with the official Spotify client
- Podcast support
- Social features (friend activity, collaborative playlists)

## Architecture

### Client-Server

The daemon (`sp daemon`) is the single source of truth. It runs in the background, owns playback, holds Spotify API state, and exposes everything over a Unix socket. Clients connect to it.

```
                    ┌──────────────────────────────────────┐
                    │           sp daemon (daemon)           │
                    │                                      │
                    │  ┌────────────┐  ┌────────────────┐  │
                    │  │ sp-playback│  │    sp-api      │  │
                    │  │            │  │                │  │
                    │  │ librespot  │  │  Web API       │  │
                    │  │ audio out  │  │  auth          │  │
                    │  │ Connect    │  │  search        │  │
                    │  │ device     │  │  library       │  │
                    │  └────────────┘  └────────────────┘  │
                    │                                      │
                    │  ┌────────────────────────────────┐  │
                    │  │          sp-server             │  │
                    │  │                                │  │
                    │  │  Unix socket listener          │  │
                    │  │  JSON-RPC protocol             │  │
                    │  │  Event subscriptions (push)    │  │
                    │  └────────────────────────────────┘  │
                    │                                      │
                    └──────────────────┬───────────────────┘
                                       │
                            Unix socket │ $XDG_RUNTIME_DIR/sp.sock
                                       │
                    ┌──────────────────┼───────────────────┐
                    │                  │                    │
                    ▼                  ▼                    ▼
             ┌─────────────┐   ┌─────────────┐     ┌─────────────┐
             │   sp (TUI)  │   │  sp <cmd>   │     │  phone /    │
             │             │   │  (CLI)      │     │  desktop    │
             │  ftui app   │   │             │     │  (Connect)  │
             │  subscribes │   │  one-shot   │     │             │
             │  to events  │   │  commands   │     │             │
             └─────────────┘   └─────────────┘     └─────────────┘
```

### Why Client-Server

- **Attach/detach**: Open the TUI, close it, open it again — music never stops.
- **Multiple clients**: TUI in one terminal, `sp next` from another, phone controlling via Connect — all see the same state.
- **Clean separation**: The TUI never touches librespot or the Spotify API directly. It's purely a view.
- **Daemon lifecycle**: Start once (systemd, login script, manually), forget about it.

### Crate Structure

```
sptui/
├── Cargo.toml              # Workspace root
├── rust-toolchain.toml
├── .rustfmt.toml
├── .editorconfig
├── crates/
│   ├── sp/                 # Binary crate — TUI client + CLI subcommands
│   ├── sp-daemon/          # Library crate — daemon runtime logic
│   ├── sp-tui/             # TUI layer — views, keybindings, layout
│   ├── sp-client/          # Client library — connects to daemon over Unix socket
│   ├── sp-server/          # Server library — socket listener, request dispatch
│   ├── sp-protocol/        # Shared protocol — messages, events, serialization
│   ├── sp-playback/        # Playback engine — librespot integration, audio backends
│   ├── sp-api/             # Spotify Web API client — auth, search, library, playlists
│   └── sp-core/            # Shared types — track, album, artist, playlist models
```

### Dependency Layers

```
Foundation (no internal deps):
  sp-core          — shared types
  sp-protocol      — message types, serialization

Domain (foundation deps only):
  sp-playback      — depends on: sp-core
  sp-api           — depends on: sp-core
  sp-client        — depends on: sp-core, sp-protocol
  sp-server        — depends on: sp-core, sp-protocol

Application:
  sp-tui           — depends on: sp-core, sp-client
  sp-daemon        — depends on: sp-core, sp-server, sp-playback, sp-api
  sp               — depends on: sp-core, sp-client, sp-tui, sp-daemon
```

### Protocol (sp-protocol)

JSON-RPC over Unix socket. Two message types:

**Requests** (client → daemon): Commands with a response.

```json
{"jsonrpc": "2.0", "method": "play_pause", "id": 1}
{"jsonrpc": "2.0", "method": "search", "params": {"query": "radiohead"}, "id": 2}
{"jsonrpc": "2.0", "method": "get_state", "id": 3}
```

**Events** (daemon → client): Pushed to subscribed clients when state changes.

```json
{"jsonrpc": "2.0", "method": "state_changed", "params": {"playing": true, "track": {...}}}
{"jsonrpc": "2.0", "method": "progress", "params": {"position_ms": 42000, "duration_ms": 215000}}
```

Clients subscribe to events on connect. The TUI subscribes to everything. CLI commands typically send one request, get one response, and disconnect.

### Daemon Lifecycle

```
sp daemon start             # Start the daemon (foreground)
sp daemon start -d          # Start the daemon (background / detached)
sp daemon stop              # Stop the daemon
sp daemon status            # Check if daemon is running
```

The daemon can also be managed by systemd:

```ini
# ~/.config/systemd/user/sp-daemon.service
[Unit]
Description=sp - Spotify daemon

[Service]
ExecStart=%h/.cargo/bin/sp daemon start
Restart=on-failure

[Install]
WantedBy=default.target
```

Auto-start behavior: When `sp` (TUI or CLI) can't find a running daemon, it starts one automatically in the background before connecting. This means you can just type `sp` and it works — daemon management is invisible unless you want it.

## Dependencies

| Crate | Purpose |
|-------|---------|
| `ftui` | TUI framework (layout, widgets, runtime, rendering) |
| `asupersync` | Async runtime (structured concurrency, channels, timers) |
| `librespot` | Spotify Connect protocol, audio decoding, playback |
| `rspotify` | Spotify Web API client (search, library, playlists, auth) |
| `serde` / `serde_json` | Serialization for protocol, config, API responses, cache |
| `toml` | Config file parsing |
| `dirs` | XDG directory resolution |
| `clap` | CLI argument parsing |

`ftui` and `asupersync` may not be fully published on crates.io — use git dependencies.

## Workspace Conventions

Follows the same patterns as `django-language-server`:

### Root Cargo.toml

```toml
[workspace]
members = ["crates/*"]
resolver = "2"
default-members = ["crates/sp"]

[workspace.dependencies]
# Internal crates (alphabetical)
sp = { path = "crates/sp" }
sp-api = { path = "crates/sp-api" }
sp-client = { path = "crates/sp-client" }
sp-core = { path = "crates/sp-core" }
sp-daemon = { path = "crates/sp-daemon" }
sp-playback = { path = "crates/sp-playback" }
sp-protocol = { path = "crates/sp-protocol" }
sp-server = { path = "crates/sp-server" }
sp-tui = { path = "crates/sp-tui" }

# Core pinned dependencies
ftui = { git = "https://github.com/Dicklesworthstone/frankentui.git" }
asupersync = { git = "https://github.com/Dicklesworthstone/asupersync.git" }
librespot = "0.6"

# External dependencies (alphabetical)
clap = { version = "4.5", features = ["derive"] }
dirs = "6.0"
rspotify = { version = "0.13", features = ["client-ureq"] }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
thiserror = "2.0"
toml = "0.9"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "fmt"] }

[workspace.lints.clippy]
pedantic = { level = "warn", priority = -1 }
missing_errors_doc = "allow"
```

### Crate Cargo.toml Rules

- **All dependency versions** go in `[workspace.dependencies]` in root. Crates reference with `dep = { workspace = true }`. Never specify a version in a crate's `Cargo.toml`.
- **Internal deps first**, blank line, then external deps. Both groups alphabetical.
- **`[lints] workspace = true`** in every crate.
- **Versioning**: Only `sp` (the sole binary) carries a release version. All library crates use `version = "0.0.0"`.

Example library crate:

```toml
[package]
name = "sp-core"
version = "0.0.0"
edition = "2021"

[dependencies]
serde = { workspace = true }
serde_json = { workspace = true }

[lints]
workspace = true
```

Example binary crate (`sp` is the only binary — daemon runs via `sp daemon`):

```toml
[package]
name = "sp"
version = "0.1.0"
edition = "2021"

[dependencies]
sp-client = { workspace = true }
sp-core = { workspace = true }
sp-daemon = { workspace = true }
sp-tui = { workspace = true }

clap = { workspace = true }
dirs = { workspace = true }
tracing = { workspace = true }

[lints]
workspace = true
```

### Config Files

**`rust-toolchain.toml`**: Pin Rust version.

**`.rustfmt.toml`**: Vertical imports, grouped std → external → crate.

```toml
group_imports = "StdExternalCrate"
imports_granularity = "Item"
imports_layout = "Vertical"
reorder_imports = true
unstable_features = true
```

**Module convention**: Uses `module.rs` + `module/` directory, NOT `module/mod.rs`.

## TUI Design

### Framework

Uses FrankenTUI (`ftui`) with the Elm/Bubbletea architecture:

```rust
impl Model for App {
    type Message = Msg;

    fn update(&mut self, msg: Msg) -> Cmd<Msg>;
    fn view(&self, frame: &mut Frame);
}
```

All state lives in the model. Events from the daemon (via `sp-client`) are mapped into messages. The TUI is a pure view of daemon state — it never calls the Spotify API or librespot directly.

### Screen Mode

Inline mode by default — UI occupies a fixed region at the bottom of the terminal while preserving scrollback. Full alt-screen mode available as a flag (`sp --fullscreen`).

### Views

**Now Playing** (default view):
- Track title, artist, album
- Progress bar with elapsed / total time
- Playback controls state (playing/paused, shuffle, repeat)
- Album art (if terminal supports sixel/kitty graphics protocol — stretch goal)
- Volume indicator

**Queue**:
- Current queue with upcoming tracks
- Navigate and reorder

**Search**:
- Fuzzy search across tracks, albums, artists, playlists
- Results grouped by type
- Enter to play, queue, or browse

**Library**:
- Saved tracks, albums, playlists
- Browse artist discographies

**Playlists**:
- Browse and select playlists
- View tracks within a playlist

### Navigation

Vim-style keybindings as the default:

| Key | Action |
|-----|--------|
| `j` / `k` | Move down / up |
| `h` / `l` | Back / forward (or collapse/expand) |
| `Enter` | Play / select |
| `Space` | Toggle play/pause |
| `/` | Search |
| `q` | Quit (TUI only — daemon keeps playing) |
| `n` | Next track |
| `p` | Previous track |
| `s` | Toggle shuffle |
| `r` | Cycle repeat (off → track → context) |
| `+` / `-` | Volume up / down |
| `Tab` | Cycle views |
| `1-5` | Jump to view (now playing, queue, search, library, playlists) |
| `a` | Add to queue |
| `g` | Go to top |
| `G` | Go to bottom |

### Theming

Minimal built-in theme. Colors defined in config file:

```toml
[theme]
accent = "#1DB954"      # Spotify green
bg = "default"          # Terminal default
fg = "default"
dimmed = "#666666"
progress_bar = "#1DB954"
progress_bg = "#333333"
```

## Playback Engine (sp-playback)

Lives in the daemon only. No client ever touches this directly.

### librespot Integration

Wraps `librespot` to provide:

- Spotify Connect device registration (appears in Spotify apps)
- Audio decoding and playback
- Backend selection: PulseAudio (default), ALSA, rodio
- Gapless playback
- Volume control (software mixing)
- Bitrate selection (96/160/320 kbps)

### Connect Device

The daemon registers as a Spotify Connect device. This means:

- Other Spotify clients (phone, desktop, web) can see and control `sp`
- `sp` can transfer playback to/from other devices
- Playback state syncs across clients
- Connect events (play, pause, track change from external client) are pushed to all connected TUI/CLI clients

## API Layer (sp-api)

Lives in the daemon only. Clients request data through the protocol; they never hit the Spotify API directly.

### Authentication

Uses `rspotify` for OAuth PKCE flow:

1. First run: opens browser for Spotify authorization
2. Receives callback with auth code
3. Exchanges for access + refresh tokens
4. Tokens cached in `$XDG_DATA_HOME/sp/credentials.json`
5. Auto-refresh on expiry

### API Surface

| Feature | Endpoint Group |
|---------|---------------|
| Now playing | Player |
| Search | Search |
| Saved tracks/albums | Library |
| Playlists | Playlists |
| Artist/album browse | Artists, Albums |
| Queue management | Player |
| Device listing/transfer | Player |

### Caching

- Library data (saved tracks, playlists) cached locally in the daemon
- Cache invalidated on a reasonable interval or on explicit refresh
- Search results not cached (always fresh)

## Configuration

Config file at `$XDG_CONFIG_HOME/sp/config.toml`:

```toml
[daemon]
auto_start = true          # Start daemon automatically if not running

[playback]
backend = "pulseaudio"     # pulseaudio | alsa | rodio
bitrate = 320              # 96 | 160 | 320
volume = 80                # 0-100
device_name = "sp"         # Spotify Connect device name
gapless = true

[ui]
screen_mode = "inline"     # inline | fullscreen
ui_height = 12             # rows reserved for UI (inline mode)
vim_keys = true

[theme]
accent = "#1DB954"
```

## File Layout

```
$XDG_CONFIG_HOME/sp/
└── config.toml

$XDG_DATA_HOME/sp/
├── credentials.json        # OAuth tokens
└── cache/                  # Library cache

$XDG_CACHE_HOME/sp/
└── audio/                  # librespot audio file cache (optional)

$XDG_RUNTIME_DIR/
├── sp.sock                 # Unix socket (daemon ↔ clients)
└── sp.pid                  # Daemon PID file
```

## CLI Interface

```
sp                          # Launch TUI (auto-starts daemon if needed)
sp --fullscreen             # Launch TUI in alt-screen mode

sp daemon start             # Start daemon (foreground)
sp daemon start -d          # Start daemon (background)
sp daemon stop              # Stop daemon
sp daemon status            # Check daemon status

sp play                     # Toggle play/pause
sp next                     # Next track
sp prev                     # Previous track
sp status                   # Print current track info
sp search <query>           # Search and print results
sp queue                    # Print current queue
sp devices                  # List available Spotify Connect devices
sp transfer <device>        # Transfer playback to another device
sp volume [0-100]           # Get or set volume
```

All commands except `daemon start` connect to the running daemon. If no daemon is running and `auto_start = true` (default), they start one first.

## Build Plan

### Phase 1: Daemon plays music

- [ ] Project scaffolding (workspace, crates, dependencies)
- [ ] `sp-core` types (Track, Album, Artist, Playlist, PlayState)
- [ ] `sp-api` — OAuth flow, token storage, basic API calls
- [ ] `sp-playback` — librespot session, Connect device, audio output
- [ ] `sp-protocol` — message types, serialization
- [ ] `sp-server` — Unix socket listener, request dispatch
- [ ] `sp daemon` subcommand — starts daemon, plays music
- [ ] Verify: daemon runs, appears as Connect device, plays audio

### Phase 2: Clients talk to daemon

- [ ] `sp-client` — connect to daemon, send requests, subscribe to events
- [ ] CLI subcommands in `sp` binary — `sp play`, `sp next`, `sp status`
- [ ] Auto-start daemon when client can't connect
- [ ] Verify: `sp status` prints current track, `sp next` skips

### Phase 3: TUI sees music

- [ ] `sp-tui` — ftui App skeleton, Model/Message/Cmd wiring
- [ ] Wire `sp-client` events into ftui messages
- [ ] Now Playing view — track info, progress bar, playback state
- [ ] Keyboard controls — all commands go through `sp-client` to daemon
- [ ] Verify: `sp` opens TUI, shows what's playing, controls work

### Phase 4: TUI finds music

- [ ] Search view — query input, results display, play from results
- [ ] Queue view — show upcoming tracks, basic reordering
- [ ] Library view — saved tracks, albums
- [ ] Playlist view — browse and play playlists

### Phase 5: Live with it

- [ ] Config file support
- [ ] Theming
- [ ] systemd unit file
- [ ] Cache layer for library data in daemon
- [ ] Reconnection handling (daemon restarts, TUI reconnects)
- [ ] Polish — layout tweaks, edge cases, error handling
