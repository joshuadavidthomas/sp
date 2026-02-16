use std::sync::Arc;
use std::sync::Mutex;

use librespot::playback::audio_backend::Sink;
use librespot::playback::audio_backend::SinkResult;
use librespot::playback::convert::Converter;
use librespot::playback::decoder::AudioPacket;
use sp_spectrum::RingBuffer;
use sp_spectrum::downmix_stereo_to_mono;

/// Audio sink wrapper that taps PCM samples for spectrum analysis.
///
/// Intercepts audio packets written to the underlying sink, extracts
/// and downmixes samples to mono, and pushes them into a shared ring
/// buffer. The inner sink receives every packet unchanged — audio
/// playback is unaffected.
pub struct AnalysisSink {
    inner: Box<dyn Sink>,
    ring: Arc<Mutex<RingBuffer>>,
}

impl AnalysisSink {
    /// Wrap an existing audio sink with spectrum analysis.
    ///
    /// Samples written through this sink are copied into `ring` (after
    /// stereo→mono downmix) and then forwarded to `inner` unchanged.
    pub fn new(inner: Box<dyn Sink>, ring: Arc<Mutex<RingBuffer>>) -> Self {
        Self { inner, ring }
    }
}

impl Sink for AnalysisSink {
    fn start(&mut self) -> SinkResult<()> {
        self.inner.start()
    }

    fn stop(&mut self) -> SinkResult<()> {
        self.inner.stop()
    }

    fn write(&mut self, packet: AudioPacket, converter: &mut Converter) -> SinkResult<()> {
        if let Ok(samples) = packet.samples() {
            let mono = downmix_stereo_to_mono(samples);
            self.ring
                .lock()
                .expect("ring buffer lock poisoned")
                .push(&mono);
        }
        self.inner.write(packet, converter)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::Mutex;

    use librespot::playback::audio_backend::Sink;
    use librespot::playback::audio_backend::SinkResult;
    use librespot::playback::convert::Converter;
    use librespot::playback::decoder::AudioPacket;
    use sp_spectrum::RingBuffer;

    use super::AnalysisSink;

    /// Shared state for verifying calls to the inner mock sink.
    #[derive(Debug, Default)]
    struct MockState {
        started: bool,
        stopped: bool,
        writes: usize,
    }

    struct MockSink {
        state: Arc<Mutex<MockState>>,
    }

    impl MockSink {
        fn new(state: Arc<Mutex<MockState>>) -> Self {
            Self { state }
        }
    }

    impl Sink for MockSink {
        fn start(&mut self) -> SinkResult<()> {
            self.state.lock().unwrap().started = true;
            Ok(())
        }

        fn stop(&mut self) -> SinkResult<()> {
            self.state.lock().unwrap().stopped = true;
            Ok(())
        }

        fn write(&mut self, _packet: AudioPacket, _converter: &mut Converter) -> SinkResult<()> {
            self.state.lock().unwrap().writes += 1;
            Ok(())
        }
    }

    fn make_converter() -> Converter {
        Converter::new(None)
    }

    fn make_analysis_sink() -> (AnalysisSink, Arc<Mutex<MockState>>, Arc<Mutex<RingBuffer>>) {
        let mock_state = Arc::new(Mutex::new(MockState::default()));
        let ring = Arc::new(Mutex::new(RingBuffer::new(8192)));
        let inner = Box::new(MockSink::new(Arc::clone(&mock_state)));
        let sink = AnalysisSink::new(inner, Arc::clone(&ring));
        (sink, mock_state, ring)
    }

    #[test]
    fn write_forwards_to_inner_sink() {
        let (mut sink, mock_state, _ring) = make_analysis_sink();
        let mut converter = make_converter();

        // Interleaved stereo samples (L, R, L, R, ...)
        let samples = vec![0.5; 128];
        let packet = AudioPacket::Samples(samples);

        sink.write(packet, &mut converter).unwrap();

        let state = mock_state.lock().unwrap();
        assert_eq!(state.writes, 1);
    }

    #[test]
    fn write_pushes_mono_samples_to_ring_buffer() {
        let (mut sink, _mock_state, ring) = make_analysis_sink();
        let mut converter = make_converter();

        // 4 stereo sample pairs: (1.0, -1.0) → mono 0.0 each
        let samples = vec![1.0, -1.0, 0.5, 0.5, 0.0, 0.0, -0.5, 0.5];
        let packet = AudioPacket::Samples(samples);

        sink.write(packet, &mut converter).unwrap();

        let ring = ring.lock().unwrap();
        // 4 stereo pairs → 4 mono samples
        assert_eq!(ring.available(), 4);

        let mut window = [0.0; 4];
        ring.read_window(&mut window);
        // (1.0 + -1.0)/2 = 0.0, (0.5 + 0.5)/2 = 0.5, (0 + 0)/2 = 0.0, (-0.5 + 0.5)/2 = 0.0
        let expected = [0.0, 0.5, 0.0, 0.0];
        for (got, want) in window.iter().zip(expected.iter()) {
            assert!(
                (got - want).abs() < f64::EPSILON,
                "expected {want}, got {got}"
            );
        }
    }

    #[test]
    fn write_raw_packet_skips_ring_buffer() {
        let (mut sink, mock_state, ring) = make_analysis_sink();
        let mut converter = make_converter();

        let packet = AudioPacket::Raw(vec![0u8; 64]);

        sink.write(packet, &mut converter).unwrap();

        // Inner sink still receives the packet
        assert_eq!(mock_state.lock().unwrap().writes, 1);
        // Ring buffer is empty — raw packets have no decodable samples
        assert_eq!(ring.lock().unwrap().available(), 0);
    }

    #[test]
    fn start_delegates_to_inner_sink() {
        let (mut sink, mock_state, _ring) = make_analysis_sink();

        sink.start().unwrap();

        assert!(mock_state.lock().unwrap().started);
    }

    #[test]
    fn stop_delegates_to_inner_sink() {
        let (mut sink, mock_state, _ring) = make_analysis_sink();

        sink.stop().unwrap();

        assert!(mock_state.lock().unwrap().stopped);
    }

    #[test]
    fn multiple_writes_accumulate_in_ring_buffer() {
        let (mut sink, mock_state, ring) = make_analysis_sink();
        let mut converter = make_converter();

        // Write two batches of stereo samples
        let packet1 = AudioPacket::Samples(vec![1.0, 1.0, 2.0, 2.0]); // 2 stereo pairs
        let packet2 = AudioPacket::Samples(vec![3.0, 3.0, 4.0, 4.0]); // 2 stereo pairs

        sink.write(packet1, &mut converter).unwrap();
        sink.write(packet2, &mut converter).unwrap();

        assert_eq!(mock_state.lock().unwrap().writes, 2);

        let ring = ring.lock().unwrap();
        // 4 total mono samples
        assert_eq!(ring.available(), 4);

        let mut window = [0.0; 4];
        ring.read_window(&mut window);
        assert_eq!(window, [1.0, 2.0, 3.0, 4.0]);
    }
}
