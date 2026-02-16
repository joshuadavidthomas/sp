use std::sync::mpsc;
use std::time::Duration;

use ftui::runtime::subscription::StopSignal;
use ftui::runtime::subscription::SubId;
use ftui::runtime::subscription::Subscription;
use sp_client::Client;
use sp_protocol::Event;

use crate::bridge::DaemonBridge;
use crate::msg::Msg;

/// Stable subscription ID for daemon event listening.
const DAEMON_EVENT_SUB_ID: SubId = 0xDA_E0;

/// Subscription that listens for daemon events over a persistent connection.
///
/// Creates its own [`Client`] connection on a background thread and
/// forwards [`Event::StateChanged`] and [`Event::Shutdown`] as
/// [`Msg`] variants. Automatically reconnects if the connection drops.
pub struct DaemonEventSub {
    bridge: DaemonBridge,
}

impl DaemonEventSub {
    /// Create a new daemon event subscription.
    pub fn new(bridge: DaemonBridge) -> Self {
        Self { bridge }
    }
}

impl Subscription<Msg> for DaemonEventSub {
    fn id(&self) -> SubId {
        DAEMON_EVENT_SUB_ID
    }

    fn run(&self, sender: mpsc::Sender<Msg>, stop: StopSignal) {
        // Connect to daemon, retrying on failure.
        let client = loop {
            if stop.is_stopped() {
                return;
            }
            match self
                .bridge
                .handle
                .block_on(Client::connect(&self.bridge.socket_path))
            {
                Ok(c) => break c,
                Err(e) => {
                    tracing::debug!("event subscription connect failed: {e}");
                    // Wait before retrying
                    if stop.wait_timeout(Duration::from_secs(2)) {
                        return;
                    }
                }
            }
        };

        let mut events = client.subscribe();

        // Poll for events with a timeout so we can check the stop signal.
        while !stop.is_stopped() {
            match self.bridge.handle.block_on(async {
                tokio::time::timeout(Duration::from_millis(200), events.recv()).await
            }) {
                Ok(Ok(Event::StateChanged(state))) => {
                    if sender.send(Msg::StateChanged(state)).is_err() {
                        break;
                    }
                }
                Ok(Ok(Event::SpectrumUpdate(data))) => {
                    if sender.send(Msg::SpectrumUpdate(data)).is_err() {
                        break;
                    }
                }
                Ok(Ok(Event::Shutdown)) => {
                    let _ = sender.send(Msg::DaemonShutdown);
                    break;
                }
                Ok(Err(_)) => {
                    // Broadcast channel closed (lagged or all senders dropped).
                    // This likely means the client disconnected.
                    tracing::debug!("event subscription channel closed, exiting");
                    let _ = sender.send(Msg::DaemonShutdown);
                    break;
                }
                Err(_) => {
                    // Timeout — loop back and check stop signal.
                }
            }
        }
    }
}
