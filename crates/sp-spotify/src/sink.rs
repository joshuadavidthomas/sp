use std::sync::Arc;
use std::sync::Mutex;

use librespot::playback::audio_backend::Sink;
use librespot::playback::audio_backend::SinkResult;
use librespot::playback::convert::Converter;
use librespot::playback::decoder::AudioPacket;
use librespot::playback::mixer::VolumeGetter;
use sp_spectrum::RingBuffer;
use sp_spectrum::downmix_stereo_to_mono;

/// Minimum volume factor for compensation. Below this threshold,
/// samples are pushed as-is to avoid amplifying near-silence to
/// extreme values (and division by zero at volume 0).
const MIN_VOLUME_FOR_COMPENSATION: f64 = 0.01;

/// Audio sink wrapper that taps PCM samples for spectrum analysis.
///
/// Intercepts audio packets written to the underlying sink, extracts
/// and downmixes samples to mono, and pushes them into a shared ring
/// buffer. The inner sink receives every packet unchanged — audio
/// playback is unaffected.
///
/// When a [`VolumeGetter`] is provided, the sink divides samples by
/// the current volume attenuation factor before pushing to the ring
/// buffer. This recovers the original waveform amplitude so the
/// spectrum visualizer shows the frequency content of the music, not
/// the playback volume setting. At very low volumes (< 1%), samples
/// are pushed without compensation to avoid numerical instability.
pub struct AnalysisSink {
    inner: Box<dyn Sink>,
    ring: Arc<Mutex<RingBuffer>>,
    volume_getter: Option<Box<dyn VolumeGetter + Send>>,
}

impl AnalysisSink {
    /// Wrap an existing audio sink with spectrum analysis.
    ///
    /// Samples written through this sink are copied into `ring` (after
    /// stereo→mono downmix and volume compensation) then forwarded to
    /// `inner` unchanged.
    ///
    /// If `volume_getter` is `Some`, the samples pushed to the ring buffer
    /// are divided by the current volume to undo librespot's attenuation.
    pub fn new(
        inner: Box<dyn Sink>,
        ring: Arc<Mutex<RingBuffer>>,
        volume_getter: Option<Box<dyn VolumeGetter + Send>>,
    ) -> Self {
        Self {
            inner,
            ring,
            volume_getter,
        }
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
            let mut mono = downmix_stereo_to_mono(samples);

            // Undo volume attenuation so the spectrum shows the actual
            // frequency content of the music, not the volume level.
            if let Some(ref vg) = self.volume_getter {
                let volume = vg.attenuation_factor();
                if volume >= MIN_VOLUME_FOR_COMPENSATION {
                    let inv_volume = 1.0 / volume;
                    for sample in &mut mono {
                        *sample *= inv_volume;
                    }
                }
            }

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
        let sink = AnalysisSink::new(inner, Arc::clone(&ring), None);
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

    // Volume compensation tests

    use std::sync::atomic::AtomicU64;
    use std::sync::atomic::Ordering;

    use librespot::playback::mixer::VolumeGetter;

    /// Mock `VolumeGetter` backed by a shared atomic so tests can
    /// change the volume between writes.
    struct MockVolumeGetter(Arc<AtomicU64>);

    impl MockVolumeGetter {
        fn new(volume: f64) -> (Box<dyn VolumeGetter + Send>, Arc<AtomicU64>) {
            let atomic = Arc::new(AtomicU64::new(volume.to_bits()));
            let getter = Box::new(Self(Arc::clone(&atomic)));
            (getter, atomic)
        }
    }

    impl VolumeGetter for MockVolumeGetter {
        fn attenuation_factor(&self) -> f64 {
            f64::from_bits(self.0.load(Ordering::Relaxed))
        }
    }

    fn make_analysis_sink_with_volume(
        volume: f64,
    ) -> (AnalysisSink, Arc<Mutex<RingBuffer>>, Arc<AtomicU64>) {
        let mock_state = Arc::new(Mutex::new(MockState::default()));
        let ring = Arc::new(Mutex::new(RingBuffer::new(8192)));
        let inner = Box::new(MockSink::new(mock_state));
        let (volume_getter, volume_atomic) = MockVolumeGetter::new(volume);
        let sink = AnalysisSink::new(inner, Arc::clone(&ring), Some(volume_getter));
        (sink, ring, volume_atomic)
    }

    #[test]
    fn volume_compensation_recovers_original_amplitude() {
        let (mut sink, ring, _vol) = make_analysis_sink_with_volume(0.5);
        let mut converter = make_converter();

        // Stereo samples already attenuated by volume (0.5):
        // original was 1.0 per channel, now 0.5 per channel.
        let samples = vec![0.5, 0.5, 0.5, 0.5];
        let packet = AudioPacket::Samples(samples);
        sink.write(packet, &mut converter).unwrap();

        let ring = ring.lock().unwrap();
        let mut window = [0.0; 2];
        ring.read_window(&mut window);

        // After compensation (÷0.5), samples should be back to ~1.0
        for &v in &window {
            assert!(
                (v - 1.0).abs() < 0.001,
                "expected ~1.0 after volume compensation, got {v}"
            );
        }
    }

    #[test]
    fn volume_at_full_scale_passes_through() {
        let (mut sink, ring, _vol) = make_analysis_sink_with_volume(1.0);
        let mut converter = make_converter();

        let samples = vec![0.8, 0.8, 0.4, 0.4];
        let packet = AudioPacket::Samples(samples);
        sink.write(packet, &mut converter).unwrap();

        let ring = ring.lock().unwrap();
        let mut window = [0.0; 2];
        ring.read_window(&mut window);

        // At volume 1.0, no change (÷1.0 is identity)
        assert!((window[0] - 0.8).abs() < 0.001);
        assert!((window[1] - 0.4).abs() < 0.001);
    }

    #[test]
    fn very_low_volume_skips_compensation() {
        let (mut sink, ring, _vol) = make_analysis_sink_with_volume(0.005);
        let mut converter = make_converter();

        // At < 1% volume, compensation is skipped to avoid extreme amplification
        let samples = vec![0.005, 0.005, 0.005, 0.005];
        let packet = AudioPacket::Samples(samples);
        sink.write(packet, &mut converter).unwrap();

        let ring = ring.lock().unwrap();
        let mut window = [0.0; 2];
        ring.read_window(&mut window);

        // Samples pushed as-is (not divided by 0.005)
        for &v in &window {
            assert!(
                (v - 0.005).abs() < 0.001,
                "expected raw value ~0.005, got {v}"
            );
        }
    }

    #[test]
    fn zero_volume_skips_compensation() {
        let (mut sink, ring, _vol) = make_analysis_sink_with_volume(0.0);
        let mut converter = make_converter();

        let samples = vec![0.0, 0.0, 0.0, 0.0];
        let packet = AudioPacket::Samples(samples);
        sink.write(packet, &mut converter).unwrap();

        let ring = ring.lock().unwrap();
        let mut window = [0.0; 2];
        ring.read_window(&mut window);

        // No division by zero — samples pushed as-is
        for &v in &window {
            assert!(v.is_finite(), "expected finite value, got {v}");
        }
    }
}
