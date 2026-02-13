# Build Plan

## Dependencies

Research findings and version decisions for all external dependencies.

### ftui (FrankenTUI)

TUI framework with Elm/Bubbletea architecture.

- **crates.io**: `ftui` v0.1.1 (published, but not all sub-crates are on crates.io yet)
- **GitHub**: https://github.com/Dicklesworthstone/frankentui
- **Sub-crates**: ftui-core, ftui-layout, ftui-text, ftui-runtime, ftui-render, ftui-style, ftui-widgets, ftui-extras
- **Architecture**: Model trait with `init`, `update`, `view`, `subscriptions` — matches our spec
- **Inline mode**: First-class support via `ScreenMode::Inline { ui_height }` — exactly what we want
- **Decision**: Use `ftui = "0.1"` from crates.io. If we hit missing sub-crate issues, fall back to git dep.

### asupersync

Async runtime with structured concurrency.

- **crates.io**: Not published
- **GitHub**: https://github.com/Dicklesworthstone/asupersync
- **Key features**: Region-owned tasks, cancel-correct protocols, channels, structured concurrency
- **API**: Uses `Cx` context handle, `Outcome` four-valued result type, `Scope` for structured spawning
- **Decision**: Git dependency required. Evaluate whether we actually need this or if tokio is simpler for our use case. The daemon needs async for socket I/O + playback events — tokio is battle-tested and librespot already uses tokio internally.

> **Open question**: Do we use asupersync as spec'd, or switch to tokio? librespot and rspotify both depend on tokio already. Adding asupersync means two async runtimes or bridging between them. Recommend revisiting this before Phase 1.

### librespot

Spotify Connect protocol and audio playback.

- **crates.io**: v0.8.0 (spec had 0.6 — updated)
- **Sub-crates**:
  - `librespot-core` — session, authentication, Mercury protocol
  - `librespot-playback` — audio decoding, backend selection
  - `librespot-connect` — Spotify Connect device, spirc (remote control)
  - `librespot-discovery` — mDNS device advertisement
- **Audio backends** (librespot-playback features):
  - `rodio-backend` (default) — cross-platform via cpal
  - `pulseaudio-backend` — PulseAudio via libpulse bindings
  - `alsa-backend` — direct ALSA
  - `gstreamer-backend`, `jackaudio-backend`, `portaudio-backend`, `sdl-backend`
- **Decision**: Use `librespot = "0.8"`. Enable `pulseaudio-backend` as default for Linux, keep `rodio-backend` and `alsa-backend` as feature flags on sp-playback.

### rspotify

Spotify Web API client.

- **crates.io**: v0.15.3 (spec had 0.13 — updated)
- **HTTP backends**:
  - `client-reqwest` (default, async) — pulls in tokio
  - `client-ureq` (sync) — no async runtime needed
- **Decision**: Use `rspotify = { version = "0.15", features = ["client-ureq"] }` for sync API calls in the daemon. If we switch to tokio, reconsider `client-reqwest`.

### Other dependencies

| Crate | Version | Notes |
|-------|---------|-------|
| `clap` | 4.5 | CLI parsing, `derive` feature |
| `dirs` | 6.0 | XDG directory resolution |
| `serde` | 1.0 | Serialization, `derive` feature |
| `serde_json` | 1.0 | JSON for protocol messages |
| `thiserror` | 2.0 | Error types for library crates |
| `anyhow` | 1.0 | Error handling for the binary crate |
| `toml` | 0.9 | Config file parsing |
| `tracing` | 0.1 | Logging |
| `tracing-subscriber` | 0.3 | Log output, `env-filter` + `fmt` features |
| `tokio` | 1.0 | Async runtime (if we drop asupersync) |

## Phase 0: Project scaffolding

Set up the workspace so `cargo check --workspace` passes with empty crates.

### 0.1 Workspace Cargo.toml

- [ ] Create root `Cargo.toml` with `[workspace]` members and resolver
- [ ] Define all `[workspace.dependencies]` — internal crates + external deps
- [ ] Define `[workspace.lints.clippy]` — pedantic warnings

### 0.2 Crate stubs

Create each crate directory with `Cargo.toml` and minimal `src/lib.rs` or `src/main.rs`:

- [ ] `crates/sp-core/` — `lib.rs`
- [ ] `crates/sp-protocol/` — `lib.rs`
- [ ] `crates/sp-playback/` — `lib.rs`
- [ ] `crates/sp-api/` — `lib.rs`
- [ ] `crates/sp-client/` — `lib.rs`
- [ ] `crates/sp-server/` — `lib.rs`
- [ ] `crates/sp-tui/` — `lib.rs`
- [ ] `crates/sp-daemon/` — `lib.rs`
- [ ] `crates/sp/` — `main.rs`

### 0.3 Config files

- [x] `rust-toolchain.toml` — pin Rust 1.93
- [x] `.rustfmt.toml` — vertical imports, grouped std/external/crate
- [x] `.editorconfig`
- [x] `.gitignore` — `/target`

### 0.4 Verify

- [ ] `cargo check --workspace` passes
- [ ] `cargo +nightly fmt --check` passes
- [ ] `cargo clippy --workspace -- -D warnings` passes

## Phase 1: Daemon plays music

Get the daemon running, authenticated with Spotify, playing audio, and visible as a Connect device.

### 1.1 sp-core

- [ ] `Track` — id, name, artists, album, duration
- [ ] `Album` — id, name, artists, images
- [ ] `Artist` — id, name
- [ ] `Playlist` — id, name, owner, tracks
- [ ] `PlayState` — current track, playing/paused, progress, shuffle, repeat mode, volume
- [ ] `DeviceInfo` — id, name, type, active
- [ ] `RepeatMode` enum — Off, Track, Context
- [ ] Serde derives on all types

### 1.2 sp-protocol

- [ ] `Request` enum — all client→daemon commands (PlayPause, Next, Prev, Search, GetState, etc.)
- [ ] `Response` enum — success payloads, errors
- [ ] `Event` enum — daemon→client push notifications (StateChanged, Progress, etc.)
- [ ] JSON-RPC framing — message ID, method name, params
- [ ] Serialization/deserialization with serde_json
- [ ] Newline-delimited message format for the socket

### 1.3 sp-api

- [ ] OAuth PKCE flow — open browser, receive callback, exchange code for tokens
- [ ] Token storage — read/write `$XDG_DATA_HOME/sp/credentials.json`
- [ ] Token refresh on expiry
- [ ] Wrapper around `rspotify` client with auth lifecycle
- [ ] Basic API calls — get current playback, search, get library

### 1.4 sp-playback

- [ ] librespot session initialization with stored credentials
- [ ] Spotify Connect device registration (device name from config)
- [ ] Audio backend selection — PulseAudio default, ALSA and rodio as options
- [ ] Play/pause/next/prev control
- [ ] Volume control (software mixing)
- [ ] Connect event handling — external clients controlling playback

### 1.5 sp-server

- [ ] Unix socket listener at `$XDG_RUNTIME_DIR/sp.sock`
- [ ] Accept multiple concurrent client connections
- [ ] Parse incoming JSON-RPC requests
- [ ] Dispatch requests to playback/API handlers
- [ ] Push events to subscribed clients
- [ ] PID file management at `$XDG_RUNTIME_DIR/sp.pid`

### 1.6 sp-daemon

- [ ] Daemon runtime — wires together sp-server, sp-playback, sp-api
- [ ] Startup sequence — auth check, librespot session, socket listener
- [ ] Graceful shutdown on SIGTERM/SIGINT
- [ ] State coordination — playback events propagated to connected clients

### 1.7 sp binary (daemon subcommand)

- [ ] `sp daemon start` — run daemon in foreground
- [ ] `sp daemon start -d` — fork to background
- [ ] `sp daemon stop` — send shutdown signal
- [ ] `sp daemon status` — check PID file and socket

### 1.8 Verify

- [ ] Daemon starts and listens on socket
- [ ] Appears as a Spotify Connect device
- [ ] Plays audio when controlled from phone/desktop Spotify

## Phase 2: Clients talk to daemon

Connect clients to the daemon over the Unix socket. CLI commands work.

### 2.1 sp-client

- [ ] Connect to Unix socket at `$XDG_RUNTIME_DIR/sp.sock`
- [ ] Send JSON-RPC requests, receive responses
- [ ] Subscribe to event stream
- [ ] Reconnection logic — detect broken socket, attempt reconnect
- [ ] Connection timeout and error handling

### 2.2 CLI subcommands

- [ ] `sp play` — toggle play/pause
- [ ] `sp next` / `sp prev` — skip tracks
- [ ] `sp status` — print current track info
- [ ] `sp search <query>` — search and print results
- [ ] `sp queue` — print current queue
- [ ] `sp volume [0-100]` — get or set volume
- [ ] `sp devices` — list Spotify Connect devices
- [ ] `sp transfer <device>` — transfer playback

### 2.3 Auto-start daemon

- [ ] Check for running daemon (socket exists, responds to ping)
- [ ] If not running and `auto_start = true`, start daemon in background
- [ ] Wait for socket to become available before sending command

### 2.4 Verify

- [ ] `sp status` prints current track
- [ ] `sp next` skips to next track
- [ ] `sp play` toggles playback
- [ ] Commands auto-start daemon if not running

## Phase 3: TUI sees music

The TUI connects to the daemon and displays playback state. All interaction goes through sp-client.

### 3.1 sp-tui

- [ ] ftui App skeleton — Model, Message, Cmd wiring
- [ ] App state struct — holds playback state, active view, UI state
- [ ] Message types — daemon events, user input, internal UI events
- [ ] Command types — send requests to daemon, subscribe to events

### 3.2 Daemon event wiring

- [ ] sp-client event stream mapped into ftui messages
- [ ] StateChanged → update playback display
- [ ] Progress → update progress bar

### 3.3 Now Playing view

- [ ] Track title, artist, album
- [ ] Progress bar with elapsed / total time
- [ ] Playback state indicators — playing/paused, shuffle, repeat mode
- [ ] Volume indicator

### 3.4 Keyboard controls

- [ ] Space — play/pause
- [ ] n / p — next / prev
- [ ] s — toggle shuffle
- [ ] r — cycle repeat mode
- [ ] +/- — volume
- [ ] q — quit TUI (daemon keeps running)
- [ ] All commands go through sp-client, not direct API/playback calls

### 3.5 Screen modes

- [ ] Inline mode (default) — fixed region, preserves scrollback
- [ ] `sp --fullscreen` flag — alt-screen mode

### 3.6 Verify

- [ ] `sp` opens TUI, shows what's playing
- [ ] Controls work — play/pause, skip, volume
- [ ] Closing TUI doesn't stop playback
- [ ] Reopening TUI shows current state immediately

## Phase 4: TUI finds music

Browse, search, and navigate the Spotify library from the TUI.

### 4.1 Search view

- [ ] Text input for search query
- [ ] Results grouped by type — tracks, albums, artists, playlists
- [ ] Navigate results with j/k
- [ ] Enter to play, a to add to queue
- [ ] / to focus search from any view

### 4.2 Queue view

- [ ] Display upcoming tracks
- [ ] Navigate with j/k
- [ ] Reorder tracks
- [ ] Remove from queue

### 4.3 Library view

- [ ] Saved tracks list
- [ ] Saved albums list
- [ ] Browse artist discographies
- [ ] Navigate and play

### 4.4 Playlist view

- [ ] List playlists
- [ ] View tracks within a playlist
- [ ] Play playlist or individual track

### 4.5 Navigation

- [ ] Tab to cycle views
- [ ] 1-5 to jump to specific view
- [ ] h/l for back/forward
- [ ] g/G for top/bottom of lists

### 4.6 Verify

- [ ] Search returns results, can play from results
- [ ] Queue shows upcoming tracks
- [ ] Library and playlists are browsable
- [ ] Navigation between views is smooth

## Phase 5: Live with it

Polish, configuration, and reliability for daily use.

### 5.1 Configuration

- [ ] Parse `$XDG_CONFIG_HOME/sp/config.toml`
- [ ] Daemon settings — auto_start
- [ ] Playback settings — backend, bitrate, volume, device name, gapless
- [ ] UI settings — screen mode, height, vim keys

### 5.2 Theming

- [ ] Theme section in config — accent, bg, fg, dimmed, progress colors
- [ ] Apply theme to all views
- [ ] Respect terminal default colors

### 5.3 systemd integration

- [ ] Unit file for `sp daemon start`
- [ ] Install instructions

### 5.4 Caching

- [ ] Library data cached in daemon
- [ ] Cache invalidation on interval or explicit refresh
- [ ] Search results always fresh (no cache)

### 5.5 Reliability

- [ ] TUI reconnects if daemon restarts
- [ ] Daemon handles client disconnects gracefully
- [ ] Error messages for auth failures, network issues, no audio device

### 5.6 Polish

- [ ] Layout tweaks
- [ ] Edge cases — empty library, no internet, expired tokens
- [ ] Startup time optimization
