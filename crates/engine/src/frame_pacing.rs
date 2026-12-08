//! Frame interval estimation for Android's Choreographer callback stream.
//!
//! The Android adapter supplies the observed vsync sequence and timestamps;
//! Rust owns the bounded estimation policy used by the game loop.

const MIN_TARGET_INTERVAL_NANOS: i64 = 4_000_000;
const MAX_TARGET_INTERVAL_NANOS: i64 = 100_000_000;
const MAX_FRAME_INTERVAL_NANOS: i64 = 250_000_000;

/// Estimates elapsed frame time without losing a long callback gap after a UI stall.
pub fn estimate_frame_interval(
    elapsed_vsyncs: i64,
    target_interval_nanos: i64,
    observed_vsync_gap_nanos: i64,
) -> i64 {
    if elapsed_vsyncs <= 0
        || !(MIN_TARGET_INTERVAL_NANOS..=MAX_TARGET_INTERVAL_NANOS)
            .contains(&target_interval_nanos)
    {
        return 0;
    }

    let maximum_intervals = MAX_FRAME_INTERVAL_NANOS / target_interval_nanos;
    let elapsed_vsync_interval = if elapsed_vsyncs >= maximum_intervals {
        MAX_FRAME_INTERVAL_NANOS
    } else {
        target_interval_nanos * elapsed_vsyncs
    };
    let observed_gap = observed_vsync_gap_nanos.clamp(0, MAX_FRAME_INTERVAL_NANOS);
    elapsed_vsync_interval.max(observed_gap)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIXTY_HZ_NANOS: i64 = 16_666_667;

    #[test]
    fn normal_frame_uses_display_cadence() {
        assert_eq!(
            estimate_frame_interval(1, SIXTY_HZ_NANOS, SIXTY_HZ_NANOS),
            SIXTY_HZ_NANOS
        );
    }

    #[test]
    fn coalesced_callback_preserves_long_ui_thread_stall() {
        assert_eq!(
            estimate_frame_interval(1, SIXTY_HZ_NANOS, 200_000_000),
            200_000_000
        );
    }

    #[test]
    fn delayed_gl_thread_accounts_for_every_elapsed_vsync() {
        assert_eq!(
            estimate_frame_interval(8, SIXTY_HZ_NANOS, SIXTY_HZ_NANOS),
            SIXTY_HZ_NANOS * 8
        );
    }

    #[test]
    fn elapsed_frame_estimate_is_capped_without_overflow() {
        assert_eq!(
            estimate_frame_interval(i64::MAX, SIXTY_HZ_NANOS, 0),
            MAX_FRAME_INTERVAL_NANOS
        );
    }

    #[test]
    fn invalid_targets_and_vsync_counts_do_not_produce_an_estimate() {
        assert_eq!(estimate_frame_interval(1, 0, 20_000_000), 0);
        assert_eq!(
            estimate_frame_interval(1, MAX_TARGET_INTERVAL_NANOS + 1, 20_000_000),
            0
        );
        assert_eq!(estimate_frame_interval(0, SIXTY_HZ_NANOS, 20_000_000), 0);
        assert_eq!(estimate_frame_interval(-1, SIXTY_HZ_NANOS, 20_000_000), 0);
    }
}
