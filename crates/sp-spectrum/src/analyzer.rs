use std::sync::Arc;

use realfft::RealFftPlanner;
use realfft::RealToComplex;
use realfft::num_complex::Complex;
use sp_core::SpectrumData;

/// FFT-based audio spectrum analyzer.
///
/// Accepts a window of mono PCM samples and produces logarithmically-spaced
/// frequency band magnitudes normalized to 0.0–1.0.
///
/// # Pipeline
///
/// 1. Apply Hann window (eliminates spectral leakage)
/// 2. Real FFT → complex frequency bins
/// 3. Magnitude: `sqrt(re² + im²)` per bin
/// 4. Log-frequency band grouping (octave-based, matches human hearing)
/// 5. dB scale + normalize to 0.0–1.0 with noise floor cutoff
pub struct SpectrumAnalyzer {
    fft: Arc<dyn RealToComplex<f64>>,
    window: Vec<f64>,
    /// Pre-allocated buffer for windowed input samples.
    input_buf: Vec<f64>,
    /// Pre-allocated buffer for FFT complex output.
    output_buf: Vec<Complex<f64>>,
    /// Pre-allocated FFT scratch space.
    scratch: Vec<Complex<f64>>,
    /// Band edge indices: `band_edges[i]..band_edges[i+1]` are the FFT bins
    /// contributing to band `i`.
    band_edges: Vec<usize>,
    bands: usize,
}

/// Noise floor in dB. Magnitudes below this are treated as silence.
const NOISE_FLOOR_DB: f64 = -80.0;

/// Dynamic range in dB above the noise floor, mapped to 0.0–1.0.
const DYNAMIC_RANGE_DB: f64 = 60.0;

impl SpectrumAnalyzer {
    /// Create a new analyzer.
    ///
    /// - `fft_size`: number of input samples per FFT (must be even, typically 2048)
    /// - `bands`: number of output frequency bands (typically 32)
    /// - `sample_rate`: audio sample rate in Hz (44100 for Spotify)
    ///
    /// # Panics
    ///
    /// Panics if `fft_size` is zero, odd, or if `bands` is zero.
    #[must_use]
    pub fn new(fft_size: usize, bands: usize, sample_rate: u32) -> Self {
        assert!(
            fft_size > 0 && fft_size.is_multiple_of(2),
            "fft_size must be even and non-zero"
        );
        assert!(bands > 0, "bands must be non-zero");

        let mut planner = RealFftPlanner::<f64>::new();
        let fft = planner.plan_fft_forward(fft_size);

        let output_len = fft_size / 2 + 1;
        let scratch_len = fft.get_scratch_len();

        let window = hann_window(fft_size);
        let band_edges = compute_band_edges(fft_size, bands, sample_rate);

        Self {
            fft,
            window,
            input_buf: vec![0.0; fft_size],
            output_buf: vec![Complex::default(); output_len],
            scratch: vec![Complex::default(); scratch_len],
            band_edges,
            bands,
        }
    }

    /// Analyze a window of mono PCM samples and return spectrum band magnitudes.
    ///
    /// `samples` must have exactly `fft_size` elements (the size passed to `new`).
    ///
    /// # Panics
    ///
    /// Panics if `samples.len() != fft_size`.
    pub fn analyze(&mut self, samples: &[f64]) -> SpectrumData {
        let fft_size = self.input_buf.len();
        assert_eq!(
            samples.len(),
            fft_size,
            "expected {} samples, got {}",
            fft_size,
            samples.len()
        );

        // Apply Hann window
        for (out, (&sample, &w)) in self
            .input_buf
            .iter_mut()
            .zip(samples.iter().zip(self.window.iter()))
        {
            *out = sample * w;
        }

        // Real FFT
        self.fft
            .process_with_scratch(&mut self.input_buf, &mut self.output_buf, &mut self.scratch)
            .expect("FFT buffer sizes are guaranteed correct by construction");

        // Compute magnitudes and group into bands
        let bands = self.group_into_bands();

        SpectrumData { bands }
    }

    /// The FFT size (number of input samples) this analyzer expects.
    #[must_use]
    pub fn fft_size(&self) -> usize {
        self.input_buf.len()
    }

    /// The number of output bands.
    #[must_use]
    pub fn band_count(&self) -> usize {
        self.bands
    }

    /// Group FFT magnitudes into logarithmic frequency bands, convert to dB,
    /// and normalize to 0.0–1.0.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "DSP arithmetic: FFT sizes fit in f64; f64→f32 truncation is intentional for band output"
    )]
    fn group_into_bands(&self) -> Vec<f32> {
        let mut bands = Vec::with_capacity(self.bands);
        let fft_size = self.input_buf.len();
        // Normalize magnitudes by FFT size / 2 so a full-scale sine → ~1.0
        let norm = 2.0 / fft_size as f64;

        for i in 0..self.bands {
            let lo = self.band_edges[i];
            let hi = self.band_edges[i + 1];

            let magnitude = if lo < hi {
                // Average magnitude across bins in this band, normalized
                let sum: f64 = self.output_buf[lo..hi]
                    .iter()
                    .map(|c| (c.re * c.re + c.im * c.im).sqrt() * norm)
                    .sum();
                sum / (hi - lo) as f64
            } else {
                0.0
            };

            // Convert to dB, clamp, and normalize
            let db = if magnitude > 0.0 {
                20.0 * magnitude.log10()
            } else {
                NOISE_FLOOR_DB
            };

            let normalized = ((db - NOISE_FLOOR_DB) / DYNAMIC_RANGE_DB).clamp(0.0, 1.0);
            bands.push(normalized as f32);
        }

        bands
    }
}

/// Compute a Hann window of the given size.
#[allow(
    clippy::cast_precision_loss,
    reason = "window indices and sizes are small enough for exact f64 representation"
)]
fn hann_window(size: usize) -> Vec<f64> {
    (0..size)
        .map(|i| {
            let phase = 2.0 * std::f64::consts::PI * i as f64 / size as f64;
            0.5 * (1.0 - phase.cos())
        })
        .collect()
}

/// Compute log-frequency band edge indices for grouping FFT bins.
///
/// Returns `bands + 1` indices into the FFT output array. Band `i` covers
/// bins `edges[i]..edges[i+1]`.
///
/// Frequencies are spaced logarithmically from ~20 Hz to Nyquist, giving
/// roughly octave-based resolution (more bass/mid detail, less treble detail —
/// matching human hearing).
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "DSP arithmetic: indices and band counts are small; freq/bin_hz is always positive"
)]
fn compute_band_edges(fft_size: usize, bands: usize, sample_rate: u32) -> Vec<usize> {
    let output_len = fft_size / 2 + 1;
    let nyquist = f64::from(sample_rate) / 2.0;
    let bin_hz = nyquist / (output_len - 1) as f64;

    // Frequency range: 60 Hz to 16 kHz.
    // Below 60 Hz there is little musical content and the FFT resolution
    // (~21 Hz/bin at 44.1 kHz / 2048) cannot distinguish individual bands.
    // Spotify streams carry negligible energy above 16 kHz.
    let f_min: f64 = 60.0;
    let f_max: f64 = 16000.0;
    let log_min = f_min.ln();
    let log_max = f_max.ln();

    let mut edges = Vec::with_capacity(bands + 1);
    for i in 0..=bands {
        let log_freq = log_min + (log_max - log_min) * i as f64 / bands as f64;
        let freq = log_freq.exp();
        let bin = (freq / bin_hz).round() as usize;
        edges.push(bin.min(output_len));
    }

    // Ensure every band gets at least one FFT bin. At the low end, multiple
    // log-spaced bands can map to the same bin because the FFT resolution is
    // coarser than the desired frequency spacing. Pushing edges forward by 1
    // gives each band a unique bin, which is the best the resolution allows.
    for i in 1..edges.len() {
        if edges[i] <= edges[i - 1] {
            edges[i] = edges[i - 1] + 1;
        }
    }

    edges
}

/// Downmix interleaved stereo samples to mono: `(L + R) / 2`.
///
/// The output length is `samples.len() / 2`. If `samples` has an odd length,
/// the last sample is ignored.
#[must_use]
pub fn downmix_stereo_to_mono(samples: &[f64]) -> Vec<f64> {
    samples
        .chunks_exact(2)
        .map(|pair| (pair[0] + pair[1]) * 0.5)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_RATE: u32 = 44100;
    const FFT_SIZE: usize = 2048;

    #[test]
    fn silence_produces_near_zero_bands() {
        let mut analyzer = SpectrumAnalyzer::new(FFT_SIZE, 32, SAMPLE_RATE);
        let silence = vec![0.0; FFT_SIZE];
        let result = analyzer.analyze(&silence);
        assert_eq!(result.bands.len(), 32);
        for &band in &result.bands {
            assert!(
                band < f32::EPSILON,
                "expected near-zero for silence, got {band}"
            );
        }
    }

    #[test]
    fn sine_wave_peaks_in_correct_band() {
        let mut analyzer = SpectrumAnalyzer::new(FFT_SIZE, 32, SAMPLE_RATE);

        // Generate 440 Hz sine wave
        let samples: Vec<f64> = (0..FFT_SIZE)
            .map(|i| {
                let t = i as f64 / f64::from(SAMPLE_RATE);
                (2.0 * std::f64::consts::PI * 440.0 * t).sin()
            })
            .collect();

        let result = analyzer.analyze(&samples);
        assert_eq!(result.bands.len(), 32);

        // Find the peak band
        let (peak_idx, peak_val) = result
            .bands
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap())
            .unwrap();

        // The peak should be well above zero
        assert!(
            *peak_val > 0.3,
            "peak band {peak_idx} should have significant energy, got {peak_val}"
        );

        // 440 Hz should land in a mid-range band (not the very first or last)
        assert!(
            peak_idx > 0 && peak_idx < 31,
            "440 Hz peak at band {peak_idx} seems wrong"
        );

        // Most bands (away from the peak) should be near zero.
        // Due to Hann window leakage, immediate neighbors may have energy,
        // but the majority should be very low.
        let mut sorted: Vec<f32> = result.bands.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = sorted[sorted.len() / 2];
        assert!(
            *peak_val > median + 0.2,
            "peak ({peak_val}) should be well above median ({median})"
        );
    }

    #[test]
    fn noise_distributes_across_bands() {
        let mut analyzer = SpectrumAnalyzer::new(FFT_SIZE, 32, SAMPLE_RATE);

        // Generate pseudo-random "noise" using a simple LCG
        let mut seed: u64 = 12345;
        let samples: Vec<f64> = (0..FFT_SIZE)
            .map(|_| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                // Map to -1.0..1.0
                (seed as f64 / u64::MAX as f64) * 2.0 - 1.0
            })
            .collect();

        let result = analyzer.analyze(&samples);
        assert_eq!(result.bands.len(), 32);

        // At least half the bands should have some energy
        let active_bands = result.bands.iter().filter(|&&b| b > 0.05).count();
        assert!(
            active_bands >= 16,
            "expected noise to activate many bands, only {active_bands}/32 active"
        );
    }

    #[test]
    fn band_count_configurable_16() {
        let mut analyzer = SpectrumAnalyzer::new(FFT_SIZE, 16, SAMPLE_RATE);
        let silence = vec![0.0; FFT_SIZE];
        let result = analyzer.analyze(&silence);
        assert_eq!(result.bands.len(), 16);
    }

    #[test]
    fn band_count_configurable_64() {
        let mut analyzer = SpectrumAnalyzer::new(FFT_SIZE, 64, SAMPLE_RATE);
        let silence = vec![0.0; FFT_SIZE];
        let result = analyzer.analyze(&silence);
        assert_eq!(result.bands.len(), 64);
    }

    #[test]
    fn fft_size_and_band_count_accessors() {
        let analyzer = SpectrumAnalyzer::new(1024, 16, SAMPLE_RATE);
        assert_eq!(analyzer.fft_size(), 1024);
        assert_eq!(analyzer.band_count(), 16);
    }

    #[test]
    fn downmix_stereo_pairs() {
        let stereo = vec![1.0, 0.0, 0.0, 1.0, 0.5, 0.5];
        let mono = downmix_stereo_to_mono(&stereo);
        assert_eq!(mono.len(), 3);
        assert!((mono[0] - 0.5).abs() < f64::EPSILON);
        assert!((mono[1] - 0.5).abs() < f64::EPSILON);
        assert!((mono[2] - 0.5).abs() < f64::EPSILON);
    }

    #[test]
    fn downmix_empty() {
        let mono = downmix_stereo_to_mono(&[]);
        assert!(mono.is_empty());
    }

    #[test]
    fn downmix_odd_length_ignores_last() {
        let stereo = vec![1.0, 0.0, 0.5];
        let mono = downmix_stereo_to_mono(&stereo);
        assert_eq!(mono.len(), 1);
        assert!((mono[0] - 0.5).abs() < f64::EPSILON);
    }

    #[test]
    #[should_panic(expected = "fft_size must be even")]
    fn odd_fft_size_panics() {
        let _ = SpectrumAnalyzer::new(2047, 32, SAMPLE_RATE);
    }

    #[test]
    #[should_panic(expected = "bands must be non-zero")]
    fn zero_bands_panics() {
        let _ = SpectrumAnalyzer::new(FFT_SIZE, 0, SAMPLE_RATE);
    }

    #[test]
    #[should_panic(expected = "expected 2048 samples")]
    fn wrong_sample_count_panics() {
        let mut analyzer = SpectrumAnalyzer::new(FFT_SIZE, 32, SAMPLE_RATE);
        analyzer.analyze(&[0.0; 1024]);
    }

    #[test]
    fn every_band_gets_at_least_one_bin() {
        let analyzer = SpectrumAnalyzer::new(FFT_SIZE, 32, SAMPLE_RATE);
        for i in 0..32 {
            let lo = analyzer.band_edges[i];
            let hi = analyzer.band_edges[i + 1];
            assert!(hi > lo, "band {i} has zero bins: edges [{lo}..{hi})");
        }
    }
}
