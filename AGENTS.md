# Agent Guidelines

## Build/Test Commands

```bash
cargo check --workspace            # Type check all crates
cargo build -q                     # Build all crates
cargo test -q                      # Run all tests
cargo test -p crate_name           # Test specific crate
cargo +nightly fmt                 # Format code (requires nightly)
cargo +nightly fmt --check         # Check formatting
cargo clippy --workspace -- -D warnings  # Lint with clippy
```

**Before committing**, always run `cargo +nightly fmt`, `cargo clippy`, and `cargo check`.

## Code Style

- Imports: One per line, grouped (std/external/crate), vertical layout per `.rustfmt.toml`
- Errors: `thiserror` for libraries, `anyhow::Result` for binaries
- Module convention: `module.rs` + `module/` directory, not `module/mod.rs`

### Rust Skills

When working on Rust code, load relevant `rust-*` skills if available (e.g., `rust-idiomatic`, `rust-error-handling`, `rust-ownership`, `rust-async`, `rust-traits`, `rust-type-design`) to ground decisions in good practices from the start.

## Project Structure

```
sptui/
├── Cargo.toml              # Workspace root
├── rust-toolchain.toml
├── .rustfmt.toml
├── .editorconfig
├── crates/
│   ├── sp/                 # Binary — TUI client + CLI subcommands
│   ├── sp-daemon/          # Library — daemon runtime, wires providers together
│   ├── sp-tui/             # TUI layer — views, keybindings, layout
│   ├── sp-client/          # Client library — connects to daemon over Unix socket
│   ├── sp-server/          # Server library — socket listener, request dispatch
│   ├── sp-protocol/        # Shared protocol — messages, events, serialization
│   ├── sp-core/            # Shared types — track, album, artist, playlist models
│   ├── sp-spectrum/        # Audio analysis — FFT, frequency binning, ring buffer
│   └── sp-spotify/         # Spotify provider — librespot + rspotify, auth, playback
```

### Provider Boundary

All provider-specific code (Spotify, future Plex/Jellyfin/local) lives in its own crate. The generic crates (sp-core, sp-protocol, sp-client, sp-server, sp-tui, sp-daemon) never import provider crates directly. sp-core defines provider traits; provider crates implement them.

### Dependency Layers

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
  sp-tui       → sp-core, sp-client
  sp-daemon    → sp-core, sp-server, sp-spotify, sp-spectrum
  sp           → sp-core, sp-client, sp-tui, sp-daemon, sp-spotify
```

## Workspace and Crate Conventions

- All crates live in `crates/`, auto-discovered via `members = ["crates/*"]`
- All dependency versions go in `[workspace.dependencies]` in root `Cargo.toml`. Crates reference with `dep.workspace = true`. Never specify a version directly in a crate's `Cargo.toml`.
- Internal deps listed before third-party in each crate's `Cargo.toml`, separated by a blank line, both groups alphabetical
- `[lints] workspace = true` in every crate — lints are configured once in root `[workspace.lints]`
- Versioning: Only `sp` (the sole binary) carries a release version. All library crates use `version = "0.0.0"`.

## Version Control

This project uses **Jujutsu (jj)** — not raw Git. A `.jj/` directory is present (colocated with `.git/`).

- Use `jj` commands for all VCS operations
- Always use `-m` for messages — never open an editor
- Use change IDs (letters k–z), not commit IDs (hex)
- Quote revset expressions: `jj log -r 'mine() & ::@'`
- Run `jj st` after any mutation to verify
- Never use interactive commands (`jj split` without file paths, `jj squash -i`, `jj resolve`)

Workflow: **code → describe → new → repeat.**

```bash
# make changes
jj st
jj describe -m "feat: add user validation"
jj new
```
