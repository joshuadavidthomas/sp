use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;

use sp_protocol::Event;
use sp_protocol::Message;
use sp_protocol::Request;
use sp_protocol::Response;
use tokio::io::AsyncBufReadExt;
use tokio::io::AsyncWriteExt;
use tokio::io::BufReader;
use tokio::net::UnixStream;
use tokio::sync::broadcast;
use tokio::sync::mpsc;
use tokio::sync::oneshot;

use crate::ClientError;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);
const EVENT_CHANNEL_CAPACITY: usize = 64;
const OUTBOUND_CHANNEL_CAPACITY: usize = 64;

type PendingMap = Arc<Mutex<HashMap<u64, oneshot::Sender<Response>>>>;

/// A client that connects to the daemon over a Unix socket.
///
/// Sends [`Request`]s and receives [`Response`]s. Subscribe to
/// [`Event`]s with [`subscribe`](Self::subscribe).
///
/// The client spawns background tasks for reading from and writing to
/// the socket. Drop the client to shut down the connection.
///
/// If the connection drops, call [`reconnect`](Self::reconnect) to
/// re-establish it. Existing event subscribers are preserved across
/// reconnections.
pub struct Client {
    socket_path: PathBuf,
    next_id: AtomicU64,
    outbound_tx: mpsc::Sender<String>,
    pending: PendingMap,
    event_tx: broadcast::Sender<Event>,
    timeout: Duration,
    reader_task: tokio::task::JoinHandle<()>,
    writer_task: tokio::task::JoinHandle<()>,
}

impl Client {
    /// Connect to the daemon at the given socket path.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::Connect`] if the socket cannot be reached.
    pub async fn connect(socket_path: impl Into<PathBuf>) -> Result<Self, ClientError> {
        let socket_path = socket_path.into();
        Self::connect_with_timeout(socket_path, DEFAULT_TIMEOUT).await
    }

    /// Connect to the daemon with a custom request timeout.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::Connect`] if the socket cannot be reached.
    pub async fn connect_with_timeout(
        socket_path: impl Into<PathBuf>,
        timeout: Duration,
    ) -> Result<Self, ClientError> {
        let socket_path = socket_path.into();
        let stream = connect_to_socket(&socket_path).await?;
        Ok(Self::from_stream(stream, socket_path, timeout))
    }

    fn from_stream(stream: UnixStream, socket_path: PathBuf, timeout: Duration) -> Self {
        let (read_half, write_half) = stream.into_split();

        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let (event_tx, _) = broadcast::channel(EVENT_CHANNEL_CAPACITY);
        let (outbound_tx, outbound_rx) = mpsc::channel::<String>(OUTBOUND_CHANNEL_CAPACITY);

        let reader_task = tokio::spawn(reader_loop(
            read_half,
            Arc::clone(&pending),
            event_tx.clone(),
        ));
        let writer_task = tokio::spawn(writer_loop(write_half, outbound_rx));

        Self {
            socket_path,
            next_id: AtomicU64::new(1),
            outbound_tx,
            pending,
            event_tx,
            timeout,
            reader_task,
            writer_task,
        }
    }

    /// Send a request and wait for the matching response.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::Timeout`] if the response does not arrive
    /// within the configured timeout, [`ClientError::Disconnected`] if
    /// the connection is broken, or [`ClientError::Server`] if the daemon
    /// returns an error response.
    ///
    /// # Panics
    ///
    /// Panics if the internal pending-requests mutex is poisoned.
    pub async fn request(&self, request: Request) -> Result<Response, ClientError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();

        // Register the pending response before sending so we never miss it
        self.pending.lock().unwrap().insert(id, tx);

        let msg = Message::Request { id, request };
        let line = match msg.to_line() {
            Ok(line) => line,
            Err(source) => {
                self.pending.lock().unwrap().remove(&id);
                return Err(ClientError::Serialize { source });
            }
        };

        if self.outbound_tx.send(line).await.is_err() {
            self.pending.lock().unwrap().remove(&id);
            return Err(ClientError::Disconnected);
        }

        let response = tokio::time::timeout(self.timeout, rx)
            .await
            .map_err(|_| ClientError::Timeout {
                timeout: self.timeout,
            })?
            .map_err(|_| ClientError::Disconnected)?;

        match response {
            Response::Error(e) => Err(ClientError::Server(e)),
            other => Ok(other),
        }
    }

    /// Subscribe to events from the daemon.
    ///
    /// Each subscriber receives all events independently. Slow
    /// subscribers may miss events if they fall behind.
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.event_tx.subscribe()
    }

    /// Check if the connection is still alive by sending a `Ping`.
    ///
    /// # Errors
    ///
    /// Returns an error if the ping fails or times out.
    pub async fn ping(&self) -> Result<(), ClientError> {
        let response = self.request(Request::Ping).await?;
        debug_assert_eq!(response, Response::Pong);
        Ok(())
    }

    /// Check whether the connection is still alive.
    ///
    /// Returns `false` once the reader task has exited (the socket
    /// was closed by the server or an I/O error occurred). This is a
    /// cheap, non-blocking check — it does not send any data.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        !self.reader_task.is_finished()
    }

    /// Reconnect to the daemon after a broken connection.
    ///
    /// Aborts the old reader/writer tasks, wakes any pending requests
    /// with [`ClientError::Disconnected`], and opens a fresh socket.
    /// Existing event subscribers (from [`subscribe`](Self::subscribe))
    /// are preserved.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::Connect`] if the socket cannot be reached.
    ///
    /// # Panics
    ///
    /// Panics if the internal pending-requests mutex is poisoned.
    pub async fn reconnect(&mut self) -> Result<(), ClientError> {
        // Tear down old connection
        self.reader_task.abort();
        self.writer_task.abort();

        // Wake all pending requests — they'll get Disconnected
        let old_pending = std::mem::take(&mut *self.pending.lock().unwrap());
        drop(old_pending);

        // Establish new connection
        let stream = connect_to_socket(&self.socket_path).await?;
        let (read_half, write_half) = stream.into_split();

        let (outbound_tx, outbound_rx) = mpsc::channel::<String>(OUTBOUND_CHANNEL_CAPACITY);

        self.reader_task = tokio::spawn(reader_loop(
            read_half,
            Arc::clone(&self.pending),
            self.event_tx.clone(),
        ));
        self.writer_task = tokio::spawn(writer_loop(write_half, outbound_rx));
        self.outbound_tx = outbound_tx;

        Ok(())
    }

    /// Return the socket path this client is connected to.
    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Return the configured request timeout.
    #[must_use]
    pub fn timeout(&self) -> Duration {
        self.timeout
    }
}

async fn connect_to_socket(socket_path: &Path) -> Result<UnixStream, ClientError> {
    UnixStream::connect(socket_path)
        .await
        .map_err(|source| ClientError::Connect {
            path: socket_path.to_path_buf(),
            source,
        })
}

async fn reader_loop(
    read_half: tokio::net::unix::OwnedReadHalf,
    pending: PendingMap,
    event_tx: broadcast::Sender<Event>,
) {
    let mut lines = BufReader::new(read_half).lines();

    while let Ok(Some(line)) = lines.next_line().await {
        match Message::from_line(&line) {
            Ok(Message::Response { id, response }) => {
                if let Some(tx) = pending.lock().unwrap().remove(&id) {
                    // Receiver may have been dropped (caller timed out)
                    let _ = tx.send(response);
                } else {
                    tracing::debug!(id, "received response for unknown request id");
                }
            }
            Ok(Message::Event { event }) => {
                let _ = event_tx.send(event);
            }
            Ok(Message::Request { .. }) => {
                tracing::debug!("ignoring request message from server");
            }
            Err(e) => {
                tracing::debug!("malformed message from server: {e}");
            }
        }
    }

    // Connection closed — wake all pending requests so they get
    // `Disconnected` instead of hanging until timeout.
    let pending = std::mem::take(&mut *pending.lock().unwrap());
    drop(pending);
}

async fn writer_loop(
    write_half: tokio::net::unix::OwnedWriteHalf,
    mut outbound_rx: mpsc::Receiver<String>,
) {
    let mut writer = tokio::io::BufWriter::new(write_half);
    while let Some(line) = outbound_rx.recv().await {
        if writer.write_all(line.as_bytes()).await.is_err() {
            break;
        }
        if writer.flush().await.is_err() {
            break;
        }
    }
}

/// Check whether a daemon is reachable at the given socket path.
///
/// Connects, sends a `Ping`, and returns `true` if the daemon responds
/// with `Pong` within 2 seconds.
pub async fn daemon_is_running(socket_path: impl AsRef<Path>) -> bool {
    let Ok(client) =
        Client::connect_with_timeout(socket_path.as_ref().to_path_buf(), Duration::from_secs(2))
            .await
    else {
        return false;
    };
    client.ping().await.is_ok()
}

#[cfg(test)]
mod tests {
    use sp_core::PlayState;
    use sp_core::PlaybackStatus;
    use sp_core::RepeatMode;
    use sp_core::ShuffleState;
    use sp_core::Volume;
    use sp_protocol::Event;
    use sp_protocol::Request;
    use sp_protocol::Response;
    use sp_protocol::ResponseError;
    use sp_server::Server;
    use sp_server::ServerHandle;
    use sp_test::MockProvider;

    use super::*;

    async fn start_server(
        dir: &tempfile::TempDir,
    ) -> (PathBuf, ServerHandle, tokio::task::JoinHandle<()>) {
        let socket_path = dir.path().join("test.sock");
        let pid_path = dir.path().join("test.pid");

        let (server, handle) = Server::new(MockProvider::new(), socket_path.clone(), pid_path);
        let server_task = tokio::spawn(async move {
            server.run().await.unwrap();
        });

        // Wait for socket to become available
        for _ in 0..50 {
            if socket_path.exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        (socket_path, handle, server_task)
    }

    #[tokio::test]
    async fn connects_and_pings() {
        let dir = tempfile::tempdir().unwrap();
        let (socket_path, handle, server_task) = start_server(&dir).await;

        let client = Client::connect(&socket_path).await.unwrap();
        client.ping().await.unwrap();

        handle.shutdown();
        server_task.await.unwrap();
    }

    #[tokio::test]
    async fn sends_request_and_receives_response() {
        let dir = tempfile::tempdir().unwrap();
        let (socket_path, handle, server_task) = start_server(&dir).await;

        let client = Client::connect(&socket_path).await.unwrap();
        let resp = client.request(Request::GetState).await.unwrap();

        match resp {
            Response::State(state) => {
                assert_eq!(state.volume, Volume::new(50));
                assert_eq!(state.status, PlaybackStatus::Paused);
            }
            other => panic!("expected State, got {other:?}"),
        }

        handle.shutdown();
        server_task.await.unwrap();
    }

    #[tokio::test]
    async fn multiple_sequential_requests() {
        let dir = tempfile::tempdir().unwrap();
        let (socket_path, handle, server_task) = start_server(&dir).await;

        let client = Client::connect(&socket_path).await.unwrap();

        let resp = client.request(Request::Play).await.unwrap();
        assert_eq!(resp, Response::Ok);

        let resp = client.request(Request::GetState).await.unwrap();
        match resp {
            Response::State(state) => {
                assert_eq!(state.status, PlaybackStatus::Playing);
            }
            other => panic!("expected State, got {other:?}"),
        }

        handle.shutdown();
        server_task.await.unwrap();
    }

    #[tokio::test]
    async fn receives_events() {
        let dir = tempfile::tempdir().unwrap();
        let (socket_path, handle, server_task) = start_server(&dir).await;

        let client = Client::connect(&socket_path).await.unwrap();
        let mut events = client.subscribe();

        // Establish connection
        client.ping().await.unwrap();

        let state = PlayState {
            track: None,
            status: PlaybackStatus::Playing,
            progress: Duration::ZERO,
            shuffle: ShuffleState::Off,
            repeat: RepeatMode::Off,
            volume: Volume::new(75),
        };
        handle.push_event(Event::StateChanged(Box::new(state)));

        let event = tokio::time::timeout(Duration::from_secs(2), events.recv())
            .await
            .expect("timed out waiting for event")
            .expect("event channel closed");

        assert!(matches!(event, Event::StateChanged(_)));

        handle.shutdown();
        server_task.await.unwrap();
    }

    #[tokio::test]
    async fn receives_shutdown_event() {
        let dir = tempfile::tempdir().unwrap();
        let (socket_path, handle, server_task) = start_server(&dir).await;

        let client = Client::connect(&socket_path).await.unwrap();
        let mut events = client.subscribe();

        // Establish connection
        client.ping().await.unwrap();

        handle.shutdown();

        let event = tokio::time::timeout(Duration::from_secs(2), events.recv())
            .await
            .expect("timed out waiting for shutdown event")
            .expect("event channel closed");

        assert_eq!(event, Event::Shutdown);

        server_task.await.unwrap();
    }

    #[test]
    fn server_error_converts_to_client_error() {
        let server_err = ResponseError::NotAuthenticated;
        let client_err = ClientError::from(server_err);
        assert!(matches!(
            client_err,
            ClientError::Server(ResponseError::NotAuthenticated)
        ));
    }

    #[tokio::test]
    async fn connect_to_missing_socket_fails() {
        let dir = tempfile::tempdir().unwrap();
        let socket_path = dir.path().join("nonexistent.sock");

        let err = Client::connect(&socket_path).await.err().unwrap();
        assert!(matches!(err, ClientError::Connect { .. }));
    }

    #[tokio::test]
    async fn timeout_produces_error() {
        // Use a very short timeout
        let dir = tempfile::tempdir().unwrap();
        let socket_path = dir.path().join("timeout.sock");

        // Create a socket listener that never responds
        let listener = tokio::net::UnixListener::bind(&socket_path).unwrap();
        let _accept_task = tokio::spawn(async move {
            // Accept the connection but never send a response
            let (stream, _) = listener.accept().await.unwrap();
            // Hold the stream open
            tokio::time::sleep(Duration::from_secs(30)).await;
            drop(stream);
        });

        let client = Client::connect_with_timeout(&socket_path, Duration::from_millis(50))
            .await
            .unwrap();

        let result = client.request(Request::Ping).await;
        assert!(matches!(result, Err(ClientError::Timeout { .. })));
    }

    #[tokio::test]
    async fn daemon_is_running_returns_true_for_active_server() {
        let dir = tempfile::tempdir().unwrap();
        let (socket_path, handle, server_task) = start_server(&dir).await;

        assert!(daemon_is_running(&socket_path).await);

        handle.shutdown();
        server_task.await.unwrap();
    }

    #[tokio::test]
    async fn daemon_is_running_returns_false_for_missing_socket() {
        let dir = tempfile::tempdir().unwrap();
        let socket_path = dir.path().join("missing.sock");

        assert!(!daemon_is_running(&socket_path).await);
    }

    /// Poll until the client detects the disconnect (or give up after 2s).
    async fn wait_for_disconnect(client: &Client) {
        for _ in 0..200 {
            if !client.is_connected() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("client did not detect disconnect within 2s");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn is_connected_reflects_state() {
        let dir = tempfile::tempdir().unwrap();
        let (socket_path, handle, server_task) = start_server(&dir).await;

        let client = Client::connect(&socket_path).await.unwrap();
        assert!(client.is_connected());

        handle.shutdown();
        server_task.await.unwrap();
        wait_for_disconnect(&client).await;

        assert!(!client.is_connected());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn reconnects_after_server_restart() {
        let dir = tempfile::tempdir().unwrap();
        let socket_path = dir.path().join("test.sock");
        let pid_path = dir.path().join("test.pid");

        // Start first server
        let (server, handle) =
            Server::new(MockProvider::new(), socket_path.clone(), pid_path.clone());
        let server_task = tokio::spawn(async move { server.run().await.unwrap() });
        for _ in 0..50 {
            if socket_path.exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        let mut client = Client::connect(&socket_path).await.unwrap();
        client.ping().await.unwrap();

        // Shut down first server
        handle.shutdown();
        server_task.await.unwrap();
        wait_for_disconnect(&client).await;

        assert!(!client.is_connected());

        // Start second server on same socket path
        let (server, handle) =
            Server::new(MockProvider::new(), socket_path.clone(), pid_path.clone());
        let server_task = tokio::spawn(async move { server.run().await.unwrap() });
        for _ in 0..50 {
            if socket_path.exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        // Reconnect
        client.reconnect().await.unwrap();
        assert!(client.is_connected());
        client.ping().await.unwrap();

        handle.shutdown();
        server_task.await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn event_subscribers_survive_reconnect() {
        let dir = tempfile::tempdir().unwrap();
        let socket_path = dir.path().join("test.sock");
        let pid_path = dir.path().join("test.pid");

        // Start first server
        let (server, handle) =
            Server::new(MockProvider::new(), socket_path.clone(), pid_path.clone());
        let server_task = tokio::spawn(async move { server.run().await.unwrap() });
        for _ in 0..50 {
            if socket_path.exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        let mut client = Client::connect(&socket_path).await.unwrap();
        let mut events = client.subscribe();
        client.ping().await.unwrap();

        // Shut down first server — subscriber may receive Shutdown event
        handle.shutdown();
        server_task.await.unwrap();
        wait_for_disconnect(&client).await;

        // Drain any events from the old connection (e.g. Shutdown)
        while events.try_recv().is_ok() {}

        // Start second server
        let (server, handle) =
            Server::new(MockProvider::new(), socket_path.clone(), pid_path.clone());
        let server_task = tokio::spawn(async move { server.run().await.unwrap() });
        for _ in 0..50 {
            if socket_path.exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        // Reconnect and push an event
        client.reconnect().await.unwrap();
        client.ping().await.unwrap();

        let state = PlayState {
            track: None,
            status: PlaybackStatus::Playing,
            progress: Duration::ZERO,
            shuffle: ShuffleState::Off,
            repeat: RepeatMode::Off,
            volume: Volume::new(42),
        };
        handle.push_event(Event::StateChanged(Box::new(state)));

        // The subscriber created before reconnect should still receive events
        let event = tokio::time::timeout(Duration::from_secs(2), events.recv())
            .await
            .expect("timed out waiting for event after reconnect")
            .expect("event channel closed");

        assert!(matches!(event, Event::StateChanged(_)));

        handle.shutdown();
        server_task.await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn reconnect_to_missing_socket_fails() {
        let dir = tempfile::tempdir().unwrap();
        let (socket_path, handle, server_task) = start_server(&dir).await;

        let mut client = Client::connect(&socket_path).await.unwrap();
        client.ping().await.unwrap();

        handle.shutdown();
        server_task.await.unwrap();

        // Socket is gone — reconnect should fail
        let err = client.reconnect().await.err().unwrap();
        assert!(matches!(err, ClientError::Connect { .. }));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn disconnected_after_server_shutdown() {
        let dir = tempfile::tempdir().unwrap();
        let (socket_path, handle, server_task) = start_server(&dir).await;

        let client = Client::connect(&socket_path).await.unwrap();
        client.ping().await.unwrap();

        handle.shutdown();
        server_task.await.unwrap();
        wait_for_disconnect(&client).await;

        let result = client.request(Request::Ping).await;
        assert!(
            result.is_err(),
            "expected error after server shutdown, got {result:?}"
        );
    }
}
