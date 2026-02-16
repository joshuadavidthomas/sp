use std::sync::Arc;

use sp_core::LibraryProvider;
use sp_core::MusicProvider;
use sp_core::PlaybackProvider;
use sp_protocol::Event;
use sp_protocol::Message;
use tokio::io::AsyncBufReadExt;
use tokio::io::AsyncWriteExt;
use tokio::io::BufReader;
use tokio::io::BufWriter;
use tokio::net::UnixStream;
use tokio::sync::broadcast;
use tokio::sync::mpsc;
use tokio::sync::watch;

use crate::clock::PlaybackClock;
use crate::handler;

/// Handle a single client connection.
///
/// Reads NDJSON request messages, dispatches them to the provider via
/// [`handler::handle_request`], and writes response messages back.
/// Also forwards broadcast events to the client.
///
/// Returns when the client disconnects, an I/O error occurs, or the
/// shutdown signal is received.
pub(crate) async fn handle_connection<P>(
    stream: UnixStream,
    provider: Arc<P>,
    event_tx: broadcast::Sender<Event>,
    event_rx: broadcast::Receiver<Event>,
    mut shutdown_rx: watch::Receiver<bool>,
    clock: PlaybackClock,
) where
    P: PlaybackProvider + MusicProvider + LibraryProvider + 'static,
{
    let (read_half, write_half) = stream.into_split();

    // Outbound channel merges responses and events before writing to socket
    let (outbound_tx, outbound_rx) = mpsc::channel::<String>(64);

    // Inbound channel: reader task sends lines here (cancellation-safe)
    let (inbound_tx, mut inbound_rx) = mpsc::channel::<String>(64);

    // Reader task: reads lines from socket without cancellation concerns
    let reader_task = tokio::spawn(async move {
        let mut lines = BufReader::new(read_half).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if inbound_tx.send(line).await.is_err() {
                break;
            }
        }
    });

    // Writer task: drains outbound channel to socket
    let writer_task = tokio::spawn(writer_loop(write_half, outbound_rx));

    // Event forwarder: serializes broadcast events into the outbound channel
    let event_outbound_tx = outbound_tx.clone();
    let event_task = tokio::spawn(event_forwarder(event_rx, event_outbound_tx));

    // Dispatch loop: receives parsed lines, dispatches requests, sends responses
    loop {
        tokio::select! {
            line = inbound_rx.recv() => {
                match line {
                    Some(line) => dispatch_line(&line, &*provider, &outbound_tx, &clock, &event_tx).await,
                    None => break,
                }
            }
            _ = shutdown_rx.changed() => {
                break;
            }
        }
    }

    // Cleanup: stop reading, close the writer once all pending messages
    // (including Event::Shutdown) have been sent.
    reader_task.abort();
    drop(outbound_tx);
    let _ = tokio::join!(writer_task, event_task, reader_task);
}

async fn dispatch_line<P>(
    line: &str,
    provider: &P,
    outbound_tx: &mpsc::Sender<String>,
    clock: &PlaybackClock,
    event_tx: &broadcast::Sender<Event>,
) where
    P: PlaybackProvider + MusicProvider + LibraryProvider,
{
    match Message::from_line(line) {
        Ok(Message::Request { id, request }) => {
            let response = handler::handle_request(&request, provider, clock, event_tx).await;
            let msg = Message::Response { id, response };
            match msg.to_line() {
                Ok(line) => {
                    let _ = outbound_tx.send(line).await;
                }
                Err(e) => {
                    tracing::warn!("failed to serialize response: {e}");
                }
            }
        }
        Ok(_) => {
            tracing::debug!("ignoring non-request message from client");
        }
        Err(e) => {
            tracing::debug!("malformed message from client: {e}");
        }
    }
}

async fn writer_loop(
    write_half: tokio::net::unix::OwnedWriteHalf,
    mut outbound_rx: mpsc::Receiver<String>,
) {
    let mut writer = BufWriter::new(write_half);
    while let Some(line) = outbound_rx.recv().await {
        if writer.write_all(line.as_bytes()).await.is_err() {
            break;
        }
        if writer.flush().await.is_err() {
            break;
        }
    }
}

async fn event_forwarder(
    mut event_rx: broadcast::Receiver<Event>,
    outbound_tx: mpsc::Sender<String>,
) {
    loop {
        match event_rx.recv().await {
            Ok(event) => {
                let is_shutdown = matches!(event, Event::Shutdown);
                let msg = Message::Event { event };
                match msg.to_line() {
                    Ok(line) => {
                        if outbound_tx.send(line).await.is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        tracing::warn!("failed to serialize event: {e}");
                    }
                }
                // Shutdown is the last event — exit so the writer can
                // drain and close the socket.
                if is_shutdown {
                    break;
                }
            }
            Err(broadcast::error::RecvError::Lagged(n)) => {
                tracing::warn!("client lagged, skipped {n} events");
            }
            Err(broadcast::error::RecvError::Closed) => break,
        }
    }
}
