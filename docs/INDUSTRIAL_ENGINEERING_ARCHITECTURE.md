# Rustoria Industrial Engineering — architecture and first implementation batch

## Product contract

Industrial Engineering is a built-in, optional progression system inspired by the physical, multiblock, hands-on factory philosophy of Immersive Engineering. It expands Rustoria; it does not replace the survival sandbox.

- Exploration, ordinary mining, farming, building, combat, and crafting remain fully playable without electricity.
- Industrial machines provide alternate or more efficient workflows, not mandatory replacements for every base-game activity.
- Industrial progression is paced by resources, construction space, machine setup, and maintenance rather than making power a universal tax. Its opening tier is intentionally self-starting: a stone-and-raw-iron coke kiln produces coke, treated wood enables the first casing, and water wheels or wind rotors can generate power before electric ore processing is required.
- The game remains a standalone Rustoria product. No mod loader, external executable content, or copied third-party code/assets are introduced.
- Industrial state is authoritative in Rust and advances on fixed simulation ticks, never on render-frame frequency.

## System boundaries

The built-in industrial feature is planned as cooperating Rust systems:

1. Power: generators, consumers, batteries, wires, distribution, losses, capacity, priorities, and load shedding.
2. Machines: typed machine definitions, multiblock validation, work progress, input/output inventories, heat/fuel and operating states.
3. Logistics: item conveyors, splitters, filters, buffers, and bounded item movement.
4. Fluids: tanks, pipes, pumps, valves, pressure/flow limits, and bounded transfer.
5. Transport: powered conveyor drives, bounded belt lanes, stable item identities, and inventory handoff.
5. Resources: ore processing, alloys, steel, coke, treated materials, and optional oil/petroleum progression.
6. Presentation: machine state, network diagnostics, wire overlays, gauges, sound and animation contracts.
7. Persistence: versioned stable-key machine/network records integrated into the existing world snapshot protocol.

The systems must reuse the existing world, content registry, gameplay inventory/crafting, renderer contracts, fixed-step clock, and world save ownership. No parallel block registry, item registry, inventory, save manager, or renderer resource budget is permitted.

## First batch delivered in source

The new crates/industry package is the home for the industrial simulation core. It currently provides a deterministic bounded electrical graph:

- Stable per-grid node identities and deterministic topology.
- Generator, consumer, and battery nodes.
- Bidirectional wire topology with explicit per-tick capacity and permille loss.
- Fixed-tick dispatch with high-priority consumer service before lower-priority loads.
- Battery discharge only when explicitly enabled; surplus generator output can charge storage.
- Disconnected/disabled lines do not silently supply loads.
- Bounded node/wire counts, validated snapshots, and explicit tick accounting.
- No wall-clock dependency, floating-point energy arithmetic, background threads, or per-frame work.

The engine now owns an IndustrialSimulation alongside its authoritative native world session. It advances only by the gameplay controller's fixed-step tick delta; paused frames and render-frame frequency do not advance industrial work. Registered generators, storage units, consumers, fluid requests, machine work orders, powered conveyor drives, and water pumps gated by their allocated electricity are coordinated by that owner. Machine outputs and conveyor arrivals are returned as bounded events for the existing gameplay inventory transaction to commit.

The power-grid snapshot is currently an in-memory validated transfer object. It is not yet wired into world save files; persistence requires a deliberate versioned world-content migration and is a later integration task. The native session currently initializes an empty industrial simulation on load, so machine/network persistence is explicitly not claimed by this batch.

The initial fluid network and conveyor-lane primitives are also present. Fluid tanks preserve fluid identity, enforce capacity and shared per-tick input/output/pipe flow limits, reject incompatible-fluid mixing, and resolve requests by priority with deterministic routing. Conveyor lanes use stable content keys, bounded stack counts, fixed-point positions, and spacing-aware movement; completed stacks are handed back to the caller for an inventory transaction.

The base-game content registry now includes stable built-in industrial block and item identities, atlas metadata, and starter crafting recipes for wiring, coils, casings, machine blocks, poles, pipes, and scaffolding. The content fingerprint schema has been advanced to version 17 so these built-in catalogue changes are distinguishable from older worlds.

The machine catalogue now also describes starter generator output and capacitor-bank storage ratings. The first progression recipes avoid a power bootstrap deadlock: a non-electric coke kiln is craftable from ordinary stone and mined raw iron; its coke enables treated wood; raw copper becomes starter wire; and a water wheel can be built before powered ore processing. The steel furnace is fuel-driven rather than electricity-gated, while crusher, alloy smelter, and metal press remain electrical consumers.

The first multiblock validator is also present for the ore crusher, metal press, alloy smelter, coke kiln, and steel furnace. It checks stable block keys, part uniqueness, bounded dimensions, controller placement, and horizontal rotation before the engine accepts a multiblock machine. NativeTerrainSession now adapts its loaded Rust world and stable block registry into this validator; structures touching unloaded chunks are not accepted until those chunks are resident. Single-block generators and storage machines remain independent of these structures.

The first compiled machine catalogue is also present: ore crusher, metal press, alloy smelter, coke kiln, steel furnace, water pump, wind rotor, water wheel, capacitor bank, and conveyor drive. Processor runtimes use fixed ticks and pause without consuming progress when inputs, output capacity, or required electricity are unavailable. Thermal coke processing is intentionally not electricity-dependent. The runtime signals a completed batch and waits for the existing gameplay inventory transaction to commit its output; it does not create a second inventory system.

## Logical constraints and acceptance rules

- Ordinary game systems must not depend on the industrial crate.
- Power consumers can be prioritized; non-critical loads can be shed when supply is constrained.
- Generator output is a maximum available rate, not free energy: concrete generators must later consume their own fuel/water/wind/heat inputs through machine definitions.
- Batteries are not allowed to charge from other batteries in the same tick; this prevents storage cycling.
- Wire capacity is enforced per tick on each segment and losses are applied segment-by-segment.
- Simulation order is deterministic by priority, shortest available path, then stable node ID.
- Work per tick is bounded by hard topology caps; later machine/fluid/conveyor schedulers must have independent budgets.
- No claim of gameplay rendering, placed machine blocks, recipes, save migration, or Android device validation is made by this first batch.

## Next implementation sequence

### Batch 2 — Industrial materials and machine catalogue
- [x] Add the initial machine role catalogue and fixed-tick processing state with input/power/output gating.
- [x] Add built-in stable keys for copper wire, connectors, treated wood, steel, coils, capacitors, motors, machine casings, machine blocks, pipes, poles, scaffolding, and engineer tools through existing registries.
- [x] Add an initial stable machine recipe catalogue for ore crushing, coke production, metal smelting, steel production, and plate pressing.
- Define the initial machine set: crusher, metal press, alloy furnace, coke oven, blast furnace, water wheel, wind rotor, generator, capacitor, and fluid pump.
- Keep all machine recipes in the current content registry and all inventory transactions in the current gameplay owner.

### Batch 3 — Industrial transport and fluids
- [x] Implement bounded conveyor-lane movement with deterministic stack spacing and inventory handoff.
- [x] Implement typed fluid tanks and pipe-network transfer with capacity, direction-independent routing, shared flow budgets, and fluid-identity safety.
- Implement powered pumps, pressure head, valves, filters/splitters, and inventory endpoint adapters.
- Define cross-chunk topology boundaries without loading unloaded chunks.

### Batch 4 — World and renderer integration
- Allocate new stable built-in block identities without reusing frozen IDs.
- Add industrial block/material metadata and original texture/audio asset placeholders through the existing pipeline.
- [x] Add deterministic multiblock patterns and validation for the initial processing machines.
- Integrate multiblock validation with live world edits and invalidate/revalidate structures through the existing world/session APIs.
- Reuse current packed mesh, draw planner, target outline, light, and GPU ownership contracts.

### Batch 5 — Gameplay and persistence integration
- Add player engineer tool interactions, machine UI state, crafting/repair workflows, and optional industrial progression.
- Add a versioned world snapshot extension for machines, networks, inventories, and fluids with bounded decode limits.
- Preserve old worlds and unknown content safely; no destructive fallback or silent data loss.

### Batch 6 — Validation and optimization
- Add deterministic simulation, loss/capacity, starvation, snapshot, chunk-boundary, and save/reload tests.
- Run the normal full CI after the planned large implementation batch, not after every small edit.
- Follow with opt-in Android instrumentation and physical-device profiling before making device-performance claims.
