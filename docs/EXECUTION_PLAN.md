

## Latest implementation note — bounded frame telemetry

The engine now exports `FrameTimeWindow` and `FrameMetrics` from `crates/engine/src/frame_metrics.rs`. The rolling window is bounded to 1–240 samples and reports average/worst frame interval plus estimated FPS. Invalid/non-positive values are ignored. This is CPU-observed frame interval telemetry supplied by the caller; it does not measure GPU execution time and is not yet wired to the Android render loop. Next: connect it to the real frame loop and diagnostics, then add GPU timing only through a supported backend extension.
