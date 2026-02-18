# Build Plan

## ftui rendering capabilities

ftui (FrankenTUI) is ported from OpenTUI and has **rich terminal rendering
support**. It is not a lowest-common-denominator TUI library. Use its full
capabilities — never work around limitations that don't exist:

- **`PackedRgba::TRANSPARENT`** — real transparency, not a hack. Use it
  for compositing layers. Don't fake backgrounds with theme colors.
- **Alpha blending** — ftui composites layers with real alpha. Overlays,
  dimmed backdrops, fade effects are all first-class.
- **Overlay/modal system** — built-in modal stack, not hand-rolled z-order.
- **Half-block / Braille canvas** — pixel-level rendering with proper
  color per sub-cell pixel.
- **Rich cell model** — each cell carries fg, bg (both `PackedRgba` with
  alpha), attributes, and grapheme content.

**Rule: when in doubt, use TRANSPARENT, not a hardcoded color.**
If something should "not be there," make it transparent — don't try to
match the background color manually.

## NO EMOJIS

**Never use emoji characters in the TUI.** Emojis render inconsistently
across terminals — wrong widths, colored background boxes, missing
glyphs, broken alignment. Use terminal-native Unicode glyphs only:

- Play: `▶` (U+25B6)  Pause: `‖` (U+2016)
- Skip: `⟨⟨` / `⟩⟩`  Progress: `━` `●`
- Indicators: `▸` `♪` `◦` `▌` `×` `!` `·`
- Blocks: `▓` `░` `█` `▀` `▄`
- Bars: `▁▂▃▄▅▆▇█`

If a character has an emoji presentation variant (like ⏸, ⏯, ⏭),
**do not use it**. It will render with a colored background box in
most terminals. Find a text-mode alternative instead.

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

### librespot

Spotify Connect protocol and audio playback. Used by sp-spotify.

- **crates.io**: v0.8.0 (using git `dev` branch due to cross-dependency compat issue fixed after 0.8 release)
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
- **Decision**: Use librespot from git `dev` branch (cross-dep compat fix not yet in a release). Enable `pulseaudio-backend` as default for Linux, keep `rodio-backend` and `alsa-backend` as feature flags on sp-spotify.

### rspotify

Spotify Web API client. Used by sp-spotify.

- **crates.io**: v0.15.3
- **HTTP backends**:
  - `client-reqwest` (default, async) — pulls in tokio
  - `client-ureq` (sync) — no async runtime needed
- **Decision**: Use `rspotify = "0.15"` with the default `client-reqwest` feature (async, tokio-native).

### Other dependencies

| Crate | Version | Notes |
|-------|---------|-------|
| `clap` | 4.5 | CLI parsing, `derive` feature |
| `dirs` | 6.0 | XDG directory resolution |
| `serde` | 1.0 | Serialization, `derive` feature |
| `serde_json` | 1.0 | JSON for protocol messages |
| `thiserror` | 2.0 | Error types for library crates |
| `anyhow` | 1.0 | Error handling for the binary crate |
| `tokio` | 1.0 | Async runtime (librespot and rspotify are both tokio-native), `full` features |
| `toml` | 0.9 | Config file parsing |
| `tracing` | 0.1 | Logging |
| `tracing-subscriber` | 0.3 | Log output, `env-filter` + `fmt` features |

## Testing Strategy

Tests are part of every phase, not a separate activity. Each subphase includes test tasks alongside implementation.

### Principles

- **Unit tests colocated**: `#[cfg(test)] mod tests` in each file, testing one property per test.
- **Integration tests in `tests/`**: per-crate, testing the public API surface.
- **Test behavior, not wiring**: prefer real test doubles (in-memory impls, temp dirs) over mocks.
- **No live services in CI**: tests requiring Spotify credentials are `#[ignore]`d and run manually.

### Test dependencies

| Crate | Version | Use |
|-------|---------|-----|
| `serde_json` | 1.0 | Already in workspace — used for serde roundtrip assertions |
| `tempfile` | 3.0 | Temp directories for auth file tests |
| `tokio` (test) | 1.0 | `#[tokio::test]` for async tests |

### What to test per layer

**sp-core**: ID newtypes (constructor/accessor/Display roundtrips), serde roundtrips for all domain types, enum exhaustiveness.

**sp-protocol**: `Message::to_line`/`from_line` roundtrips for every variant, serde tag format verification (known-good JSON strings parsed correctly), error paths (malformed JSON, missing fields).

**sp-spotify**: Conversion functions (pure, no I/O — all `convert.rs` functions), error type construction and Display, auth file operations (logout removes files, refresh_token reads file) using `tempfile`, config defaults. Provider trait impls are `#[ignore]` integration tests (need real Spotify account).

**sp-protocol + sp-core combined**: end-to-end serialization — construct a `PlayState`, wrap in `Event::StateChanged`, wrap in `Message::Event`, roundtrip through `to_line`/`from_line`, assert equality.

**sp-server / sp-client**: socket-level integration tests — start a listener, connect a client, send a request, receive a response.

**sp-daemon**: startup/shutdown lifecycle test (no Spotify — mock provider).

**sp (binary)**: CLI argument parsing tests, `--help` output verification.

## Phase 0: Project scaffolding

Set up the workspace so `cargo check --workspace` passes with empty crates.

### 0.1 Workspace Cargo.toml

- [x] Create root `Cargo.toml` with `[workspace]` members and resolver
- [x] Define all `[workspace.dependencies]` — internal crates + external deps
- [x] Define `[workspace.lints.clippy]` — pedantic warnings

### 0.2 Crate stubs

Create each crate directory with `Cargo.toml` and minimal `src/lib.rs` or `src/main.rs`. Each crate lists only the deps it directly uses per the dependency layers:

Foundation:
- [x] `crates/sp-core/` — `lib.rs` — deps: serde, serde_json
- [x] `crates/sp-protocol/` — `lib.rs` — deps: serde, serde_json, thiserror

Domain:
- [x] `crates/sp-spotify/` — `lib.rs` — deps: sp-core, librespot, rspotify, tokio, tracing, thiserror
- [x] `crates/sp-client/` — `lib.rs` — deps: sp-core, sp-protocol, tokio, thiserror, tracing
- [x] `crates/sp-server/` — `lib.rs` — deps: sp-core, sp-protocol, tokio, thiserror, tracing

Application:
- [x] `crates/sp-tui/` — `lib.rs` — deps: sp-core, sp-client, ftui, thiserror
- [x] `crates/sp-daemon/` — `lib.rs` — deps: sp-core, sp-server, sp-spotify, tokio, tracing, thiserror
- [x] `crates/sp/` — `main.rs` — deps: sp-core, sp-client, sp-tui, sp-daemon, sp-spotify, anyhow, clap, dirs, tokio, tracing, tracing-subscriber

### 0.3 Config files

- [x] `rust-toolchain.toml` — pin Rust 1.93
- [x] `.rustfmt.toml` — vertical imports, grouped std/external/crate
- [x] `.editorconfig`
- [x] `.gitignore` — `/target`

### 0.4 Test dependencies

- [x] Add `tempfile` to `[workspace.dependencies]`
- [x] ~~Add `tokio` test-util as `[dev-dependencies]`~~ — not needed, workspace tokio already has `features = ["full"]` which includes test-util

### 0.5 Verify

- [x] `cargo check --workspace` passes
- [x] `cargo test --workspace` passes (no tests yet, but no compilation errors)
- [x] `cargo +nightly fmt --check` passes
- [x] `cargo clippy --workspace -- -D warnings` passes

## Phase 1: Daemon plays music

Get the daemon running, authenticated with Spotify, playing audio, and visible as a Connect device.

### 1.1 sp-core

Provider-agnostic types. Use our own opaque IDs, not Spotify URIs. Provider crates map at the boundary.

- [x] `TrackId`, `AlbumId`, `ArtistId`, `PlaylistId` — opaque ID newtypes
- [x] `Track` — id, name, artists, album, duration
- [x] `Album` — id, name, artists, images
- [x] `Artist` — id, name
- [x] `Playlist` — id, name, owner, tracks
- [x] `PlayState` — current track, playing/paused, progress, shuffle, repeat mode, volume
- [x] `DeviceInfo` — id, name, type, active
- [x] `RepeatMode` enum — Off, Track, Context
- [x] Provider traits — `MusicProvider`, `PlaybackProvider`, `AuthProvider` (sp-spotify implements these)
- [x] Serde derives on all types

#### 1.1 Tests

- [x] ID newtypes: `new` → `as_str` roundtrip, `Display` formatting
- [x] ID serde: JSON roundtrip for each ID type
- [x] ID equality and hashing: same value equal, different values not
- [x] Domain types serde: JSON roundtrip for `Track`, `Album`, `Artist`, `Playlist`, `PlayState`, `DeviceInfo`
- [x] `PlayState` with `track: None` serializes/deserializes correctly
- [x] `RepeatMode` and `DeviceType` enum variant serde (each variant survives roundtrip)

### 1.2 sp-protocol

- [x] `Request` enum — all client→daemon commands (PlayPause, Next, Prev, Search, GetState, etc.)
- [x] `Response` enum — success payloads, errors
- [x] `Event` enum — daemon→client push notifications (StateChanged, Progress, etc.)
- [x] Tagged NDJSON framing — message ID for request/response correlation, events pushed without ID
- [x] Serialization/deserialization with serde_json
- [x] Newline-delimited message format for the socket

#### 1.2 Tests

- [x] `Message::to_line`/`from_line` roundtrip for `Request`, `Response`, and `Event` variants
- [x] `to_line` always ends with exactly one `\n`
- [x] `from_line` tolerates trailing `\n` and bare JSON
- [x] Request tag format: known JSON strings parse to correct `Request` variants
- [x] Response tag format: known JSON strings parse to correct `Response` variants
- [x] Event tag format: known JSON strings parse to correct `Event` variants
- [x] `from_line` with invalid JSON returns `MessageError::Deserialize`
- [x] `from_line` with valid JSON but wrong shape returns `MessageError::Deserialize`
- [x] `ResponseError` Display messages match expected strings
- [x] End-to-end: `PlayState` → `Event::StateChanged` → `Message::Event` → roundtrip

### 1.3 sp-spotify

All Spotify-specific code in one crate. Implements provider traits from sp-core.

Authentication (single OAuth PKCE flow feeds both librespot and rspotify):

```
sp auth login
  │
  1. OAuth PKCE flow (browser opens, user authorizes, redirect captured)
  │   - One Spotify Developer app, one client_id
  │   - Scopes: user-modify-playback-state, user-read-playback-state,
  │     user-read-currently-playing, user-library-read, user-library-modify,
  │     playlist-read-private, playlist-read-collaborative
  │
  2. rspotify: AuthCodePkceSpotify receives the token
  │   - Uses it for Web API calls (search, library, playlists)
  │   - Auto-refreshes via refresh_token
  │   - Token cached to $XDG_DATA_HOME/sp/spotify/token_cache.json
  │
  3. librespot: Credentials::with_access_token(token)
      - Session::connect() → server returns stored_credentials
      - Stored credentials cached to $XDG_DATA_HOME/sp/spotify/credentials.json
      - Future launches use cached credentials directly (no OAuth needed)
```

Quirk: librespot does an extra reconnection on first OAuth token auth (legacy keymaster issue). Transparent after first login — cached stored credentials are used directly.

- [x] Register Spotify Developer app, document client_id setup
- [x] OAuth PKCE flow — browser open, localhost callback, code exchange
- [x] Store OAuth token (access + refresh) for rspotify
- [x] Pass access token to librespot, cache resulting stored credentials
- [x] `sp auth login` / `sp auth logout` / `sp auth whoami`
- [x] Token refresh — rspotify auto-refreshes; librespot uses cached stored credentials
- [x] librespot session initialization with cached stored credentials
- [x] Spotify Connect device registration (device name from config)
- [x] Audio backend selection — PulseAudio default, ALSA and rodio as options
- [x] Play/pause/next/prev control
- [x] Volume control (software mixing)
- [x] Connect event handling — external clients controlling playback
- [x] Web API wrapper — get current playback, search, get library

#### 1.3 Tests

Unit tests (no I/O):
- [x] `convert_repeat_state` and `repeat_mode_to_rspotify` roundtrip for all variants
- [x] `convert_device` maps known `DeviceType` variants correctly, unknown → `Other`
- [x] `chrono_to_std` clamps negative durations to zero
- [x] `SpotifyConfig::default()` returns expected values
- [x] `SpotifyError` variant Display messages are correct
- [x] `SpotifyError::from(librespot::core::Error)` conversion works

File-based tests (tempfile):
- [x] `SpotifyAuth::refresh_token` reads from `{data_dir}/refresh_token`
- [x] `SpotifyAuth::refresh_token` returns `None` when file missing
- [x] `SpotifyAuth::logout` removes `credentials.json` and `refresh_token`
- [x] `SpotifyAuth::logout` succeeds when files don't exist
- [x] `SpotifyAuth::username` returns `None` when no cached credentials

### 1.4 sp-server

- [x] Unix socket listener at `$XDG_RUNTIME_DIR/sp.sock`
- [x] Accept multiple concurrent client connections
- [x] Parse incoming JSON-RPC requests
- [x] Dispatch requests to playback/API handlers
- [x] Push events to subscribed clients
- [x] PID file management at `$XDG_RUNTIME_DIR/sp.pid`

#### 1.4 Tests

- [x] Socket listener accepts a connection and reads a `Message`
- [x] Multiple concurrent clients can connect
- [x] Parse incoming request and dispatch to handler
- [x] Events pushed to all subscribed clients
- [x] PID file created on start, removed on shutdown

### 1.5 sp-daemon

- [x] Daemon runtime — wires together sp-server and sp-spotify
- [x] Startup sequence — auth check, librespot session, socket listener
- [x] Graceful shutdown on SIGTERM/SIGINT
- [x] State coordination — playback events propagated to connected clients

#### 1.5 Tests

- [x] Daemon starts and shuts down cleanly (mock provider, no Spotify)
- [x] SIGTERM triggers graceful shutdown
- [x] Shutdown event pushed to connected clients

### 1.6 sp binary (daemon subcommand)

- [x] `sp daemon start` — run daemon in foreground
- [x] `sp daemon start -d` — fork to background
- [x] `sp daemon stop` — send shutdown signal
- [x] `sp daemon status` — check PID file and socket

#### 1.6 Tests

- [x] CLI argument parsing: `sp daemon start`, `sp daemon stop`, `sp daemon status`
- [x] `sp daemon start -d` flag recognized
- [x] Unknown subcommands produce error

### 1.7 Verify

- [x] Daemon starts and listens on socket
- [x] Appears as a Spotify Connect device
- [x] Plays audio when controlled from phone/desktop Spotify

## Phase 2: Clients talk to daemon

Connect clients to the daemon over the Unix socket. CLI commands work.

### 2.1 sp-client

- [x] Connect to Unix socket at `$XDG_RUNTIME_DIR/sp.sock`
- [x] Send JSON-RPC requests, receive responses
- [x] Subscribe to event stream
- [x] Reconnection logic — detect broken socket, attempt reconnect
- [x] Connection timeout and error handling

### 2.2 CLI subcommands

- [x] `sp play` — toggle play/pause
- [x] `sp next` / `sp prev` — skip tracks
- [x] `sp status` — print current track info
- [x] `sp search <query>` — search and print results
- [x] `sp queue` — print current queue
- [x] `sp volume [0-100]` — get or set volume
- [x] `sp devices` — list Spotify Connect devices
- [x] `sp transfer <device>` — transfer playback

#### 2.2 Tests

- [x] Each CLI subcommand parses correctly
- [x] `sp volume` with no arg prints current volume; with arg sets it
- [x] `sp search` requires a query argument

### 2.3 Auto-start daemon

- [x] Check for running daemon (socket exists, responds to ping)
- [x] If not running and `auto_start = true`, start daemon in background
- [x] Wait for socket to become available before sending command

#### 2.1 Tests

- [x] Client connects to socket and receives response
- [x] Client reconnects after broken socket
- [x] Connection timeout produces an error (not a hang)

#### 2.3 Tests

- [x] Auto-start spawns daemon when socket missing and `auto_start = true`
- [x] Auto-start skips when daemon already running

### 2.4 Verify

- [x] `sp status` prints current track
- [x] `sp next` skips to next track
- [x] `sp play` toggles playback
- [x] Commands auto-start daemon if not running

## Phase 3: TUI sees music

The TUI connects to the daemon and displays playback state. All interaction goes through sp-client.

### 3.1 sp-tui

- [x] ftui App skeleton — Model, Message, Cmd wiring
- [x] App state struct — holds playback state, active view, UI state
- [x] Message types — daemon events, user input, internal UI events
- [x] Command types — send requests to daemon, subscribe to events

### 3.2 ftui + tokio bridge

ftui has its own synchronous event loop (Elm architecture). sp-client is async (tokio). These need to be bridged:

- [x] Determine integration pattern — tokio multi-thread runtime with `Handle::block_on()` from ftui's background threads. `DaemonBridge` struct (clonable, holds socket path + Handle) for `Cmd::task` closures. Each request creates a short-lived client connection (Unix sockets are cheap). Event subscription uses a persistent connection via ftui's `Subscription` trait.
- [x] Prototype the bridge and verify events flow without blocking the UI loop

### 3.3 Daemon event wiring

- [x] sp-client event stream mapped into ftui messages
- [x] StateChanged → update playback display
- [x] Progress → update progress bar

### 3.4 Now Playing view

- [x] Track title, artist, album
- [x] Progress bar with elapsed / total time
- [x] Playback state indicators — playing/paused, shuffle, repeat mode
- [x] Volume indicator

### 3.5 Keyboard controls

- [x] Space — play/pause
- [x] n / p — next / prev
- [x] s — toggle shuffle
- [x] r — cycle repeat mode
- [x] +/- — volume
- [x] q — quit TUI (daemon keeps running)
- [x] All commands go through sp-client, not direct API/playback calls

### 3.6 Screen modes

- [x] Fullscreen mode (alt-screen) — default and only mode
- [ ] ~~Inline mode~~ — deferred, fullscreen is the only mode for now

### 3.7 Verify

- [x] `sp` opens TUI, shows what's playing
- [x] Controls work — play/pause, skip, volume
- [x] Closing TUI doesn't stop playback (not verified with live daemon)
- [x] Reopening TUI shows current state immediately

## Phase 4: TUI finds music

Browse, search, and navigate the Spotify library from the TUI.

### 4.1 Search view

- [x] Text input for search query
- [x] Results grouped by type — tracks, albums, artists, playlists
- [x] Navigate results with j/k
- [x] Enter to play track (PlayTrack protocol + SpotifyProvider impl)
- [x] / to focus search from any view
- [x] Esc to return to now-playing view

### 4.2 Queue view

- [x] Display upcoming tracks
- [x] Navigate with j/k
- [ ] Reorder tracks
- [ ] Remove from queue

### 4.3 Library view

- [x] Saved tracks list
- [x] Saved albums list
- [x] Browse artist discographies
- [x] Navigate and play

### 4.4 Playlist view

- [x] List playlists
- [x] View tracks within a playlist
- [x] Play playlist or individual track

### 4.5 Navigation

- [ ] Tab to cycle views
- [ ] 1-5 to jump to specific view
- [ ] h/l for back/forward
- [x] g/G for top/bottom of lists

### 4.6 Verify

- [ ] Search returns results, can play from results
- [ ] Queue shows upcoming tracks
- [ ] Library and playlists are browsable
- [ ] Navigation between views is smooth

## Phase 4.25: Real audio spectrum

Replace the synthetic spectrum animation with real-time frequency analysis of the audio being played. The spectrum visualizer should reflect the actual music.

### Architecture

The TUI never imports provider crates. Spectrum data flows through the protocol layer as a provider-agnostic type:

```
librespot Player
    │ writes AudioPacket::Samples(Vec<f64>) to Sink
    ▼
AnalysisSink (sp-spotify)
    ├─ forwards samples to real OS sink (passthrough)
    └─ copies last N samples into ring buffer
        │
        ▼
    SpectrumAnalyzer (sp-spectrum)
        │ FFT → magnitude bins → band grouping
        ▼
    SpectrumData { bands: [f32; 32] }
        │ sent via channel
        ▼
    sp-daemon broadcasts Event::SpectrumUpdate
        │ via Unix socket
        ▼
    sp-tui receives Msg::SpectrumUpdate → renders real bars
```

### Where each piece lives

| Component | Crate | Rationale |
|---|---|---|
| `SpectrumData` type | **sp-core** | Shared domain type, provider-agnostic |
| `Event::SpectrumUpdate` variant | **sp-protocol** | Wire format between daemon and client |
| `SpectrumAnalyzer` (FFT + binning) | **sp-spectrum** (new) | Reusable analysis, no provider coupling — any future provider (Plex, local files) can feed it PCM samples |
| `AnalysisSink` (wrapping Sink) | **sp-spotify** | Provider-specific — wraps librespot's `Sink` trait to tap the audio stream |
| Spectrum broadcast loop | **sp-daemon** | Polls analyzer, broadcasts events to connected clients |
| Spectrum consumption | **sp-tui** | Receives `SpectrumUpdate`, replaces synthetic animation |

### Dependency layers (updated)

```
Foundation (no internal deps):
  sp-core, sp-protocol

Analysis:
  sp-spectrum  → sp-core

Domain (foundation deps only):
  sp-spotify   → sp-core, sp-spectrum
  sp-client    → sp-core, sp-protocol
  sp-server    → sp-core, sp-protocol

Application:
  sp-tui       → sp-core, sp-client        (unchanged — no new deps)
  sp-daemon    → sp-core, sp-server, sp-spotify, sp-spectrum
  sp           → sp-core, sp-client, sp-tui, sp-daemon, sp-spotify
```

### New workspace dependencies

| Crate | Use |
|---|---|
| `realfft` | Real-valued FFT (wraps rustfft, ~2× faster than complex FFT for real-valued audio input) |

### 4.25.1 sp-core: SpectrumData type

- [x] `SpectrumData` struct — `bands: Vec<f32>`, normalized 0.0–1.0, logarithmically-spaced frequency bands
- [x] Serde derives for wire transport

#### 4.25.1 Tests

- [x] Serde roundtrip for `SpectrumData`
- [x] Empty bands survives roundtrip

### 4.25.2 sp-spectrum: FFT analysis crate

New crate at `crates/sp-spectrum/`. Pure analysis logic, no provider coupling.

Core type:
```rust
pub struct SpectrumAnalyzer {
    fft: Arc<dyn RealToComplex<f64>>,
    window: Vec<f64>,        // Hann window, pre-computed
    scratch: Vec<Complex64>,
    bands: usize,            // number of output bands (default 32)
    sample_rate: u32,        // 44100 for Spotify
}
```

FFT pipeline:
1. Downmix interleaved stereo → mono: `(L + R) / 2`
2. Apply Hann window (eliminates spectral leakage)
3. Real FFT on 2048 samples → 1025 complex bins (0–22050 Hz)
4. Magnitude: `sqrt(re² + im²)` per bin
5. Log-frequency band grouping: map 1025 linear bins into 32 logarithmic bands (octave-based, more resolution in bass/mids — matches human hearing)
6. dB scale + normalize: `20 * log10(magnitude)`, map to 0.0–1.0 with noise floor cutoff

FFT size 2048 at 44100 Hz = ~46ms window → ~21 spectrum snapshots/sec. The TUI smooths between snapshots at 60fps.

- [x] `SpectrumAnalyzer::new(fft_size, bands, sample_rate)` — pre-computes Hann window, allocates FFT planner
- [x] `SpectrumAnalyzer::analyze(&mut self, samples: &[f64]) -> SpectrumData` — full pipeline
- [x] `RingBuffer` — fixed-capacity ring buffer for PCM samples, `push(samples: &[f64])` overwrites oldest, `read_window(&self, dest: &mut [f64])` copies latest N samples
- [x] Log-frequency band edges computed from sample rate and band count

#### 4.25.2 Tests

- [x] Silence in → all bands near zero
- [x] Single sine wave (e.g., 440 Hz) → peak in the correct band, others low
- [x] Full-scale noise → energy distributed across all bands
- [x] Ring buffer: push more than capacity, read returns latest N samples
- [x] Ring buffer: partial fill returns zero-padded window
- [x] Band count configurable: 16 bands, 32 bands, 64 bands all produce correct-length output
- [x] Benchmark: `analyze()` on 2048 samples completes in <50µs (~6.5µs measured)

### 4.25.3 sp-protocol: SpectrumUpdate event

- [x] Add `Event::SpectrumUpdate(SpectrumData)` variant
- [x] Serde roundtrip tests

#### 4.25.3 Tests

- [x] `Event::SpectrumUpdate` serde roundtrip
- [x] Known JSON tag format matches `"SpectrumUpdate"`

### 4.25.4 sp-spotify: AnalysisSink

Wraps the real audio sink to tap PCM samples before they reach the OS audio backend.

```rust
pub struct AnalysisSink {
    inner: Box<dyn Sink>,
    ring: Arc<Mutex<RingBuffer>>,
}

impl Sink for AnalysisSink {
    fn write(&mut self, packet: AudioPacket, converter: &mut Converter) -> SinkResult<()> {
        if let Ok(samples) = packet.samples() {
            self.ring.lock().unwrap().push(samples);
        }
        self.inner.write(packet, converter)
    }
}
```

- [x] `AnalysisSink` struct — wraps `Box<dyn Sink>` + `Arc<Mutex<RingBuffer>>`
- [x] `Sink::write` implementation — copy samples to ring buffer, then passthrough to inner sink
- [x] `Sink::start` / `Sink::stop` — delegate to inner sink
- [x] Wire into `SpotifyProvider::init_runtime` — wrap the `sink_builder` closure to produce `AnalysisSink`
- [x] Expose `Arc<Mutex<RingBuffer>>` handle for the daemon to poll

#### 4.25.4 Tests

- [x] `AnalysisSink::write` forwards packets to inner sink unchanged
- [x] Ring buffer receives samples after write
- [x] `start`/`stop` delegated to inner sink

### 4.25.5 sp-daemon: Spectrum broadcast

- [x] Spawn a dedicated spectrum analysis task (~60Hz poll rate)
- [x] Task reads latest window from ring buffer, runs `SpectrumAnalyzer::analyze()`
- [x] Broadcasts `Event::SpectrumUpdate` to all connected clients
- [x] Task shuts down cleanly on daemon shutdown
- [x] Skip broadcast when ring buffer is empty (no audio playing)

#### 4.25.5 Tests

- [x] Spectrum task produces events when ring buffer has data
- [x] Spectrum task is silent when ring buffer is empty
- [x] Task shuts down on cancellation signal

### 4.25.6 sp-tui: Real spectrum consumption

- [x] Add `Msg::SpectrumUpdate(SpectrumData)` variant
- [x] Forward `Event::SpectrumUpdate` in `DaemonEventSub`
- [x] Replace synthetic `update_spectrum()` — store received band values, interpolate with attack/decay envelope toward target (keeps 60fps smoothness from 21Hz data)
- [x] Fallback: decay to zero when no spectrum data arrives (paused, disconnected, daemon without spectrum support)
- [x] Remove synthetic sine wave generation

#### 4.25.6 Tests

- [x] `Msg::SpectrumUpdate` updates stored spectrum bands
- [x] Attack/decay smoothing interpolates toward target values
- [x] Spectrum decays to zero when no updates arrive

### 4.25.7 Verify

- [x] Spectrum bars move in response to actual audio (bass hits → low bands spike)
- [x] Smooth animation at 60fps despite 21Hz data rate
- [x] No audible latency or glitches from the analysis tap
- [x] Spectrum decays when paused, resumes when playing
- [x] `cargo bench` confirms `analyze()` stays under 50µs (~5µs measured)

## Phase 4.5: TUI overhaul

This is not a TUI. It's a music player that happens to run in a terminal.

Design reference: Spotify desktop, Apple Music, Tidal. What makes those
feel like music apps? Album art dominates the now-playing screen. Typography
creates dramatic hierarchy — huge track name, medium artist, small album.
Borders and boxes are absent; whitespace and contrast do the work. Color
comes from the content — the album art tints the entire mood. The progress
bar is a first-class element, thick and prominent. Chrome is minimal.
Search is Cmd+K, not a separate screen. Queue is a side panel, not a
destination.

The question: what would Spotify look like if it could only use a terminal?

Currently using 6 of 50+ available ftui widgets, zero horizontal layouts,
zero overlays. Everything is a bordered box with a plain text list inside.
spotify_player is the floor, not the ceiling.

### 4.5.0 Prototypes and design exploration ✅

Throwaway prototypes in `crates/sp-tui/examples/proto_*.rs`. Findings
consolidated in `DESIGN.md`.

- [x] **Now Playing layout prototype** — tested 6 layouts. Winners:
  side-by-side 40/60 borderless, stacked centered, art background.
  30/70 squishes art. Borders are crutches.
- [x] **Borderless prototype** — confirmed: borderless wins everywhere.
  Whitespace, contrast, and color do the work.
- [x] **Track list prototype** — tables over flat lists (flat is noisy).
  Separate tables per search type (tracks/albums/artists) with
  type-appropriate columns. Tab cycles focus. Sidebar art follows
  selection. Inline art (half-block thumbnails) is a stretch goal.
- [x] **Overlay prototype** — search is Cmd+K/Spotlight style (upper third,
  dimmed backdrop). Device picker centered. Key capture in overlays
  (typing q types q, doesn't quit). Cursor hidden when no input active.
- [x] **Toast prototype** — leveled (info/success/warning/danger) with
  colored left edge, title + word-wrapped body, consistent 40-char width,
  fade-to-background dissolve (~3.4s visible, ~0.32s fade).
- [x] **Visualization prototype** — spectrum EQ (32 thick bars, independent
  bounce), standing waveform (braille), plasma backdrop, sparkline.
- [x] **Typography prototype** — block-character big text (3×5 glyphs) for
  track titles, color-as-weight hierarchy for everything else. No variable
  font sizes in terminals — bold/color/spacing is all we have.
- [ ] ~~Color-from-art prototype~~ — deferred to theme engine (4.5.1),
  needs real album art data.
- [ ] ~~Theme prototype~~ — the theme engine itself will be the prototype.

**Player layouts decided:**
- **Full (default):** big block title → artist · album → sparkline →
  progress with controls → waveform.
- **Immersive:** centered big title over full-screen art background.
- **Mini-player (bottom bar):** compact "Now Playing" heading, track meta,
  progress + sparkline. Always visible while browsing.

### 4.5.1 Theme engine

Theming is infrastructure, not polish. Build it before the visual overhaul
so every subsequent section renders through the theme, not hardcoded colors.

The current `theme.rs` is 13 hardcoded colors and 17 style functions used
in 68 places. Replace it with a real theme system that supports built-in
themes, user-defined themes via config, and dynamic album-art-derived
tinting at runtime.

#### Step 1: Theme struct and spotify default

Define the `Theme` struct with all semantic palette fields. No serde yet,
just the data structure and a `spotify()` constructor.

- [x] `Theme` struct in `sp-tui/src/theme.rs` with:
  - Background levels: `bg_deep`, `bg_base`, `bg_surface`, `bg_overlay`,
    `bg_highlight`
  - Foreground levels: `fg_primary`, `fg_secondary`, `fg_muted`, `fg_dim`,
    `fg_disabled`
  - Accent: `accent`, `accent_success`, `accent_warning`, `accent_error`
  - Music-specific: `progress_bar`, `progress_bar_bg`, `spectrum_low`,
    `spectrum_high`, `now_playing_indicator`
  - Toast level colors: reuse `accent` (info), `accent_success`,
    `accent_warning`, `accent_error`
- [x] `Theme::spotify()` — the default, matching prototype colors
- [x] Style factory methods on `Theme` replacing the 17 free functions:
  `track_name()`, `artist()`, `album()`, `body()`, `muted()`, `help()`,
  `error()`, `playing()`, `paused()`, `border()`, `border_focused()`,
  `list_selected()`, `list_normal()`, `active_badge()`, `search_header()`,
  `progress_filled()`, `debug_border()`

#### Step 2: Built-in themes

Prove the palette works across aesthetics. Each theme is a `Theme`
constructor — no file loading yet.

- [x] `Theme::catppuccin_mocha()` — pastel on warm dark
- [x] `Theme::nord()` — muted blue/cyan on dark slate
- [x] `Theme::high_contrast()` — pure white/black with bold accent
- [x] Verify each theme preserves the color-as-weight hierarchy
  (primary > secondary > muted > dim must hold across all themes)

#### Step 3: Wire into the app

Replace hardcoded colors. Every render path goes through `&Theme`.

- [x] Store active `Theme` in `TuiApp`
- [x] Refactor all 71 call sites from `theme::border()` to
  `self.theme.border()` (or `theme.border()` in view helpers)
- [x] Remove old `const` colors and free functions from `theme.rs`
- [x] Spectrum gradient recomputed from `theme.spectrum_low` /
  `theme.spectrum_high`

#### Step 4: Theme switching and persistence

- [x] `t` keybind to cycle through built-in themes
- [x] `T` to open theme picker overlay (list with live preview)
- [x] Persist selection in config (`~/.config/sp/theme`)
- [x] Instant switch — no restart required

#### Step 5: User-defined themes (TOML) — deferred

Deferred — built-in themes cover the core experience. User-defined themes
are polish that can land after the visual overhaul.

- [ ] TOML theme definition: `~/.config/sp/themes/my-theme.toml` or
  inline in `config.toml` under `[theme.colors]`
- [ ] Minimal required fields: `accent` + `bg_base` + `fg_primary`.
  Derive the rest (lighten/darken bg for levels, desaturate fg, etc.)
- [ ] Advanced users can override any slot
- [ ] Validation: warn on low-contrast combinations

#### Step 6: Album-art color integration — deferred

Depends on real album art data from sp-spotify. Wire up after playback
is working end-to-end.

- [ ] Extract 1-2 dominant colors from album art
- [ ] Tint `accent` / `progress_filled` / spectrum gradient with
  dominant color, keeping base theme bg/fg
- [ ] Configurable: `[theme] art_tinting = true/false` (default true)
- [ ] Smooth transition on track change

### 4.5.2 Application shell

Stop treating views as isolated full-screen pages. Build an app with
persistent elements, like every real music player. All shell chrome
renders through the theme engine.

- [x] Persistent now-playing bar at bottom — always visible across every
  view. Shows: track + artist, album, mini progress bar, playback state
  icon, volume, shuffle, repeat. Like Spotify's bottom bar. This is the
  single most impactful change — you never lose context.
- [x] Navigation model — primary content area fills most of the screen.
  Overlays (search, devices, help) appear on top without destroying it.
  Queue slides in as a side panel. Library is the main content. Now-playing
  is the default/home view.
- [x] Responsive layout — adapt to terminal width. Wide (>160 cols):
  two-panel layout (library + now-playing side by side). Medium (80-160):
  single panel with bottom bar. Narrow (<80): compact mode, hide art,
  collapse to essentials.
- [x] Minimal chrome — no borders by default. Use whitespace, alignment,
  and subtle separators (thin rules, contrast changes) instead of boxes
  around everything. Borders only where they serve a purpose (modal edges,
  maybe panel separators).
- [x] Minimum size handling — degrade gracefully below ~80×24. Hide
  spectrum, collapse art, shrink to essential info.

### 4.5.3 Now Playing — the hero view

This is the screen people stare at for hours. It should look like the
album is playing, not like a form with fields.

- [x] Album art, large — this is the visual anchor. HalfBlock mode for
  color fidelity (Braille for resolution if HalfBlock looks bad). Size it
  generously — 30-50% of available space. Art IS the view.
- [ ] Content-driven color — extract dominant color from album art. Tint
  the progress bar, accent color, or background region. Each album should
  feel visually distinct. Even a subtle wash behind the metadata area.
  *(deferred — infrastructure in place via `album_art::dominant_color()`,
  needs real album art data and theme engine integration)*
- [x] Dramatic typography — track title: bold, bright, maybe the largest
  text we can render. Artist: medium weight, secondary color. Album: dim,
  italic. The hierarchy should be visible from across the room.
- [x] Progress bar as a hero element — thick, colored (accent or art-derived),
  with elapsed/remaining flanking: `2:34 ━━━━━━━━━━━━━━━░░░░░ 4:12`.
  Not a thin afterthought.
- [x] Playback state as subtle indicators — small badges or icons for
  shuffle, repeat, volume. Not dominating, just present. Like Spotify's
  small icons below the progress bar.
- [x] Spectrum / visualization fills remaining space — full-width below
  the metadata area. Adapts to available height. Color can follow the
  album's palette too.
- [x] No borders — let the art and typography define the space. Use
  vertical whitespace between sections (art, metadata, progress,
  visualization) instead of boxes.

### 4.5.3.1 Real album art

The hero view allocates 40% of the screen to album art that is currently
a procedural diamond pattern generated from a hash of the album ID. Spotify
hands us actual cover art URLs in every track/album response (`Album.images`
is already `Vec<String>` populated by `sp-spotify::convert`). We need to
fetch, decode, cache, and render the real images.

#### Architecture

The image URLs are public Spotify CDN links (e.g.,
`https://i.scdn.co/image/...`) — no auth required to fetch them. Two
viable approaches:

**Option A: Daemon-side fetch + protocol delivery.** Daemon fetches
images, caches on disk, sends raw RGB pixels (or a cache path) via a new
`Response::AlbumArt` variant. Keeps the "TUI only talks to daemon" rule
strict. Downside: binary image data over the JSON protocol is clunky
(base64 bloat or a second binary channel).

**Option B: TUI-side fetch from public CDN.** The TUI fetches images
directly from the public CDN URL that's already in the `Album.images`
field it receives via `StateChanged`. No auth needed — these are
unauthenticated CDN links. The daemon boundary isn't breached because the
TUI isn't calling the Spotify API; it's fetching a static asset from a
public URL included in data it already has. Downside: TUI gains an HTTP
dependency.

**Decision: Option B.** The URLs are already in the TUI's hands via
`PlayState.track.album.images`. Fetching a public CDN image is no
different from loading a file — it's data retrieval, not API interaction.
This avoids protocol changes, binary encoding overhead, and new daemon
complexity. The fetch happens in a background task; the TUI renders the
procedural placeholder until the real image arrives.

#### Where each piece lives

| Component | Crate | Rationale |
|---|---|---|
| `Album.images` URLs | **sp-core** | Already exists — populated by sp-spotify convert |
| Image fetch + decode | **sp-tui** | Async background task, caches decoded pixels |
| Disk cache | **sp-tui** | `$XDG_CACHE_HOME/sp/art/{hash}.rgb` — avoid re-fetching |
| `ArtRenderer` update | **sp-tui** (widgets) | Sample real pixels instead of procedural pattern |
| Dominant color extraction | **sp-tui** (widgets) | Simple average or k-means on decoded pixels |

#### New workspace dependencies

| Crate | Use |
|---|---|
| `image` | JPEG/PNG decode to RGB pixels (`image = { version = "0.25", default-features = false, features = ["jpeg", "png"] }`) |
| `reqwest` | HTTP fetch (already a transitive dep via rspotify — `reqwest = { version = "0.12", default-features = false, features = ["rustls-tls"] }`) |

#### Step 1: Image fetch and decode

- [x] Add `reqwest` and `image` to workspace deps, wire into sp-tui
- [x] `AlbumArt` type — holds decoded RGB pixel buffer + dimensions
- [x] Async fetch function: URL → HTTP GET → decode JPEG/PNG → resize
  to ~64×64 (terminal art doesn't need more) → return `AlbumArt`
- [x] Pick the best image URL from `Album.images` — Spotify provides
  multiple sizes (640, 300, 64); pick ~300px as a good source for
  64×64 terminal rendering

##### Step 1 Tests

- [x] Decode a known-good embedded JPEG/PNG byte slice → correct
  dimensions and non-zero pixel data
- [x] Missing/empty images list → returns None (graceful fallback)
- [x] Resize to 64×64 produces correct dimensions

#### Step 2: Disk cache

- [x] Cache directory at `$XDG_CACHE_HOME/sp/art/`
- [x] Cache key: FNV-1a hash of the image URL → `{hash}.rgb`
- [x] On fetch: check cache first, skip HTTP if cached
- [x] On decode: write decoded pixels to cache
- [x] No cache eviction for now (album art is small — 64×64×3 = ~12KB
  per image, 1000 albums = ~12MB)

##### Step 2 Tests

- [x] Cache miss → fetches and writes to disk
- [x] Cache hit → reads from disk, no HTTP request
- [x] Corrupt cache file → re-fetches

#### Step 3: Wire into TUI

- [x] `TuiApp` state: `current_art: Option<AlbumArt>`, `art_album_id: Option<AlbumId>`
- [x] On `StateChanged` / `GotState`: if album ID changed, spawn
  background fetch task (`Cmd::task`)
- [x] New `Msg::AlbumArtLoaded(AlbumId, AlbumArt)` — stores pixels,
  triggers re-render
- [x] Guard: only apply if `art_album_id` still matches (user may have
  skipped tracks while fetch was in-flight)

##### Step 3 Tests

- [x] Track change triggers art fetch
- [x] Stale art (wrong album ID) is discarded
- [x] Missing art falls back to procedural placeholder

#### Step 4: Render real pixels

- [x] Update `ArtRenderer::render_cover` to accept `Option<&AlbumArt>`
- [x] When `Some(art)`: sample real RGB pixels with the existing
  cover-scaling algorithm (scale + center-crop already implemented)
- [x] When `None`: fall back to current procedural art (hue from album ID)
- [x] HalfBlock rendering is already correct — just swap the pixel source

##### Step 4 Tests

- [x] Renderer produces non-uniform output with real pixel data
- [x] Fallback to procedural art when no image available
- [x] Cover-scaling math unchanged (existing tests still pass)

#### Step 5: Dominant color extraction (unblocks 4.5.1 Step 6)

- [x] Extract dominant color from decoded album art pixels — simple
  weighted average of brightest quadrant, or basic k-means with k=2
- [x] Expose as `AlbumArt::dominant_color() -> PackedRgba`
- [x] This unblocks the deferred "content-driven color" work in 4.5.1
  Step 6 and 4.5.3

##### Step 5 Tests

- [x] Pure red image → dominant color near red
- [x] Grayscale image → neutral dominant color
- [x] Dominant color is deterministic for same input

### 4.5.4 Track lists — tables, not strings

Every list of tracks (search results, queue, library, playlists) should
look like a real tracklist, not a log file.

- [x] Table widget with columns: `#`, name, artist(s), album, duration
- [x] Column widths: `#` fixed 3, duration fixed 5, name/artist/album
  proportional with min widths
- [x] Truncation with `…` for overflow in narrow columns
- [x] Typography hierarchy within rows: name bold/bright, artist medium,
  album dim, duration muted right-aligned. Eye should jump to the track
  name first.
- [x] Scrollbar on right edge — subtle, thin. Shows position in list.
- [x] Selection highlight spans the full row with accent color background.
  Currently playing track gets a different highlight (or a small `♪`
  indicator in the `#` column).
- [x] VirtualizedList for library views with 1000+ tracks — must feel
  instant even with huge collections *(addressed: Table widget renders
  only visible rows via offset; pagination loads 50 at a time; Row
  construction for 1000 items is sub-millisecond)*
- [x] Section headers in search results — distinct from content rows.
  Background band or rule separator. Count badge: `Tracks (24)`.
  Sections should feel like groups, not just bold text in a flat list.
- [x] Hover/selection should feel responsive — no flicker, no repaint
  delay. Smooth like scrolling through a native app list. *(60fps tick
  rate, offset-based rendering, selection changes render within 1 frame)*

### 4.5.5 Overlays and feedback

Real apps have layers. Search is a floating panel, not a destination.
Every action gives feedback.

- [ ] Search as Cmd+K overlay — Modal that appears centered, focused on
  the text input. Type, results appear below, pick one, overlay vanishes.
  Background dims. This is how every modern app does search now. `/` or
  `Ctrl+K` to invoke.
- [ ] Device picker as overlay — compact modal listing devices with type
  icons, active indicator, volume. Quick pick, quick dismiss. Not a
  full-screen view.
- [ ] Queue as side panel — slides in from the right (or bottom), shows
  upcoming tracks. Stays visible alongside now-playing in wide terminals,
  or overlays in narrow ones. Like Spotify's queue panel.
- [ ] Toast notifications for every action:
  - Volume changes: `🔊 75%` (brief, bottom-right)
  - Shuffle/repeat toggle: `🔀 Shuffle on` (brief)
  - Transfer: `📱 Transferred to Living Room` (longer)
  - Errors: `⚠ No active device` (red, longer)
  - Track added to queue: `Added to queue` (brief)
- [ ] Spinner for async operations — search in progress, library loading,
  connecting to daemon
- [ ] Help overlay (? or F1) — Modal with grouped keybindings by context.
  Clean layout, not a wall of text.

### 4.5.6 Visual system and typography

Establish a consistent visual language. Every element should feel
intentional, not accidental.

- [ ] Contrast hierarchy — 4 levels used consistently everywhere:
  - Accent: Spotify green (or art-derived) — active elements, progress
  - Primary: bright white — track names, headers, anything the eye
    should find first
  - Secondary: medium gray — artists, descriptions, less important text
  - Muted: dark gray — timestamps, metadata, album names, borders
- [ ] Bold for primary content (track names, headers), italic for secondary
  context (album, breadcrumb trail), normal weight for body text
- [ ] Whitespace is design — generous padding between sections. Let content
  breathe. The current `Constraint::Fixed(1)` spacers are a start but too
  uniform. Use Padding widget for intentional spacing.
- [ ] Subtle separators — thin horizontal rules (─) between sections when
  needed, not full boxes. Or just contrast changes.
- [ ] Consistent iconography — small set of Unicode symbols used everywhere:
  `▶` play, `⏸` pause, `🔀` shuffle, `🔁` repeat, `♪` now playing,
  `🔊` volume. Not ASCII art, not emoji inconsistency.

### 4.5.7 Audio visualizations

Go beyond spectrum bars. Cycle with `v` keybind. These should feel like
the music is alive on screen.

- [ ] Visualization mode abstraction — trait or enum that takes FFT band
  data (and optionally raw samples) and renders to a canvas region.
  Swappable at runtime.
- [ ] Spectrum bars (current — keep as default, but color should follow
  album palette when available)
- [ ] Spectrum variations: mirrored bars (reflect below center line), dot
  peaks with decay trails, smoothed bezier curve connecting band tops
- [ ] Spectrogram waterfall — time × frequency heatmap scrolling left,
  color intensity = magnitude. Needs a 2D history buffer. This is the
  "pro audio" look.
- [ ] Particle system — dots spawn from bar tops proportional to magnitude,
  float upward with gravity/drag, fade out. Braille canvas. Feels alive.
- [ ] Flame/smoke — spectrum magnitudes feed the bottom row of a cellular
  automaton that rises and cools. Palette from album colors or classic
  fire (black → red → orange → yellow). ftui showcase has a fire effect
  to reference.
- [ ] Circular/radial spectrum — bars radiate outward from center point.
  Braille canvas with polar coordinate mapping. Visually striking.
- [ ] Investigate: waveform/oscilloscope (needs raw samples from daemon),
  Lissajous (needs stereo channels), 3D wireframe reactive shapes
  (showcase has this), matrix rain (density follows music)

### 4.5.8 Navigation

- [ ] `/` or `Ctrl+K` invokes search overlay from any view
- [ ] `d` invokes device picker overlay from any view
- [ ] `q` toggles queue panel from any view
- [ ] Number keys or shortcuts for direct navigation where applicable
- [ ] `g`/`G` for top/bottom of lists
- [ ] `h`/`l` or Backspace for back/forward in library drill-down
- [ ] `Esc` closes any overlay, returns to previous state
- [ ] Context-sensitive help updates when overlays are active

### 4.5.9 Verify

- [ ] Close your eyes, open them, and it looks like a music player — not
  a TUI, not a terminal app, a music player
- [ ] Album art is large, recognizable, and sets the visual mood
- [ ] Color-from-art tinting is visible and makes each album feel different
- [ ] Track tables are scannable — eye finds track name first, then artist,
  then duration, without reading the whole line
- [ ] Search overlay appears and disappears in <1 frame, focused and ready
- [ ] Overlays dim the background and feel layered, not pasted on
- [ ] Toasts confirm every action without being annoying
- [ ] Visualizations react to music in a way that's satisfying to watch
  for extended periods (not just a demo)
- [ ] At least 3 visualization modes ship (spectrum bars + 2 others)
- [ ] The app feels like ONE thing, not a collection of screens
- [ ] Terminal resize adapts smoothly — no broken layouts
- [ ] 1000+ track library scrolls instantly
- [ ] Someone who uses Spotify desktop could sit down and navigate within
  30 seconds without reading docs
- [ ] At least 3 built-in themes ship and all look intentional (not just
  recolored — each has its own mood)
- [ ] Custom TOML theme loads and renders correctly
- [ ] Theme switching is instant — no flicker, no restart
- [ ] Album-art tinting is subtle but noticeable when switching tracks
- [ ] High-contrast theme is genuinely usable for accessibility

## Phase 5: Live with it

Polish, configuration, and reliability for daily use.

### 5.1 Configuration

- [ ] Parse `$XDG_CONFIG_HOME/sp/config.toml`
- [ ] Daemon settings — auto_start
- [ ] Playback settings — backend, bitrate, volume, device name, gapless
- [ ] UI settings — screen mode, height, vim keys

### 5.2 systemd integration

- [ ] Unit file for `sp daemon start`
- [ ] Install instructions

### 5.3 Caching

- [ ] Library data cached in daemon
- [ ] Cache invalidation on interval or explicit refresh
- [ ] Search results always fresh (no cache)

### 5.4 Reliability

- [ ] TUI reconnects if daemon restarts
- [ ] Daemon handles client disconnects gracefully
- [ ] Error messages for auth failures, network issues, no audio device

### 5.5 Polish

- [ ] Layout tweaks
- [ ] Edge cases — empty library, no internet, expired tokens
- [ ] Startup time optimization

## Investigate

- [ ] Spotify DJ playlists send a context with no tracks (`context didn't have any tracks`), causing `Invalid state` errors from librespot's `context_resolver`. Playback still works (the individual track loads fine), but the queue/context is unavailable. May need special handling for DJ and other non-standard contexts.
