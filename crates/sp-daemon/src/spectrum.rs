use std::sync::Arc;
use std::sync::Mutex as StdMutex;
use std::time::Duration;

use sp_protocol::Event;
use sp_spectrum::RingBuffer;
use sp_spectrum::SpectrumAnalyzer;
use tokio::sync::broadcast;

const FFT_SIZE: usize = 2048;
const BANDS: usize = 32;
const SAMPLE_RATE: u32 = 44100;

/// Poll interval for spectrum analysis (~60 Hz, matches the TUI tick rate).
/// At 44100 Hz / 2048 FFT size each window covers ~46ms of audio, so 60 Hz
/// polls produce overlapping windows — that is fine and gives smoother
/// spectral evolution.
const POLL_INTERVAL: Duration = Duration::from_millis(16);

/// Run the spectrum analysis broadcast loop.
///
/// Reads audio samples from the shared ring buffer, runs FFT analysis,
/// and sends [`Event::SpectrumUpdate`] on the broadcast channel at ~60 Hz.
///
/// Skips analysis when the ring buffer has no new data (no audio playing).
///
/// This function runs forever — cancel it by aborting the spawned task.
pub(crate) async fn broadcast_loop(
    ring: Arc<StdMutex<RingBuffer>>,
    event_tx: broadcast::Sender<Event>,
) {
    let mut analyzer = SpectrumAnalyzer::new(FFT_SIZE, BANDS, SAMPLE_RATE);
    let mut samples = vec![0.0_f64; FFT_SIZE];
    let mut last_written: usize = 0;
    let mut interval = tokio::time::interval(POLL_INTERVAL);

    // The first tick completes immediately; subsequent ticks are spaced.
    interval.tick().await;

    loop {
        interval.tick().await;

        // Read latest samples if new data has been written.
        // Keep the lock as brief as possible — no FFT inside the lock.
        let written = {
            let ring = ring.lock().expect("ring buffer lock poisoned");
            let written = ring.total_written();
            if written != last_written {
                ring.read_window(&mut samples);
            }
            written
        };

        if written == last_written {
            continue;
        }
        last_written = written;

        let spectrum = analyzer.analyze(&samples);
        // If no receivers are connected, the event is silently dropped.
        let _ = event_tx.send(Event::SpectrumUpdate(spectrum));
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[allow(
        clippy::cast_precision_loss,
        reason = "test helper: sample indices are small enough for exact f64 representation"
    )]
    fn generate_sine(freq: f64, sample_rate: u32, count: usize) -> Vec<f64> {
        (0..count)
            .map(|i| {
                let t = i as f64 / f64::from(sample_rate);
                (2.0 * std::f64::consts::PI * freq * t).sin()
            })
            .collect()
    }

    #[tokio::test]
    async fn produces_events_when_ring_buffer_has_data() {
        let ring = Arc::new(StdMutex::new(RingBuffer::new(8192)));
        let (event_tx, mut event_rx) = broadcast::channel(64);

        // Push enough audio data for at least one FFT window.
        let sine = generate_sine(440.0, SAMPLE_RATE, FFT_SIZE * 2);
        ring.lock().unwrap().push(&sine);

        let task = tokio::spawn(broadcast_loop(Arc::clone(&ring), event_tx));

        let event = tokio::time::timeout(Duration::from_secs(2), event_rx.recv())
            .await
            .expect("timed out waiting for spectrum event")
            .expect("broadcast channel closed");

        match event {
            Event::SpectrumUpdate(data) => {
                assert_eq!(data.bands.len(), BANDS);
                assert!(
                    data.bands.iter().any(|&b| b > 0.0),
                    "expected some bands with energy from the sine wave"
                );
            }
            Event::StateChanged(_) | Event::Shutdown => {
                panic!("expected SpectrumUpdate, got {event:?}")
            }
        }

        task.abort();
    }

    #[tokio::test]
    async fn silent_when_ring_buffer_is_empty() {
        let ring = Arc::new(StdMutex::new(RingBuffer::new(8192)));
        let (event_tx, mut event_rx) = broadcast::channel(64);

        let task = tokio::spawn(broadcast_loop(Arc::clone(&ring), event_tx));

        // Wait several poll intervals — no events should arrive.
        let result = tokio::time::timeout(Duration::from_millis(200), event_rx.recv()).await;
        assert!(
            result.is_err(),
            "should not receive events when ring buffer is empty"
        );

        task.abort();
    }

    #[tokio::test]
    async fn shuts_down_on_task_abort() {
        let ring = Arc::new(StdMutex::new(RingBuffer::new(8192)));
        let (event_tx, _event_rx) = broadcast::channel(64);

        let task = tokio::spawn(broadcast_loop(ring, event_tx));
        task.abort();

        let result = tokio::time::timeout(Duration::from_secs(1), task).await;
        assert!(result.is_ok(), "task should complete promptly after abort");
    }
}
