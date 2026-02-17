//! Spectrum visualizer state management — latency compensation and smoothing.
//!
//! The audio analysis pipeline produces spectrum data faster than the audio
//! backend delivers samples to the speakers. This module compensates for
//! that latency and interpolates displayed values for smooth animation.

use std::time::Duration;

use super::TuiApp;

/// Per-tick multiplier during quiet moments in active playback.
pub(super) const SPECTRUM_SILENCE_DECAY: f64 = 0.88;
/// Per-tick multiplier when playback is paused or stopped.
pub(super) const SPECTRUM_PAUSE_DECAY: f64 = 0.96;
/// Smoothing factor for spectrum decay (falling toward target).
pub(super) const SPECTRUM_DECAY: f64 = 0.12;
/// Delay before applying spectrum data to compensate for audio backend latency.
pub(super) const SPECTRUM_LATENCY_COMPENSATION: Duration = Duration::from_millis(45);

impl TuiApp {
    /// Drain pending spectrum updates whose latency compensation has expired.
    pub(super) fn drain_spectrum_pending(&mut self) {
        let now = std::time::Instant::now();
        let mut latest: Option<Vec<f32>> = None;

        while self
            .spectrum_pending
            .front()
            .is_some_and(|(ts, _)| now.duration_since(*ts) >= SPECTRUM_LATENCY_COMPENSATION)
        {
            let (_, bands) = self.spectrum_pending.pop_front().expect("just checked");
            latest = Some(bands);
        }

        if let Some(bands) = latest {
            self.apply_spectrum_update(&bands);
        }
    }

    /// Store new spectrum target values from a daemon `SpectrumUpdate`.
    pub(super) fn apply_spectrum_update(&mut self, bands: &[f32]) {
        for (target, &val) in self.spectrum_target.iter_mut().zip(bands.iter()) {
            *target = f64::from(val).clamp(0.0, 1.0);
        }
        if bands.len() < self.spectrum_target.len() {
            for target in &mut self.spectrum_target[bands.len()..] {
                *target = 0.0;
            }
        }
    }

    /// Interpolate displayed spectrum toward the target values.
    ///
    /// Uses **instant peak capture** for rising values and slow exponential
    /// decay for falling values.
    pub(super) fn smooth_spectrum(&mut self) {
        let playing = self
            .playback
            .as_ref()
            .is_some_and(|s| s.status.is_playing());
        if !playing {
            for t in &mut self.spectrum_target {
                *t = 0.0;
            }
        }

        let all_silent = self.spectrum_target.iter().all(|&v| v == 0.0);
        let decay_rate = if playing {
            SPECTRUM_SILENCE_DECAY
        } else {
            SPECTRUM_PAUSE_DECAY
        };

        for (current, &target) in self.spectrum.iter_mut().zip(self.spectrum_target.iter()) {
            if all_silent {
                *current *= decay_rate;
                if *current < 0.001 {
                    *current = 0.0;
                }
            } else if target > *current {
                *current = target;
            } else {
                *current += (target - *current) * SPECTRUM_DECAY;
            }
        }
    }
}
