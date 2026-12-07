//! Bounded frame-time telemetry for runtime diagnostics.
//!
//! This module measures elapsed frame intervals only. It deliberately does
//! not invent GPU timings; a graphics backend must report those separately.

use std::collections::VecDeque;

/// Rolling frame statistics, stored in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameMetrics {
    pub samples: usize,
    pub average_frame_ms: f32,
    /// Nearest-rank 50th percentile over the rolling sample window.
    pub p50_frame_ms: f32,
    /// Nearest-rank 95th percentile over the rolling sample window.
    pub p95_frame_ms: f32,
    /// Nearest-rank 99th percentile over the rolling sample window.
    pub p99_frame_ms: f32,
    pub worst_frame_ms: f32,
    pub estimated_fps: f32,
}

/// Fixed-size rolling window that avoids unbounded telemetry allocations.
#[derive(Clone, Debug)]
pub struct FrameTimeWindow {
    capacity: usize,
    samples: VecDeque<f32>,
    sum_ms: f64,
    worst_ms: f32,
}

impl FrameTimeWindow {
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.clamp(1, 240);
        Self {
            capacity,
            samples: VecDeque::with_capacity(capacity),
            sum_ms: 0.0,
            worst_ms: 0.0,
        }
    }

    /// Records a positive, finite frame duration. Invalid values are ignored.
    pub fn record(&mut self, frame_ms: f32) -> bool {
        if !frame_ms.is_finite() || frame_ms <= 0.0 {
            return false;
        }
        if self.samples.len() == self.capacity {
            if let Some(oldest) = self.samples.pop_front() {
                self.sum_ms -= f64::from(oldest);
                // The common path is O(1). Rescan only when the evicted
                // sample was the current maximum; this keeps frame recording
                // cheap without maintaining a second allocating data structure.
                if oldest >= self.worst_ms {
                    self.worst_ms = self.samples.iter().copied().fold(0.0, f32::max);
                }
            }
        }
        self.samples.push_back(frame_ms);
        self.sum_ms += f64::from(frame_ms);
        self.worst_ms = self.worst_ms.max(frame_ms);
        true
    }

    pub fn metrics(&self) -> FrameMetrics {
        let samples = self.samples.len();
        if samples == 0 {
            return FrameMetrics::default();
        }
        let average_frame_ms = (self.sum_ms / samples as f64) as f32;
        // The window is capped at 240 samples. Use a fixed stack buffer so
        // percentile reporting does not allocate on the render/telemetry path.
        let mut ordered = [0.0f32; 240];
        for (index, sample) in self.samples.iter().copied().enumerate() {
            ordered[index] = sample;
        }
        ordered[..samples].sort_unstable_by(f32::total_cmp);
        let p50_index = (samples * 50).div_ceil(100).saturating_sub(1);
        let p95_index = (samples * 95).div_ceil(100).saturating_sub(1);
        let p99_index = (samples * 99).div_ceil(100).saturating_sub(1);
        FrameMetrics {
            samples,
            average_frame_ms,
            p50_frame_ms: ordered[p50_index],
            p95_frame_ms: ordered[p95_index],
            p99_frame_ms: ordered[p99_index],
            worst_frame_ms: self.worst_ms,
            estimated_fps: 1000.0 / average_frame_ms,
        }
    }

    pub fn clear(&mut self) {
        self.samples.clear();
        self.sum_ms = 0.0;
        self.worst_ms = 0.0;
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

impl Default for FrameTimeWindow {
    fn default() -> Self {
        Self::new(60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_rolling_average_worst_and_estimated_fps() {
        let mut window = FrameTimeWindow::new(3);
        assert!(window.record(10.0));
        assert!(window.record(20.0));
        assert!(window.record(30.0));
        let metrics = window.metrics();
        assert_eq!(metrics.samples, 3);
        assert!((metrics.average_frame_ms - 20.0).abs() < 0.001);
        assert_eq!(metrics.worst_frame_ms, 30.0);
        assert!((metrics.estimated_fps - 50.0).abs() < 0.001);
    }

    #[test]
    fn drops_oldest_sample_and_recalculates_worst() {
        let mut window = FrameTimeWindow::new(2);
        window.record(50.0);
        window.record(10.0);
        window.record(20.0);
        let metrics = window.metrics();
        assert_eq!(metrics.samples, 2);
        assert_eq!(metrics.average_frame_ms, 15.0);
        assert_eq!(metrics.worst_frame_ms, 20.0);
    }

    #[test]
    fn computes_nearest_rank_percentiles_without_changing_average() {
        let mut window = FrameTimeWindow::new(5);
        for sample in [50.0, 10.0, 40.0, 20.0, 30.0] {
            window.record(sample);
        }
        let metrics = window.metrics();
        assert_eq!(metrics.average_frame_ms, 30.0);
        assert_eq!(metrics.p50_frame_ms, 30.0);
        assert_eq!(metrics.p95_frame_ms, 50.0);
        assert_eq!(metrics.p99_frame_ms, 50.0);
        assert_eq!(metrics.worst_frame_ms, 50.0);
    }

    #[test]
    fn recalculates_worst_when_one_of_duplicate_maxima_expires() {
        let mut window = FrameTimeWindow::new(2);
        window.record(40.0);
        window.record(40.0);
        window.record(12.0);
        assert_eq!(window.metrics().worst_frame_ms, 40.0);
        window.record(8.0);
        assert_eq!(window.metrics().worst_frame_ms, 12.0);
    }

    #[test]
    fn rejects_invalid_frame_durations() {
        let mut window = FrameTimeWindow::new(4);
        assert!(!window.record(0.0));
        assert!(!window.record(-1.0));
        assert!(!window.record(f32::NAN));
        assert!(!window.record(f32::INFINITY));
        assert_eq!(window.metrics(), FrameMetrics::default());
    }

    #[test]
    fn capacity_is_bounded_and_clear_resets_metrics() {
        let mut window = FrameTimeWindow::new(usize::MAX);
        assert_eq!(window.capacity(), 240);
        window.record(16.0);
        window.clear();
        assert_eq!(window.metrics(), FrameMetrics::default());
    }
}
