/// Fixed-capacity ring buffer for PCM audio samples.
///
/// Samples are pushed in bulk. When the buffer is full, new samples overwrite
/// the oldest. `read_window` always returns exactly the requested number of
/// samples, zero-padding if fewer have been written.
pub struct RingBuffer {
    buf: Vec<f64>,
    /// Next write position (wraps around).
    write_pos: usize,
    /// Total samples written (saturates at `usize::MAX`, but only
    /// `len.min(capacity)` matters for reads).
    len: usize,
}

impl RingBuffer {
    /// Create a ring buffer that holds `capacity` samples.
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is zero.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "RingBuffer capacity must be non-zero");
        Self {
            buf: vec![0.0; capacity],
            write_pos: 0,
            len: 0,
        }
    }

    /// Push a slice of samples into the buffer, overwriting the oldest if full.
    pub fn push(&mut self, samples: &[f64]) {
        let cap = self.buf.len();
        for &s in samples {
            self.buf[self.write_pos] = s;
            self.write_pos = (self.write_pos + 1) % cap;
        }
        self.len = self.len.saturating_add(samples.len());
    }

    /// Read the latest `dest.len()` samples into `dest`.
    ///
    /// If fewer than `dest.len()` samples have been written, the beginning
    /// of `dest` is zero-filled and the available samples are placed at the end.
    pub fn read_window(&self, dest: &mut [f64]) {
        let cap = self.buf.len();
        let available = self.len.min(cap);
        let want = dest.len();

        if available == 0 || want == 0 {
            dest.fill(0.0);
            return;
        }

        if want <= available {
            // Enough data — read the most recent `want` samples.
            // The most recent sample is at `write_pos - 1` (mod cap).
            // The oldest of the `want` samples is at `write_pos - want` (mod cap).
            let start = (self.write_pos + cap - want) % cap;
            if start + want <= cap {
                dest.copy_from_slice(&self.buf[start..start + want]);
            } else {
                let first = cap - start;
                dest[..first].copy_from_slice(&self.buf[start..]);
                dest[first..].copy_from_slice(&self.buf[..want - first]);
            }
        } else {
            // Not enough data — zero-pad the front.
            let pad = want - available;
            dest[..pad].fill(0.0);

            let start = (self.write_pos + cap - available) % cap;
            if start + available <= cap {
                dest[pad..].copy_from_slice(&self.buf[start..start + available]);
            } else {
                let first = cap - start;
                dest[pad..pad + first].copy_from_slice(&self.buf[start..]);
                dest[pad + first..].copy_from_slice(&self.buf[..available - first]);
            }
        }
    }

    /// Number of samples currently stored (at most `capacity`).
    #[must_use]
    pub fn available(&self) -> usize {
        self.len.min(self.buf.len())
    }

    /// Buffer capacity.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.buf.len()
    }

    /// Total number of samples ever written (saturates at `usize::MAX`).
    ///
    /// Useful for detecting whether new data has been pushed since the
    /// last read — compare the returned value across calls.
    #[must_use]
    pub fn total_written(&self) -> usize {
        self.len
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_buffer_is_empty() {
        let rb = RingBuffer::new(8);
        assert_eq!(rb.available(), 0);
        assert_eq!(rb.capacity(), 8);
    }

    #[test]
    fn push_and_read_exact_capacity() {
        let mut rb = RingBuffer::new(4);
        rb.push(&[1.0, 2.0, 3.0, 4.0]);
        let mut out = [0.0; 4];
        rb.read_window(&mut out);
        assert_eq!(out, [1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn push_more_than_capacity_returns_latest() {
        let mut rb = RingBuffer::new(4);
        rb.push(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        let mut out = [0.0; 4];
        rb.read_window(&mut out);
        assert_eq!(out, [3.0, 4.0, 5.0, 6.0]);
    }

    #[test]
    fn partial_fill_zero_pads_front() {
        let mut rb = RingBuffer::new(8);
        rb.push(&[1.0, 2.0, 3.0]);
        let mut out = [0.0; 8];
        rb.read_window(&mut out);
        assert_eq!(out, [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0]);
    }

    #[test]
    fn read_window_smaller_than_available() {
        let mut rb = RingBuffer::new(8);
        rb.push(&[1.0, 2.0, 3.0, 4.0, 5.0]);
        let mut out = [0.0; 3];
        rb.read_window(&mut out);
        assert_eq!(out, [3.0, 4.0, 5.0]);
    }

    #[test]
    fn multiple_pushes_accumulate() {
        let mut rb = RingBuffer::new(4);
        rb.push(&[1.0, 2.0]);
        rb.push(&[3.0, 4.0]);
        let mut out = [0.0; 4];
        rb.read_window(&mut out);
        assert_eq!(out, [1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn wraparound_multiple_pushes() {
        let mut rb = RingBuffer::new(4);
        rb.push(&[1.0, 2.0, 3.0]);
        rb.push(&[4.0, 5.0, 6.0]);
        let mut out = [0.0; 4];
        rb.read_window(&mut out);
        assert_eq!(out, [3.0, 4.0, 5.0, 6.0]);
    }

    #[test]
    fn empty_read_returns_zeros() {
        let rb = RingBuffer::new(4);
        let mut out = [0.0; 4];
        rb.read_window(&mut out);
        assert_eq!(out, [0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn zero_length_dest_is_noop() {
        let mut rb = RingBuffer::new(4);
        rb.push(&[1.0, 2.0]);
        let mut out: [f64; 0] = [];
        rb.read_window(&mut out);
    }

    #[test]
    #[should_panic(expected = "capacity must be non-zero")]
    fn zero_capacity_panics() {
        let _ = RingBuffer::new(0);
    }
}
