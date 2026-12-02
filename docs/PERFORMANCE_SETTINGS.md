# Rustoria performance settings

## View distance

The view-distance control is a real world-streaming setting, measured in chunks.

- Supported initial range: 2–16 chunks.
- Default: 6 chunks.
- Changing the setting changes the radius passed to the chunk request planner.
- The visible request area grows approximately with the square of the radius. Doubling the radius can therefore request roughly four times as many visible chunks before budget and camera-frustum limits.
- The resident chunk budget is a separate hard cap. If it is too low, it can limit how much of the selected view area is resident.
- The prefetch margin is separate from visible distance and should remain small on low-memory devices.

## Expected performance trade-offs

| Setting | Expected effect |
|---|---|
| Lower view distance | Less terrain generation, fewer resident chunks, lower mesh memory and usually less GPU work |
| Higher view distance | More terrain visible at once, but higher CPU, RAM and GPU cost |
| Lower prefetch margin | Less background generation and memory use, but nearby terrain may appear later |
| Higher resident chunk budget | Fewer reloads while moving, at the cost of more RAM |
| More generation jobs | Faster terrain preparation when CPU headroom exists, but more contention and heat |
| Fewer generation jobs | Lower CPU pressure, but slower chunk preparation |

These are directional expectations, not measured performance claims. The final UI should show the selected distance and a clear low/medium/high impact hint, while actual device profiles are calibrated through benchmarks.

## Implementation status

The Rust configuration and planner connect view_distance_chunks to the set of requested chunks. The setter clamps values to the supported range. An Android settings screen, persistent settings storage, and live application while playing are still planned work; they must not be described as implemented yet.
