use std::path::Path;
use std::path::PathBuf;

use crate::ServerError;

/// Manages a PID file for the daemon process.
///
/// Creates the file on construction and removes it on drop.
/// Detects stale PID files from crashed previous instances.
pub(crate) struct PidFile {
    path: PathBuf,
}

impl PidFile {
    /// Create a new PID file at the given path.
    ///
    /// If a PID file already exists for a running process, returns
    /// [`ServerError::AlreadyRunning`]. Stale files from crashed
    /// instances are removed automatically.
    ///
    /// Uses synchronous I/O — appropriate for the small reads/writes
    /// involved in PID file management at startup.
    pub(crate) fn create(path: PathBuf) -> Result<Self, ServerError> {
        if let Some(pid) = Self::read_pid(&path)? {
            if Self::process_alive(pid) {
                return Err(ServerError::AlreadyRunning { pid });
            }
            std::fs::remove_file(&path).map_err(|source| ServerError::PidFile {
                path: path.clone(),
                source,
            })?;
        }

        let current_pid = std::process::id();
        std::fs::write(&path, current_pid.to_string()).map_err(|source| ServerError::PidFile {
            path: path.clone(),
            source,
        })?;

        Ok(Self { path })
    }

    fn read_pid(path: &Path) -> Result<Option<u32>, ServerError> {
        match std::fs::read_to_string(path) {
            Ok(contents) => {
                let pid = contents.trim().parse::<u32>().ok();
                if pid.is_none() && !contents.trim().is_empty() {
                    tracing::debug!(
                        path = %path.display(),
                        contents = contents.trim(),
                        "ignoring unparseable PID file",
                    );
                }
                Ok(pid)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(ServerError::PidFile {
                path: path.to_owned(),
                source,
            }),
        }
    }

    /// Check if a process is alive using `kill(pid, 0)`.
    ///
    /// POSIX-portable — works on Linux, macOS, and BSDs.
    /// Sending signal 0 performs permission checks without actually
    /// delivering a signal. Returns `true` if the process exists
    /// (even if owned by another user, since EPERM still means alive).
    fn process_alive(pid: u32) -> bool {
        // SAFETY: kill(pid, 0) sends no signal; it only checks
        // whether the process exists.
        let ret = unsafe { libc::kill(pid.cast_signed(), 0) };
        if ret == 0 {
            return true;
        }
        // EPERM means the process exists but we lack permission to
        // signal it — still alive.
        std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
}

impl Drop for PidFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_writes_current_pid() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.pid");

        let _pid_file = PidFile::create(path.clone()).unwrap();

        let contents = std::fs::read_to_string(&path).unwrap();
        assert_eq!(contents, std::process::id().to_string());
    }

    #[test]
    fn drop_removes_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.pid");

        let pid_file = PidFile::create(path.clone()).unwrap();
        assert!(path.exists());

        drop(pid_file);
        assert!(!path.exists());
    }

    #[test]
    fn create_replaces_stale_pid() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.pid");

        // Write a PID that almost certainly doesn't exist
        std::fs::write(&path, "4000000000").unwrap();

        let _pid_file = PidFile::create(path.clone()).unwrap();
        let contents = std::fs::read_to_string(&path).unwrap();
        assert_eq!(contents, std::process::id().to_string());
    }

    #[test]
    fn create_detects_running_process() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.pid");

        // Write our own PID — we are running
        std::fs::write(&path, std::process::id().to_string()).unwrap();

        let result = PidFile::create(path);
        assert!(matches!(result, Err(ServerError::AlreadyRunning { .. })));
    }

    #[test]
    fn create_succeeds_when_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.pid");

        assert!(!path.exists());
        let _pid_file = PidFile::create(path.clone()).unwrap();
        assert!(path.exists());
    }

    #[test]
    fn create_handles_unparseable_pid() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.pid");

        std::fs::write(&path, "not-a-number").unwrap();

        // Unparseable PID is treated as no PID (file overwritten)
        let _pid_file = PidFile::create(path.clone()).unwrap();
        let contents = std::fs::read_to_string(&path).unwrap();
        assert_eq!(contents, std::process::id().to_string());
    }
}
