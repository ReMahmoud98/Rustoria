//! Frame-aware work budgeting for the mobile terrain pipeline.
//!
//! The controller consumes observed GL-thread frame intervals and the
//! display's current vsync interval (not GPU timer queries). It reduces
//! background work after missed-vsync signals and CPU memory pressure.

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
        mesh_uploads: 0,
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
    smoothed_frame_ns: u64,
    target_frame_ns: u64,
    overloaded_frames: u8,
    stable_frames: u8,
}

impl FrameBudgetController {
    pub fn update(
        &mut self,
        frame_interval_ns: u64,
        target_frame_ns: u64,
        memory_pressure: bool,
    ) -> FrameWorkBudget {
        if memory_pressure {
            // Do not carry pre-pressure stability streaks across a period in
            // which background work was deliberately throttled.
            self.overloaded_frames = 0;
            self.stable_frames = 0;
            return FrameWorkBudget::CONSERVATIVE;
        }
        if !(4_000_000..=250_000_000).contains(&frame_interval_ns)
            || !(4_000_000..=100_000_000).contains(&target_frame_ns)
        {
            return FrameWorkBudget::BALANCED;
        }

        // A substantial display-cadence change (for example 60 Hz to
        // 90/120 Hz) invalidates the old smoothing baseline. Reset only when
        // the target changes by more than 20%, so tiny timing jitter does not
        // cause the scheduler to oscillate.
        if self.target_frame_ns != 0
            && self.target_frame_ns.abs_diff(target_frame_ns) > self.target_frame_ns / 5
        {
            self.smoothed_frame_ns = 0;
            self.overloaded_frames = 0;
            self.stable_frames = 0;
        }
        self.target_frame_ns = target_frame_ns;

        self.smoothed_frame_ns = if self.smoothed_frame_ns == 0 {
            frame_interval_ns
        } else {
            (self.smoothed_frame_ns.saturating_mul(3) + frame_interval_ns) / 4
        };

        let overloaded = frame_interval_ns > target_frame_ns.saturating_mul(13) / 10
            || self.smoothed_frame_ns > target_frame_ns.saturating_mul(12) / 10;
        if overloaded {
            self.overloaded_frames = self.overloaded_frames.saturating_add(1);
            self.stable_frames = 0;
        } else if frame_interval_ns <= target_frame_ns.saturating_mul(11) / 10
            && self.smoothed_frame_ns <= target_frame_ns.saturating_mul(11) / 10
        {
            self.stable_frames = self.stable_frames.saturating_add(1);
            self.overloaded_frames = 0;
        } else {
            self.stable_frames = 0;
            self.overloaded_frames = 0;
        }

        if self.overloaded_frames >= 2 {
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

    const SIXTY_HZ: u64 = 16_666_667;
    const ONE_TWENTY_HZ: u64 = 8_333_333;

    #[test]
    fn ramps_up_only_after_sustained_stable_frames() {
        let mut controller = FrameBudgetController::default();
        for _ in 0..7 {
            assert_eq!(
                controller.update(SIXTY_HZ, SIXTY_HZ, false),
                FrameWorkBudget::BALANCED
            );
        }
        assert_eq!(
            controller.update(SIXTY_HZ, SIXTY_HZ, false),
            FrameWorkBudget::NORMAL
        );
    }

    #[test]
    fn backs_off_after_repeated_missed_vsync_intervals() {
        let mut controller = FrameBudgetController::default();
        for _ in 0..8 {
            controller.update(SIXTY_HZ, SIXTY_HZ, false);
        }
        assert_eq!(
            controller.update(SIXTY_HZ * 2, SIXTY_HZ, false),
            FrameWorkBudget::BALANCED
        );
        assert_eq!(
            controller.update(SIXTY_HZ * 2, SIXTY_HZ, false),
            FrameWorkBudget::CONSERVATIVE
        );
    }

    #[test]
    fn memory_pressure_immediately_limits_background_work() {
        let mut controller = FrameBudgetController::default();
        assert_eq!(
            controller.update(SIXTY_HZ, SIXTY_HZ, true),
            FrameWorkBudget::CONSERVATIVE
        );
    }

    #[test]
    fn memory_pressure_resets_stability_hysteresis() {
        let mut controller = FrameBudgetController::default();
        for _ in 0..7 {
            controller.update(SIXTY_HZ, SIXTY_HZ, false);
        }
        assert_eq!(
            controller.update(SIXTY_HZ, SIXTY_HZ, true),
            FrameWorkBudget::CONSERVATIVE
        );
        for _ in 0..7 {
            assert_eq!(
                controller.update(SIXTY_HZ, SIXTY_HZ, false),
                FrameWorkBudget::BALANCED
            );
        }
        assert_eq!(
            controller.update(SIXTY_HZ, SIXTY_HZ, false),
            FrameWorkBudget::NORMAL
        );
    }

    #[test]
    fn adapts_to_a_display_refresh_rate_change() {
        let mut controller = FrameBudgetController::default();
        for _ in 0..8 {
            controller.update(ONE_TWENTY_HZ, ONE_TWENTY_HZ, false);
        }
        assert_eq!(
            controller.update(ONE_TWENTY_HZ, ONE_TWENTY_HZ, false),
            FrameWorkBudget::NORMAL
        );

        // A new 60 Hz target is accepted without treating the longer cadence
        // as a permanent missed-frame condition.
        for _ in 0..12 {
            controller.update(SIXTY_HZ, SIXTY_HZ, false);
        }
        assert_eq!(
            controller.update(SIXTY_HZ, SIXTY_HZ, false),
            FrameWorkBudget::NORMAL
        );

        // Returning to 120 Hz also settles back to normal after smoothing.
        for _ in 0..16 {
            controller.update(ONE_TWENTY_HZ, ONE_TWENTY_HZ, false);
        }
        assert_eq!(
            controller.update(ONE_TWENTY_HZ, ONE_TWENTY_HZ, false),
            FrameWorkBudget::NORMAL
        );
    }
    #[test]
    fn abrupt_refresh_rate_switch_restarts_the_stability_window() {
        let mut controller = FrameBudgetController::default();
        for _ in 0..7 {
            assert_eq!(
                controller.update(SIXTY_HZ, SIXTY_HZ, false),
                FrameWorkBudget::BALANCED
            );
        }
        for _ in 0..5 {
            assert_eq!(
                controller.update(SIXTY_HZ, SIXTY_HZ, false),
                FrameWorkBudget::NORMAL
            );
        }

        // A 120 Hz display has a shorter target interval. The first sample
        // must not be judged against a stale 60 Hz smoothing baseline.
        for _ in 0..7 {
            assert_eq!(
                controller.update(ONE_TWENTY_HZ, ONE_TWENTY_HZ, false),
                FrameWorkBudget::BALANCED
            );
        }
        assert_eq!(
            controller.update(ONE_TWENTY_HZ, ONE_TWENTY_HZ, false),
            FrameWorkBudget::NORMAL
        );
    }

    #[test]
    fn invalid_samples_do_not_corrupt_controller_state() {
        let mut controller = FrameBudgetController::default();
        assert_eq!(
            controller.update(0, SIXTY_HZ, false),
            FrameWorkBudget::BALANCED
        );
        for _ in 0..8 {
            controller.update(SIXTY_HZ, SIXTY_HZ, false);
        }
        assert_eq!(
            controller.update(SIXTY_HZ, SIXTY_HZ, false),
            FrameWorkBudget::NORMAL
        );
    }
}
