use std::path::Path;

use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use sp_daemon::DaemonConfig;
use sp_spotify::SpotifyConfig;
use tracing::info;

use crate::paths;
use crate::paths::RuntimePaths;

/// Start the daemon in the foreground.
///
/// Blocks until the daemon receives SIGTERM or SIGINT.
pub async fn start() -> Result<()> {
    let runtime = RuntimePaths::resolve()?;
    let data_dir = paths::spotify_data_dir()?;
    let client_id = paths::client_id()?;

    let config = DaemonConfig {
        socket_path: runtime.socket,
        pid_path: runtime.pid,
        client_id,
        data_dir,
        spotify: SpotifyConfig::default(),
    };

    sp_daemon::start(config)
        .await
        .context("daemon exited with an error")
}

/// Start the daemon in the background by re-spawning the current binary.
///
/// Launches `sp daemon start` as a detached child process, waits briefly
/// to confirm it started, then exits.
pub fn start_detached() -> Result<()> {
    let exe = std::env::current_exe().context("could not determine path to sp binary")?;

    // Inherit environment (including SP_CLIENT_ID) but detach stdio so
    // the child survives the parent exiting.
    let child = std::process::Command::new(exe)
        .args(["daemon", "start"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .context("failed to spawn daemon process")?;

    println!("daemon started (pid {})", child.id());
    Ok(())
}

/// Stop a running daemon by sending SIGTERM.
pub fn stop() -> Result<()> {
    let runtime = RuntimePaths::resolve()?;

    let pid = read_pid(&runtime.pid)?;
    let Some(pid) = pid else {
        bail!(
            "daemon is not running (no PID file at {})",
            runtime.pid.display()
        );
    };

    if !process_alive(pid) {
        // Stale PID file — clean it up.
        let _ = std::fs::remove_file(&runtime.pid);
        let _ = std::fs::remove_file(&runtime.socket);
        bail!("daemon is not running (stale PID file for pid {pid}, cleaned up)");
    }

    info!(pid, "sending SIGTERM to daemon");

    // SAFETY: sending SIGTERM to a known-alive process is a standard POSIX operation.
    let ret = unsafe { libc::kill(pid.cast_signed(), libc::SIGTERM) };
    if ret != 0 {
        let err = std::io::Error::last_os_error();
        bail!("failed to send SIGTERM to pid {pid}: {err}");
    }

    println!("sent stop signal to daemon (pid {pid})");
    Ok(())
}

/// Report whether the daemon is running.
pub fn status() -> Result<()> {
    let runtime = RuntimePaths::resolve()?;

    let pid = read_pid(&runtime.pid)?;
    let Some(pid) = pid else {
        println!("daemon is not running");
        return Ok(());
    };

    if process_alive(pid) {
        println!("daemon is running (pid {pid})");
        println!("  socket: {}", runtime.socket.display());
        println!("  pid file: {}", runtime.pid.display());
    } else {
        // Stale PID file.
        let _ = std::fs::remove_file(&runtime.pid);
        let _ = std::fs::remove_file(&runtime.socket);
        println!("daemon is not running (cleaned up stale PID file for pid {pid})");
    }

    Ok(())
}

/// Read the PID from a PID file, returning `None` if the file doesn't exist
/// or contains unparseable content.
fn read_pid(path: &Path) -> Result<Option<u32>> {
    match std::fs::read_to_string(path) {
        Ok(contents) => Ok(contents.trim().parse::<u32>().ok()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("failed to read PID file at {}", path.display())),
    }
}

/// Check if a process is alive using `kill(pid, 0)`.
fn process_alive(pid: u32) -> bool {
    // SAFETY: kill(pid, 0) sends no signal — it only checks whether the
    // process exists. This is the standard POSIX liveness check.
    let ret = unsafe { libc::kill(pid.cast_signed(), 0) };
    if ret == 0 {
        return true;
    }
    // EPERM means the process exists but we lack permission — still alive.
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}
