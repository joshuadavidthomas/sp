use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex as StdMutex;

use sp_core::LibraryProvider;
use sp_core::MusicProvider;
use sp_core::PlaybackProvider;
use sp_server::Server;
use sp_spectrum::RingBuffer;
use sp_spotify::SpotifyAuth;
use sp_spotify::SpotifyProvider;

use crate::DaemonConfig;
use crate::DaemonError;
use crate::spectrum;

/// A daemon that runs a music provider behind a Unix socket server.
///
/// Generic over the provider type `P` so tests can supply a mock.
/// For production use, call [`start`] which creates a
/// [`SpotifyProvider`] from a [`DaemonConfig`].
///
/// # Examples
///
/// ```ignore
/// // Using the convenience function (production):
/// sp_daemon::start(config).await?;
///
/// // Using the generic Daemon (tests):
/// let daemon = Daemon::new(mock_provider, socket_path, pid_path);
/// daemon.run().await?;
/// ```
pub struct Daemon<P> {
    provider: P,
    socket_path: PathBuf,
    pid_path: PathBuf,
    ring_buffer: Option<Arc<StdMutex<RingBuffer>>>,
}

impl<P> Daemon<P>
where
    P: PlaybackProvider + MusicProvider + LibraryProvider + 'static,
{
    /// Create a new daemon.
    ///
    /// Nothing is started until [`run`](Self::run) or
    /// [`run_until`](Self::run_until) is called.
    ///
    /// To enable real-time spectrum analysis, chain
    /// [`with_ring_buffer`](Self::with_ring_buffer).
    #[must_use]
    pub fn new(provider: P, socket_path: PathBuf, pid_path: PathBuf) -> Self {
        Self {
            provider,
            socket_path,
            pid_path,
            ring_buffer: None,
        }
    }

    /// Attach a shared audio ring buffer for spectrum analysis.
    ///
    /// When set, the daemon spawns a background task that reads audio
    /// samples from the buffer, runs FFT analysis at ~30 Hz, and
    /// broadcasts [`SpectrumUpdate`](sp_protocol::Event::SpectrumUpdate)
    /// events to all connected clients.
    #[must_use]
    pub fn with_ring_buffer(mut self, ring: Arc<StdMutex<RingBuffer>>) -> Self {
        self.ring_buffer = Some(ring);
        self
    }

    /// Run the daemon until a shutdown signal (SIGTERM or SIGINT) is received.
    ///
    /// Creates the Unix socket server, installs OS signal handlers, and
    /// blocks until a signal triggers graceful shutdown.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::Server`] if the server fails to start
    /// (e.g., socket bind failure, daemon already running).
    pub async fn run(self) -> Result<(), DaemonError> {
        self.run_until(shutdown_signal()).await
    }

    /// Run the daemon until the given future completes.
    ///
    /// This is the testable core: any future can trigger shutdown.
    /// When `shutdown` completes, the server is gracefully shut down —
    /// a [`Shutdown`](sp_protocol::Event::Shutdown) event is pushed to
    /// all connected clients, connections are drained, and the socket
    /// and PID files are cleaned up.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::Server`] if the server fails to start.
    pub async fn run_until<F>(self, shutdown: F) -> Result<(), DaemonError>
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let (server, handle) = Server::new(self.provider, self.socket_path, self.pid_path);

        // Spawn spectrum analysis task if a ring buffer is available.
        let spectrum_task = self.ring_buffer.map(|ring| {
            let event_tx = handle.event_sender();
            tokio::spawn(spectrum::broadcast_loop(ring, event_tx))
        });

        let signal_handle = handle.clone();

        // Drop the original handle so its broadcast sender clone doesn't
        // keep the event channel open after the server shuts down. Only
        // the server, signal handler, and spectrum task should hold senders.
        drop(handle);

        tokio::spawn(async move {
            shutdown.await;
            tracing::info!("shutdown signal received, stopping server");
            signal_handle.shutdown();
        });

        let result = server.run().await.map_err(DaemonError::Server);

        if let Some(task) = spectrum_task {
            task.abort();
        }

        result
    }
}

/// Create and start a Spotify-backed daemon.
///
/// 1. Creates a [`SpotifyAuth`] and [`SpotifyProvider`] from the config.
/// 2. Connects to Spotify using cached credentials.
/// 3. Runs the server until SIGTERM or SIGINT.
///
/// # Errors
///
/// Returns [`DaemonError::Spotify`] if authentication or provider
/// startup fails, or [`DaemonError::Server`] if the server fails.
pub async fn start(config: DaemonConfig) -> Result<(), DaemonError> {
    let auth = SpotifyAuth::new(config.client_id, config.data_dir);
    let provider = SpotifyProvider::new(auth, config.spotify);

    tracing::info!("connecting to Spotify...");
    provider.start().await?;
    tracing::info!("connected to Spotify");

    let ring = provider.ring_buffer();

    Daemon::new(provider, config.socket_path, config.pid_path)
        .with_ring_buffer(ring)
        .run()
        .await
}

/// Wait for a SIGTERM or SIGINT signal.
async fn shutdown_signal() {
    use tokio::signal::unix::SignalKind;
    use tokio::signal::unix::signal;

    let mut sigterm = signal(SignalKind::terminate()).expect("failed to install SIGTERM handler");
    let mut sigint = signal(SignalKind::interrupt()).expect("failed to install SIGINT handler");

    tokio::select! {
        _ = sigterm.recv() => {
            tracing::info!("received SIGTERM");
        }
        _ = sigint.recv() => {
            tracing::info!("received SIGINT");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use sp_core::PlaybackStatus;
    use sp_core::RepeatMode;
    use sp_core::ShuffleState;
    use sp_core::Volume;
    use sp_protocol::Event;
    use sp_protocol::Message;
    use sp_protocol::Request;
    use sp_protocol::Response;
    use sp_protocol::ResponseError;
    use sp_test::MockProvider;
    use tokio::io::AsyncBufReadExt;
    use tokio::io::AsyncWriteExt;
    use tokio::io::BufReader;
    use tokio::net::UnixStream;
    use tokio::sync::oneshot;

    use super::*;

    async fn wait_for_socket(path: &std::path::Path) {
        for _ in 0..50 {
            if path.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("socket did not appear at {}", path.display());
    }

    async fn connect(
        socket_path: &std::path::Path,
    ) -> (
        tokio::io::Lines<BufReader<tokio::net::unix::OwnedReadHalf>>,
        tokio::net::unix::OwnedWriteHalf,
    ) {
        let stream = UnixStream::connect(socket_path).await.unwrap();
        let (read_half, write_half) = stream.into_split();
        let reader = BufReader::new(read_half).lines();
        (reader, write_half)
    }

    async fn send_request(
        reader: &mut tokio::io::Lines<BufReader<tokio::net::unix::OwnedReadHalf>>,
        writer: &mut tokio::net::unix::OwnedWriteHalf,
        id: u64,
        request: Request,
    ) -> Message {
        let msg = Message::Request { id, request };
        let line = msg.to_line().unwrap();
        writer.write_all(line.as_bytes()).await.unwrap();
        writer.flush().await.unwrap();

        let response_line = reader.next_line().await.unwrap().unwrap();
        Message::from_line(&response_line).unwrap()
    }

    #[tokio::test]
    async fn starts_and_shuts_down_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let socket_path = dir.path().join("test.sock");
        let pid_path = dir.path().join("test.pid");

        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let shutdown = async {
            let _ = shutdown_rx.await;
        };

        let daemon = Daemon::new(MockProvider::new(), socket_path.clone(), pid_path.clone());
        let daemon_task = tokio::spawn(async move { daemon.run_until(shutdown).await });

        wait_for_socket(&socket_path).await;

        // Verify daemon is running
        assert!(socket_path.exists());
        assert!(pid_path.exists());

        // Verify it responds to requests
        let (mut reader, mut writer) = connect(&socket_path).await;
        let resp = send_request(&mut reader, &mut writer, 1, Request::Ping).await;
        assert_eq!(
            resp,
            Message::Response {
                id: 1,
                response: Response::Pong,
            }
        );

        // Drop client so the server doesn't wait for connection drain
        drop(reader);
        drop(writer);

        // Trigger shutdown
        shutdown_tx.send(()).unwrap();

        let result = tokio::time::timeout(Duration::from_secs(5), daemon_task)
            .await
            .expect("daemon should shut down within 5s")
            .unwrap();
        result.unwrap();

        // Verify cleanup
        assert!(!socket_path.exists());
        assert!(!pid_path.exists());
    }

    #[tokio::test]
    async fn sigterm_triggers_graceful_shutdown() {
        let dir = tempfile::tempdir().unwrap();
        let socket_path = dir.path().join("test.sock");
        let pid_path = dir.path().join("test.pid");

        let daemon = Daemon::new(MockProvider::new(), socket_path.clone(), pid_path.clone());
        let daemon_task = tokio::spawn(async move { daemon.run().await });

        wait_for_socket(&socket_path).await;

        // Send SIGTERM to the current process. Tokio's signal handler
        // intercepts it and delivers to the stream in shutdown_signal().
        // SAFETY: raise sends a signal to the calling thread/process.
        unsafe {
            libc::raise(libc::SIGTERM);
        }

        let result = tokio::time::timeout(Duration::from_secs(5), daemon_task)
            .await
            .expect("daemon should shut down after SIGTERM")
            .unwrap();
        result.unwrap();

        assert!(!socket_path.exists());
        assert!(!pid_path.exists());
    }

    #[tokio::test]
    async fn shutdown_event_pushed_to_connected_clients() {
        let dir = tempfile::tempdir().unwrap();
        let socket_path = dir.path().join("test.sock");
        let pid_path = dir.path().join("test.pid");

        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let shutdown = async {
            let _ = shutdown_rx.await;
        };

        let daemon = Daemon::new(MockProvider::new(), socket_path.clone(), pid_path.clone());
        let daemon_task = tokio::spawn(async move { daemon.run_until(shutdown).await });

        wait_for_socket(&socket_path).await;

        // Connect a client and establish the connection
        let (mut reader, mut writer) = connect(&socket_path).await;
        send_request(&mut reader, &mut writer, 1, Request::Ping).await;

        // Trigger shutdown
        shutdown_tx.send(()).unwrap();

        // Client should receive the Shutdown event
        let line = tokio::time::timeout(Duration::from_secs(2), reader.next_line())
            .await
            .expect("timed out waiting for shutdown event")
            .unwrap()
            .unwrap();

        let msg = Message::from_line(&line).unwrap();
        assert_eq!(
            msg,
            Message::Event {
                event: Event::Shutdown,
            }
        );

        daemon_task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn dispatches_requests_through_provider() {
        let dir = tempfile::tempdir().unwrap();
        let socket_path = dir.path().join("test.sock");
        let pid_path = dir.path().join("test.pid");

        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let shutdown = async {
            let _ = shutdown_rx.await;
        };

        let daemon = Daemon::new(MockProvider::new(), socket_path.clone(), pid_path.clone());
        let daemon_task = tokio::spawn(async move { daemon.run_until(shutdown).await });

        wait_for_socket(&socket_path).await;

        let (mut reader, mut writer) = connect(&socket_path).await;

        // GetState should return the mock provider's default state
        let resp = send_request(&mut reader, &mut writer, 1, Request::GetState).await;
        match resp {
            Message::Response {
                id: 1,
                response: Response::State(state),
            } => {
                assert_eq!(state.status, PlaybackStatus::Paused);
                assert_eq!(state.volume, Volume::new(50));
                assert_eq!(state.shuffle, ShuffleState::Off);
                assert_eq!(state.repeat, RepeatMode::Off);
            }
            other => panic!("expected State response, got {other:?}"),
        }

        shutdown_tx.send(()).unwrap();
        daemon_task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn provider_error_propagated_to_client() {
        let dir = tempfile::tempdir().unwrap();
        let socket_path = dir.path().join("test.sock");
        let pid_path = dir.path().join("test.pid");

        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let shutdown = async {
            let _ = shutdown_rx.await;
        };

        // Use Arc so we can set_fail after the daemon has started
        let provider = Arc::new(MockProvider::new());
        let daemon = Daemon::new(Arc::clone(&provider), socket_path.clone(), pid_path.clone());
        let daemon_task = tokio::spawn(async move { daemon.run_until(shutdown).await });

        wait_for_socket(&socket_path).await;

        let (mut reader, mut writer) = connect(&socket_path).await;

        // Configure the provider to fail on the next call
        provider.set_fail("device went offline");

        let resp = send_request(&mut reader, &mut writer, 1, Request::Play).await;
        assert_eq!(
            resp,
            Message::Response {
                id: 1,
                response: Response::Error(ResponseError::PlaybackFailed {
                    reason: "device went offline".to_string(),
                }),
            }
        );

        // Provider should work again after the one-shot failure
        let resp = send_request(&mut reader, &mut writer, 2, Request::Play).await;
        assert_eq!(
            resp,
            Message::Response {
                id: 2,
                response: Response::Ok,
            }
        );

        shutdown_tx.send(()).unwrap();
        daemon_task.await.unwrap().unwrap();
    }
}
