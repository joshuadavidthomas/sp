use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use sp_core::LibraryProvider;
use sp_core::MusicProvider;
use sp_core::PlaybackProvider;
use sp_protocol::Event;
use tokio::net::UnixListener;
use tokio::sync::broadcast;
use tokio::sync::watch;
use tokio::task::JoinSet;

use crate::ServerError;
use crate::clock;
use crate::clock::PlaybackClock;
use crate::connection;
use crate::pid::PidFile;

/// A Unix socket server that dispatches protocol requests to a music provider.
///
/// Create with [`Server::new`], which returns both the server and a
/// [`ServerHandle`] for pushing events and signaling shutdown. Then call
/// [`Server::run`] (typically in a spawned task) to start accepting
/// connections.
///
/// ```ignore
/// let (server, handle) = Server::new(provider, socket_path, pid_path);
/// tokio::spawn(async move { server.run().await });
///
/// handle.push_event(Event::StateChanged(Box::new(state)));
/// handle.shutdown();
/// ```
pub struct Server<P> {
    provider: Arc<P>,
    socket_path: PathBuf,
    pid_path: PathBuf,
    event_tx: broadcast::Sender<Event>,
    shutdown_rx: watch::Receiver<bool>,
}

/// Handle for controlling a running [`Server`].
///
/// Clone this freely — all clones share the same underlying channels.
#[derive(Clone)]
pub struct ServerHandle {
    event_tx: broadcast::Sender<Event>,
    shutdown_tx: Arc<watch::Sender<bool>>,
}

impl<P> Server<P>
where
    P: PlaybackProvider + MusicProvider + LibraryProvider + 'static,
{
    /// Create a new server and its control handle.
    ///
    /// The server does not start listening until [`run`](Self::run) is called.
    pub fn new(provider: P, socket_path: PathBuf, pid_path: PathBuf) -> (Self, ServerHandle) {
        let (event_tx, _) = broadcast::channel(64);
        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        let server = Self {
            provider: Arc::new(provider),
            socket_path,
            pid_path,
            event_tx: event_tx.clone(),
            shutdown_rx,
        };

        let handle = ServerHandle {
            event_tx,
            shutdown_tx: Arc::new(shutdown_tx),
        };

        (server, handle)
    }

    /// Run the server until shutdown is signaled.
    ///
    /// Creates a PID file, binds the Unix socket, and accepts client
    /// connections. Each connection is handled in a separate task.
    ///
    /// Returns when [`ServerHandle::shutdown`] is called or the shutdown
    /// channel is closed.
    ///
    /// # Errors
    ///
    /// Returns [`ServerError::AlreadyRunning`] if a daemon is already
    /// running, or [`ServerError::SocketBind`] / [`ServerError::PidFile`]
    /// if the socket or PID file cannot be created.
    pub async fn run(self) -> Result<(), ServerError> {
        let Self {
            provider,
            socket_path,
            pid_path,
            event_tx,
            shutdown_rx,
        } = self;

        let _pid_file = PidFile::create(pid_path)?;

        // Remove stale socket file from a previous run
        if socket_path.exists() {
            std::fs::remove_file(&socket_path).map_err(|source| ServerError::SocketBind {
                path: socket_path.clone(),
                source,
            })?;
        }

        let listener =
            UnixListener::bind(&socket_path).map_err(|source| ServerError::SocketBind {
                path: socket_path.clone(),
                source,
            })?;

        tracing::info!("listening on {}", socket_path.display());

        let clock = PlaybackClock::new();

        // Background task: periodically poll the real provider so the
        // clock corrects any drift (track advances, external clients, etc.).
        let reconcile_task = tokio::spawn(clock::reconcile(
            clock.clone(),
            Arc::clone(&provider),
            event_tx.clone(),
            Duration::from_secs(5),
            shutdown_rx.clone(),
        ));

        let mut main_shutdown_rx = shutdown_rx.clone();
        let mut connections = JoinSet::new();

        loop {
            tokio::select! {
                result = listener.accept() => {
                    match result {
                        Ok((stream, _addr)) => {
                            tracing::debug!("accepted connection");
                            let provider = Arc::clone(&provider);
                            let conn_event_tx = event_tx.clone();
                            let event_rx = event_tx.subscribe();
                            let conn_shutdown_rx = shutdown_rx.clone();
                            let conn_clock = clock.clone();

                            connections.spawn(async move {
                                connection::handle_connection(
                                    stream,
                                    provider,
                                    conn_event_tx,
                                    event_rx,
                                    conn_shutdown_rx,
                                    conn_clock,
                                )
                                .await;
                            });
                        }
                        Err(e) => {
                            tracing::warn!("failed to accept connection: {e}");
                        }
                    }
                }
                _ = main_shutdown_rx.changed() => {
                    tracing::info!("shutdown signal received");
                    break;
                }
                Some(result) = connections.join_next(), if !connections.is_empty() => {
                    if let Err(e) = result {
                        tracing::warn!("connection task panicked: {e}");
                    }
                }
            }
        }

        reconcile_task.abort();

        // Notify connected clients, then close the broadcast channel so
        // event forwarders in each connection see Closed and stop.
        let _ = event_tx.send(Event::Shutdown);
        drop(event_tx);

        // Wait for connections to close (with timeout)
        let drain = async { while connections.join_next().await.is_some() {} };
        let _ = tokio::time::timeout(Duration::from_secs(5), drain).await;

        // Clean up socket file; PID file is cleaned up by Drop on _pid_file
        let _ = std::fs::remove_file(&socket_path);

        tracing::info!("server stopped");
        Ok(())
    }
}

impl ServerHandle {
    /// Push an event to all connected clients.
    ///
    /// If no clients are connected, the event is silently dropped.
    pub fn push_event(&self, event: Event) {
        let _ = self.event_tx.send(event);
    }

    /// Clone the event broadcast sender.
    ///
    /// Background tasks that need to push events independently of the
    /// server (e.g., spectrum analysis) can use this sender directly.
    #[must_use]
    pub fn event_sender(&self) -> broadcast::Sender<Event> {
        self.event_tx.clone()
    }

    /// Signal the server to shut down gracefully.
    ///
    /// The server will push a [`Event::Shutdown`] to all clients, wait
    /// briefly for connections to close, then clean up the socket and
    /// PID files.
    pub fn shutdown(&self) {
        let _ = self.shutdown_tx.send(true);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sp_core::PlayState;
    use sp_core::PlaybackStatus;
    use sp_core::RepeatMode;
    use sp_core::ShuffleState;
    use sp_core::Volume;
    use sp_protocol::Event;
    use sp_protocol::Message;
    use sp_protocol::Request;
    use sp_protocol::Response;
    use sp_test::MockProvider;
    use tokio::io::AsyncBufReadExt;
    use tokio::io::AsyncWriteExt;
    use tokio::io::BufReader;
    use tokio::net::UnixStream;

    use super::*;

    async fn start_server(
        dir: &tempfile::TempDir,
    ) -> (
        PathBuf,
        ServerHandle,
        tokio::task::JoinHandle<Result<(), ServerError>>,
    ) {
        let socket_path = dir.path().join("test.sock");
        let pid_path = dir.path().join("test.pid");

        let (server, handle) = Server::new(MockProvider::new(), socket_path.clone(), pid_path);
        let server_task = tokio::spawn(async move { server.run().await });

        // Wait for socket to become available
        for _ in 0..50 {
            if socket_path.exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        (socket_path, handle, server_task)
    }

    async fn connect(
        socket_path: &PathBuf,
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
    async fn accepts_connection_and_responds_to_ping() {
        let dir = tempfile::tempdir().unwrap();
        let (socket_path, handle, server_task) = start_server(&dir).await;

        let (mut reader, mut writer) = connect(&socket_path).await;
        let resp = send_request(&mut reader, &mut writer, 1, Request::Ping).await;

        assert_eq!(
            resp,
            Message::Response {
                id: 1,
                response: Response::Pong,
            }
        );

        handle.shutdown();
        server_task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn multiple_concurrent_clients() {
        let dir = tempfile::tempdir().unwrap();
        let (socket_path, handle, server_task) = start_server(&dir).await;

        let (mut reader1, mut writer1) = connect(&socket_path).await;
        let (mut reader2, mut writer2) = connect(&socket_path).await;

        let resp1 = send_request(&mut reader1, &mut writer1, 1, Request::Ping).await;
        let resp2 = send_request(&mut reader2, &mut writer2, 2, Request::Ping).await;

        assert_eq!(
            resp1,
            Message::Response {
                id: 1,
                response: Response::Pong,
            }
        );
        assert_eq!(
            resp2,
            Message::Response {
                id: 2,
                response: Response::Pong,
            }
        );

        handle.shutdown();
        server_task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn dispatches_request_to_handler() {
        let dir = tempfile::tempdir().unwrap();
        let (socket_path, handle, server_task) = start_server(&dir).await;

        let (mut reader, mut writer) = connect(&socket_path).await;
        let resp = send_request(&mut reader, &mut writer, 1, Request::GetState).await;

        match resp {
            Message::Response {
                id: 1,
                response: Response::State(_),
            } => {}
            other => panic!("expected State response, got {other:?}"),
        }

        handle.shutdown();
        server_task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn events_pushed_to_all_clients() {
        let dir = tempfile::tempdir().unwrap();
        let (socket_path, handle, server_task) = start_server(&dir).await;

        let (mut reader1, mut writer1) = connect(&socket_path).await;
        let (mut reader2, mut writer2) = connect(&socket_path).await;

        // Verify connections are established by sending a ping
        send_request(&mut reader1, &mut writer1, 1, Request::Ping).await;
        send_request(&mut reader2, &mut writer2, 1, Request::Ping).await;

        // Push an event
        let state = PlayState {
            track: None,
            status: PlaybackStatus::Playing,
            progress: Duration::ZERO,
            shuffle: ShuffleState::Off,
            repeat: RepeatMode::Off,
            volume: Volume::new(50),
        };
        handle.push_event(Event::StateChanged(Box::new(state)));

        // Both clients should receive it
        let line1 = tokio::time::timeout(Duration::from_secs(2), reader1.next_line())
            .await
            .expect("timed out waiting for event on client 1")
            .unwrap()
            .unwrap();
        let line2 = tokio::time::timeout(Duration::from_secs(2), reader2.next_line())
            .await
            .expect("timed out waiting for event on client 2")
            .unwrap()
            .unwrap();

        let msg1 = Message::from_line(&line1).unwrap();
        let msg2 = Message::from_line(&line2).unwrap();

        assert!(matches!(
            msg1,
            Message::Event {
                event: Event::StateChanged(_)
            }
        ));
        assert!(matches!(
            msg2,
            Message::Event {
                event: Event::StateChanged(_)
            }
        ));

        handle.shutdown();
        server_task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn pid_file_created_on_start_removed_on_shutdown() {
        let dir = tempfile::tempdir().unwrap();
        let socket_path = dir.path().join("test.sock");
        let pid_path = dir.path().join("test.pid");

        let (server, handle) =
            Server::new(MockProvider::new(), socket_path.clone(), pid_path.clone());
        let server_task = tokio::spawn(async move { server.run().await });

        // Wait for startup
        for _ in 0..50 {
            if socket_path.exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        // PID file should exist with our PID
        assert!(pid_path.exists());
        let contents = std::fs::read_to_string(&pid_path).unwrap();
        assert_eq!(contents, std::process::id().to_string());

        handle.shutdown();
        server_task.await.unwrap().unwrap();

        // PID file and socket should be cleaned up
        assert!(!pid_path.exists());
        assert!(!socket_path.exists());
    }

    #[tokio::test]
    async fn shutdown_event_sent_to_clients() {
        let dir = tempfile::tempdir().unwrap();
        let (socket_path, handle, server_task) = start_server(&dir).await;

        let (mut reader, mut writer) = connect(&socket_path).await;

        // Establish connection
        send_request(&mut reader, &mut writer, 1, Request::Ping).await;

        // Trigger shutdown
        handle.shutdown();

        // Client should receive shutdown event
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

        server_task.await.unwrap().unwrap();
    }
}
