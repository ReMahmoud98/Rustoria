//! Frame-aware work budgeting for the mobile terrain pipeline.
//!
//! The controller consumes display-frame intervals (not GPU timer queries).
//! It reduces background work after missed-frame signals and when CPU payload
//! memory approaches the runtime budget, then restores throughput gradually.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameWorkBudget {
    pub generation_jobs: usize,
    pub mesh_jobs: usize,
    pub mesh_uploads: usize,
}

impl FrameWorkBudget {
    const CONSERVATIVE: Self = Self {
        generation_jobs: 0,
        mesh_jobs: 1,
        mesh_uploads: 1,
    };
    const BALANCED: Self = Self {
        generation_jobs: 1,
        mesh_jobs: 1,
        mesh_uploads: 1,
    };
    const NORMAL: Self = Self {
        generation_jobs: 2,
        mesh_jobs: 2,
        mesh_uploads: 2,
    };
}

/// Small state machine with hysteresis; it never allocates during updates.
#[derive(Clone, Debug, Default)]
pub struct FrameBudgetController {
    baseline_frame_ns: u64,
    smoothed_frame_ns: u64,
    overloaded_frames: u8,
    stable_frames: u8,
}

impl FrameBudgetController {
    pub fn update(
        &mut self,
        frame_interval_ns: u64,
        memory_pressure: bool,
    ) -> FrameWorkBudget {
        // Ignore impossible/noisy samples rather than letting them poison the
        // baseline. The range covers high-refresh phones through very slow frames.
        if !(4_000_000..=250_000_000).contains(&frame_interval_ns) {
            return if memory_pressure {
                FrameWorkBudget::CONSERVATIVE
            } else {
                FrameWorkBudget::BALANCED
            };
        }

        if self.baseline_frame_ns == 0 {
            self.baseline_frame_ns = frame_interval_ns;
            self.smoothed_frame_ns = frame_interval_ns;
        } else {
            // Allow the baseline to adapt downward to a higher refresh rate,
            // but never chase occasional slow frames upward.
            if frame_interval_ns < self.baseline_frame_ns.saturating_mul(9) / 10 {
                self.baseline_frame_ns =
                    (self.baseline_frame_ns.saturating_mul(7) + frame_interval_ns) / 8;
            }
            self.smoothed_frame_ns =
                (self.smoothed_frame_ns.saturating_mul(3) + frame_interval_ns) / 4;
        }

        let overloaded = frame_interval_ns > self.baseline_frame_ns.saturating_mul(13) / 10
            || self.smoothed_frame_ns > self.baseline_frame_ns.saturating_mul(12) / 10;
        if overloaded {
            self.overloaded_frames = self.overloaded_frames.saturating_add(1);
            self.stable_frames = 0;
        } else if frame_interval_ns <= self.baseline_frame_ns.saturating_mul(11) / 10 {
            self.stable_frames = self.stable_frames.saturating_add(1);
            self.overloaded_frames = 0;
        } else {
            self.stable_frames = 0;
            self.overloaded_frames = 0;
        }

        if memory_pressure || self.overloaded_frames >= 2 {
            FrameWorkBudget::CONSERVATIVE
        } else if self.stable_frames >= 8 {
            FrameWorkBudget::NORMAL
        } else {
            FrameWorkBudget::BALANCED
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramps_up_only_after_sustained_stable_frames() {
        let mut controller = FrameBudgetController::default();
        for _ in 0..7 {
            assert_eq!(
                controller.update(16_666_667, false),
                FrameWorkBudget::BALANCED
            );
        }
        assert_eq!(
            controller.update(16_666_667, false),
            FrameWorkBudget::NORMAL
        );
    }

    #[test]
    fn backs_off_after_repeated_slow_frames() {
        let mut controller = FrameBudgetController::default();
        for _ in 0..8 {
            controller.update(16_666_667, false);
        }
        assert_eq!(
            controller.update(33_333_334, false),
            FrameWorkBudget::BALANCED
        );
        assert_eq!(
            controller.update(33_333_334, false),
            FrameWorkBudget::CONSERVATIVE
        );
    }

    #[test]
    fn memory_pressure_immediately_limits_background_work() {
        let mut controller = FrameBudgetController::default();
        assert_eq!(
            controller.update(16_666_667, true),
            FrameWorkBudget::CONSERVATIVE
        );
    }

    #[test]
    fn invalid_samples_do_not_corrupt_the_baseline() {
        let mut controller = FrameBudgetController::default();
        assert_eq!(
            controller.update(0, false),
            FrameWorkBudget::BALANCED
        );
        for _ in 0..8 {
            controller.update(16_666_667, false);
        }
        assert_eq!(
            controller.update(16_666_667, false),
            FrameWorkBudget::NORMAL
        );
    }
}
