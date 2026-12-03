

## Latest telemetry implementation

- [x] Add bounded rolling frame-time telemetry in the engine (`FrameTimeWindow`), reporting sample count, average frame duration, worst frame duration, and estimated FPS.
- [x] Reject invalid frame durations and cap the rolling sample window at 240 entries.
- [ ] Wire telemetry into the actual Android gameplay render loop and surface it in diagnostics.
- [ ] Add backend-specific GPU timing only when supported by the selected graphics API; CPU frame intervals are not GPU timings.

The telemetry API is implemented and unit-tested, but it is not yet connected to the Android preview or a playable game loop. It does not constitute a device benchmark or an FPS improvement claim.
