# Rustoria Engineering Handbook

This document defines the player-facing handbook content and the data contract used by the in-game book UI.

The design goal is an original Rustoria engineering reference: browsable machine pages, clear operating instructions, power requirements, recipe lists, and exact layer-by-layer construction diagrams. It takes inspiration from the usability of in-game engineering manuals, without copying another game's text or artwork.

## In-game book structure

The handbook API lives in `rustoria-industry::handbook`:

- `handbook_entries()`: ordered catalogue of all machine pages.
- `handbook_topics()`: reference pages for electrical networks, generator tiers, battery storage, conveyor logistics, fluid networks, and multiblock construction.
- `HandbookState`: platform-neutral open/close, search, category filter, machine/topic selection, and construction-layer navigation.
- `handbook_entry(machine)`: page metadata, description, operating notes, power notes, and construction notes.
- `handbook_recipes(machine)`: recipes listed on that machine's page.
- `handbook_structure(machine)`: exact multiblock definition, when one exists.
- `handbook_layer(machine, y)`: complete horizontal grid for one layer, including empty cells and the controller marker.
- `handbook_layer_facing(machine, y, facing)`: the same exact grid rotated for the selected machine facing.
- `handbook_build_guide(machine)`: footprint, construction classification, and build notes for every machine. Exact block patterns are shown only when backed by the multiblock validator.
- `handbook_machine_page(machine, layer, facing)`: one UI-ready snapshot combining the machine description, construction guide, selected layer, exact diagram cells, and supported recipes.
- `handbook_power_diagram()`: a typed schematic of generator, junction, consumer, and capacitor-bank connections.

The in-game UI should present these as:

1. **Index** — categories for processing, generation, storage, fluid handling, and logistics.
2. **Machine page** — title, short purpose, operating instructions, inputs/outputs, power use, and related recipes, delivered as one page snapshot.
3. **Construction page** — footprint, required component counts, and one grid per vertical layer.
4. **Power page** — generator rating, battery capacity, consumer demand, and network concepts.
5. **Logistics page** — conveyor behavior, fluid transport, and practical connection notes.
6. **Power schematic** — a node-and-connection diagram for generation, distribution, machine demand, and battery storage.
7. **Reference topics** — grid behavior, generator tiers, battery storage, and multiblock rules.

The handbook is data-driven. Construction grids are derived from the same multiblock definitions used by structure validation, so the book cannot quietly drift away from the actual build rules.

## Construction diagram legend

- `K` — machine controller block.
- `C` — `rustoria:machine_casing`.
- `S` — `rustoria:steel_block`.
- `T` — `rustoria:stone`.
- `.` — empty cell.
- Rows are north-to-south; columns are west-to-east.
- Layer 0 is the bottom layer. The controller is marked with `K`.

## Ore Crusher — 3×2×3

Purpose: crush raw iron, copper, and gold ore into two crushed ore items per batch.

Power: 12 units/tick by default.

Bottom layer (Y=0):

```text
. C .
C K C
. C .
```

Top layer (Y=1):

```text
. C .
C . C
. C .
```

## Metal Press — 3×2×3

Purpose: press steel ingots into two steel plates.

Power: 18 units/tick by default.

Bottom layer (Y=0):

```text
. C .
C K C
. C .
```

Top layer (Y=1):

```text
. C .
S . S
. C .
```

## Alloy Smelter — 3×2×3

Purpose: smelt prepared ores and combine copper and iron into industrial alloy.

Power: 10 units/tick by default.

Bottom layer (Y=0):

```text
. C .
C K C
. C .
```

Top layer (Y=1):

```text
. S .
S . S
. S .
```

## Coke Kiln — 3×2×3

Purpose: convert raw coal into coke without electrical power.

Bottom layer (Y=0):

```text
. T .
T K T
. T .
```

Top layer (Y=1):

```text
. T .
T . T
. T .
```

## Steel Furnace — 3×3×3

Purpose: produce steel from iron ingots and coke.

Power: no electrical demand in the current catalogue.

Bottom layer (Y=0):

```text
. C .
C K C
. C .
```

Middle layer (Y=1):

```text
. S .
S . S
. S .
```

Top layer (Y=2):

```text
. . .
C . C
. . .
```

## Construction guide coverage

Every machine page exposes a typed construction guide. The guide labels layouts as **validated multiblocks**, **single-block machines**, or **assembly footprints**. The footprint is sourced from the machine catalogue. The book must never render an assembly footprint as if it were an exact block recipe when no validated component pattern exists. For validated multiblocks, the layer grid can be rotated to North, East, South, or West without changing the controller position.

## Machines without a multiblock diagram yet

The current handbook also documents the Water Pump, Wind Rotor, Water Wheel, Capacitor Bank, and Conveyor Drive. Their pages include their current footprint, purpose, operation, and power behavior. They are explicitly marked as having no block-by-block multiblock layout in the current catalogue; the handbook must not invent construction patterns.

## Follow-up UI work

- Add an in-game book item and a dedicated handbook screen.
- Add category navigation, page navigation, and a search/filter field.
- Render construction grids from `HandbookCell`, with layer selection and facing rotation.
- Add recipe ingredient/output panels and links between related machine pages.
- Add power diagrams showing generators, wires, junctions, consumers, and batteries.
- Keep the book versioned with the machine catalogue and test that every machine has exactly one page.
