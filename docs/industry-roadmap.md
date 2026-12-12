# Rustoria Industrial Systems Roadmap

This is the working task queue for the industrial simulation. Continue from the first unchecked task; do not restart completed work or run CI after every small commit.

## Scope and invariants

- Work only on `main`.
- Keep changes inside the industrial simulation and its directly related catalogue/runtime APIs.
- Do not modify world generation, rendering, Android integration, or unrelated gameplay systems.
- Preserve fixed-tick determinism and the inventory transaction boundary: the industry runtime reports completed outputs, while gameplay owns item consumption and insertion.
- Never treat partial electrical delivery as full machine power unless the machine model explicitly supports throttled operation.
- Batch implementation work; run formatting, focused tests, and CI together after a coherent group is complete.

## Completed

- [x] Configurable generator output ceilings.
- [x] Runtime machine power demand and priority controls.
- [x] Per-machine power delivery telemetry, including unmet demand, full-power state, and permille ratio.
- [x] Partial-power dispatch coverage.
- [x] Query built-in recipes by machine kind through `machine_recipes`.
- [x] Query the supported recipe catalogue from a registered runtime machine through `machine_supported_recipes`.
- [x] Add player-facing handbook page data for every built-in machine.
- [x] Derive layer-by-layer construction diagrams from the authoritative multiblock definitions.
- [x] Add tests that handbook diagrams match every multiblock validation layout.
- [x] Add reference topics for electrical grids, generator tiers, batteries, conveyors, fluids, and multiblock construction.
- [x] Add handbook navigation state for search, categories, machine/topic selection, and layer browsing.
- [x] Add reusable machine/recipe catalogue validation and a passing-catalogue test.

## Performance and scaling rules

Industrial simulation must remain independent of render-frame frequency. The authoritative fixed-step clock calls one bounded industry tick; rendering reads snapshots and must never advance machines, conveyors, fluids, or power.

Current hard limits are intentionally global safety ceilings, not promises that all limits can be reached simultaneously on low-end devices:

- 64 registered industrial machines.
- 16 conveyor lanes, with bounded stacks per lane.
- 128 power poles; the electrical graph is capped at 256 nodes and 512 wires.
- Fluid networks are capped at 256 tanks, 512 pipes, and 256 transfer requests per tick.

Performance requirements for future expansion:

- Keep topology-derived adjacency data cached between ticks; invalidate only when a node, wire/pipe, enabled state, or flow direction changes.
- Keep every per-tick work queue and output buffer bounded. Reject or defer excess work instead of allowing unbounded catch-up spikes.
- Do not rebuild multiblock validation, machine catalogue data, or network topology during ordinary machine operation.
- Keep industrial work on fixed simulation ticks and spread non-authoritative maintenance, diagnostics, and large rebuilds across bounded work slices.
- Add chunk/region ownership for industrial instances before raising global machine limits; only active simulation regions should be considered for ticking.
- Use deterministic ordering when scheduling machines across regions, so pausing or loading a region cannot change recipe or power outcomes.
- Add stress tests with dense machine clusters, near-limit power/fluid graphs, full conveyor lanes, and repeated topology edits. Record operation counts and allocation-sensitive paths; do not claim FPS improvements without device profiling.

## Active implementation queue

### Handbook and player documentation
- [ ] Add the in-game handbook item and open/close navigation flow.
- [ ] Connect the handbook navigation state to the actual in-game book screen and player interaction.
- [ ] Build a handbook screen with category index, page navigation, and machine search.
- [x] Provide facing-rotated `HandbookCell` grids and typed construction guides for every machine.
- [x] Assemble machine descriptions, construction data, selected layer diagrams, and recipes into UI-ready page snapshots.
- [x] Provide typed power-network schematic data for generators, junctions, consumers, and capacitor banks.
- [ ] Render `HandbookCell` grids as construction diagrams with layer selection and facing rotation.
- [ ] Add recipe ingredient/output panels and cross-links between related machines.
- [ ] Add power-network diagrams for generators, poles, wires, consumers, and batteries.
- [ ] Keep handbook pages synchronized with catalogue changes and add UI-level coverage.


### A. Machine catalogue expansion
- [ ] Add a reusable catalogue validation report for machine definitions and recipes (unique stable keys, valid footprints, valid slot counts, positive work durations, valid roles).
- [ ] Add machine capability metadata: supported input/output categories, fluid ports, electrical connection requirements, and heat requirements.
- [ ] Expand the machine catalogue with dedicated grinder, ore washer, electric furnace, assembler, and refinery definitions.
- [ ] Add recipes for the new machines only after confirming every referenced item and block key exists in the content registry.
- [ ] Add tests that every recipe is assigned to a compatible processor and every machine has a stable, valid definition.

### B. Industrial processing
- [ ] Add explicit machine operating modes (idle, enabled, disabled, maintenance) without conflating them with transient runtime status.
- [ ] Add recipe selection and validation APIs that report why a recipe is unavailable.
- [ ] Add per-machine throughput and lifetime production statistics.
- [ ] Add safe pause/resume behavior that preserves in-progress batches and pending outputs.
- [ ] Add a machine fault model for missing inputs, blocked outputs, insufficient power, and invalid configuration.

### C. Power infrastructure
- [ ] Add configurable battery charge/discharge policies and reserve thresholds.
- [ ] Add generator fuel/consumable support through explicit input state, without bypassing environmental generator constraints.
- [ ] Add power network summaries (connected generation, demand, reserve, losses, and brownout state).
- [ ] Add deterministic tests for priority changes, reserve behavior, and generator/battery interactions.
- [x] Cache power/fluid network adjacency between fixed ticks and invalidate it only after topology changes.
- [x] Add deterministic per-tick work counters for machine, generator, conveyor, power, and fluid workload sizes.
- [ ] Add dense-cluster stress tests before raising industrial limits.

### D. Material and fluid logistics
- [ ] Add item buffer/storage machine definitions and bounded input/output queues.
- [ ] Extend conveyor routing with junctions, splitters, filters, and deterministic overflow handling.
- [ ] Add fluid pipe/tank machine integration, including filters and pump operating telemetry.
- [ ] Keep item/fluid transfers explicit and bounded per fixed tick.

### E. Integration and verification
- [ ] Expose stable read-only snapshots for machine catalogue, machine state, power network, and production statistics.
- [ ] Add integration tests for a multi-machine production chain (ore preparation → smelting → pressing) with power and conveyor constraints.
- [ ] Run formatting and focused industry/engine tests after the implementation batch.
- [ ] Run the full repository CI once the batch is coherent; record actual results and fix failures before expanding further.

## Working rule

After completing a task, update this checklist in the same change or the next documentation commit. Continue with the next unchecked item without asking the user to restate the roadmap.
