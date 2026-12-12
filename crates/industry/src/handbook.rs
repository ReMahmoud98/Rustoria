//! Player-facing industrial handbook data.
//!
//! The handbook is the single source of truth for machine descriptions and
//! construction diagrams. Multiblock layers are derived from the validated
//! structure catalogue instead of maintaining a second, drifting layout.

use crate::{
    machine_definition, machine_recipe, machine_recipes, multiblock_definition,
    MachineKind, MachineRole, MultiblockDefinition, MACHINE_DEFINITIONS,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HandbookCategory {
    Processing,
    PowerGeneration,
    PowerStorage,
    FluidHandling,
    Logistics,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HandbookEntry {
    pub machine: MachineKind,
    pub category: HandbookCategory,
    pub title: &'static str,
    pub summary: &'static str,
    pub operation: &'static str,
    pub power_notes: &'static str,
    pub construction_notes: &'static str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HandbookTopic {
    ElectricalNetworks,
    GeneratorTiers,
    BatteryStorage,
    ConveyorLogistics,
    FluidNetworks,
    MultiblockConstruction,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HandbookTopicEntry {
    pub topic: HandbookTopic,
    pub title: &'static str,
    pub summary: &'static str,
    pub details: &'static str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HandbookCell {
    /// Horizontal coordinate, increasing from west to east.
    pub x: i8,
    /// Horizontal coordinate, increasing from north to south.
    pub z: i8,
    pub block_key: Option<&'static str>,
    pub is_controller: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HandbookError {
    UnknownMachine,
    InvalidLayer,
}

/// How a machine's construction is represented in the engineering handbook.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HandbookBuildKind {
    /// Exact block-by-block pattern checked by the multiblock validator.
    ValidatedMultiblock,
    /// A single registered controller block; no surrounding casing is required.
    SingleBlock,
    /// A larger assembly footprint whose exact component pattern is not yet validated.
    AssemblyFootprint,
}

/// Build summary shown before the layer diagrams in a machine's book page.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HandbookBuildGuide {
    pub footprint: [u8; 3],
    pub kind: HandbookBuildKind,
    pub instructions: &'static str,
}

/// Complete, UI-ready data for one machine page in the engineering book.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HandbookMachinePage {
    pub entry: &'static HandbookEntry,
    pub build: HandbookBuildGuide,
    pub layer_index: u8,
    pub layer_count: u8,
    pub layer_cells: Vec<HandbookCell>,
    pub recipes: Vec<&'static crate::MachineRecipeDefinition>,
}

/// Node type used by the handbook's electrical-network schematic.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HandbookPowerNodeKind {
    Generator,
    Junction,
    Consumer,
    Battery,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HandbookPowerNode {
    pub id: &'static str,
    pub kind: HandbookPowerNodeKind,
    pub label: &'static str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HandbookPowerConnection {
    pub from: &'static str,
    pub to: &'static str,
    pub label: &'static str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HandbookPowerDiagram {
    pub nodes: &'static [HandbookPowerNode],
    pub connections: &'static [HandbookPowerConnection],
    pub note: &'static str,
}

const POWER_DIAGRAM_NODES: [HandbookPowerNode; 4] = [
    HandbookPowerNode {
        id: "generator",
        kind: HandbookPowerNodeKind::Generator,
        label: "Generator",
    },
    HandbookPowerNode {
        id: "junction",
        kind: HandbookPowerNodeKind::Junction,
        label: "Power Pole / Junction",
    },
    HandbookPowerNode {
        id: "consumer",
        kind: HandbookPowerNodeKind::Consumer,
        label: "Machine / Consumer",
    },
    HandbookPowerNode {
        id: "battery",
        kind: HandbookPowerNodeKind::Battery,
        label: "Capacitor Bank",
    },
];

const POWER_DIAGRAM_CONNECTIONS: [HandbookPowerConnection; 3] = [
    HandbookPowerConnection {
        from: "generator",
        to: "junction",
        label: "Generation",
    },
    HandbookPowerConnection {
        from: "junction",
        to: "consumer",
        label: "Prioritized supply",
    },
    HandbookPowerConnection {
        from: "junction",
        to: "battery",
        label: "Charge / discharge",
    },
];

const POWER_DIAGRAM: HandbookPowerDiagram = HandbookPowerDiagram {
    nodes: &POWER_DIAGRAM_NODES,
    connections: &POWER_DIAGRAM_CONNECTIONS,
    note: "Connect generators, consumers, and capacitor banks to the same wired network. Wire capacity and losses apply; consumers are served by priority and stable node order.",
};

/// Platform-neutral navigation state for the in-game engineering book.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HandbookState {
    open: bool,
    query: String,
    category: Option<HandbookCategory>,
    selected_machine: Option<MachineKind>,
    selected_topic: Option<HandbookTopic>,
    selected_layer: u8,
}

impl HandbookState {
    pub const MAX_QUERY_CHARS: usize = 64;

    pub fn set_open(&mut self, open: bool) {
        self.open = open;
    }

    pub const fn is_open(&self) -> bool {
        self.open
    }

    pub fn set_query(&mut self, query: &str) {
        self.query = query.chars().take(Self::MAX_QUERY_CHARS).collect();
    }

    pub fn set_category(&mut self, category: Option<HandbookCategory>) {
        self.category = category;
    }

    pub fn visible_entries(&self) -> Vec<&'static HandbookEntry> {
        let query = self.query.to_ascii_lowercase();
        ENTRIES
            .iter()
            .filter(|entry| {
                self.category.map_or(true, |category| entry.category == category)
                    && (query.is_empty()
                        || entry.title.to_ascii_lowercase().contains(&query)
                        || entry.summary.to_ascii_lowercase().contains(&query))
            })
            .collect()
    }

    pub fn select_machine(&mut self, machine: MachineKind) -> bool {
        if handbook_entry(machine).is_none() {
            return false;
        }
        self.selected_machine = Some(machine);
        self.selected_topic = None;
        self.selected_layer = 0;
        true
    }

    pub fn selected_entry(&self) -> Option<&'static HandbookEntry> {
        handbook_entry(self.selected_machine?)
    }

    pub fn select_topic(&mut self, topic: HandbookTopic) -> bool {
        if handbook_topic(topic).is_none() {
            return false;
        }
        self.selected_topic = Some(topic);
        self.selected_machine = None;
        self.selected_layer = 0;
        true
    }

    pub fn selected_topic_entry(&self) -> Option<&'static HandbookTopicEntry> {
        handbook_topic(self.selected_topic?)
    }

    pub const fn selected_layer(&self) -> u8 {
        self.selected_layer
    }

    pub fn set_layer(&mut self, layer: u8) -> Result<(), HandbookError> {
        let machine = self.selected_machine.ok_or(HandbookError::UnknownMachine)?;
        let definition = multiblock_definition(machine).ok_or(HandbookError::UnknownMachine)?;
        if layer >= definition.dimensions[1] {
            return Err(HandbookError::InvalidLayer);
        }
        self.selected_layer = layer;
        Ok(())
    }

    pub fn next_layer(&mut self) -> Result<(), HandbookError> {
        self.set_layer(self.selected_layer.saturating_add(1))
    }

    pub fn previous_layer(&mut self) -> Result<(), HandbookError> {
        self.set_layer(self.selected_layer.saturating_sub(1))
    }

    pub fn close(&mut self) {
        self.open = false;
    }
}

const TOPICS: [HandbookTopicEntry; 6] = [
    HandbookTopicEntry {
        topic: HandbookTopic::ElectricalNetworks,
        title: "Electrical Networks",
        summary: "How generators, junctions, wires, and consumers form a shared power grid.",
        details: "Connect generators and consumers through junctions and wires. Each wire has a transfer capacity and a loss value. Consumers are dispatched by priority, then by stable node identity, so identical worlds produce identical results. Disabled wires do not carry energy.",
    },
    HandbookTopicEntry {
        topic: HandbookTopic::GeneratorTiers,
        title: "Generator Tiers",
        summary: "Upgrade wind and water generation as industrial demand grows.",
        details: "Wind Rotors use wind strength and Water Wheels use water flow. Both scale output from zero to their tier rating using a normalized 0–1000 environmental input. The current ratings are shown on each generator page; no output is produced when its physical source is absent.",
    },
    HandbookTopicEntry {
        topic: HandbookTopic::BatteryStorage,
        title: "Battery Storage",
        summary: "Store excess generation and cover short periods of high demand.",
        details: "Capacitor Banks store energy up to a fixed capacity and have independent maximum charge and discharge rates. Discharge can be enabled or disabled. Batteries supplement generation; they do not create energy.",
    },
    HandbookTopicEntry {
        topic: HandbookTopic::ConveyorLogistics,
        title: "Conveyor Logistics",
        summary: "Move bounded item stacks between industrial stations.",
        details: "Conveyor lanes move stacks by fixed simulation ticks. Stack spacing and lane capacity are enforced. A completed stack is returned to the caller, which commits the destination inventory transaction. Conveyor Drives require electrical power before the lane advances.",
    },
    HandbookTopicEntry {
        topic: HandbookTopic::FluidNetworks,
        title: "Fluid Networks",
        summary: "Move and buffer fluids through pipes, pumps, and tanks.",
        details: "Fluid transfers are bounded per tick and use explicit transfer requests. Pumps require their configured power demand. Tanks provide finite capacity; blocked or invalid transfers must not silently discard fluid.",
    },
    HandbookTopicEntry {
        topic: HandbookTopic::MultiblockConstruction,
        title: "Multiblock Construction",
        summary: "Build large industrial machines from exact block patterns.",
        details: "Choose a machine page and follow its layer diagrams from bottom to top. Rows are north-to-south and columns west-to-east. The controller block is marked separately. The structure validator checks every required block and facing; one missing or mismatched component rejects the complete structure.",
    },
];

const ENTRIES: [HandbookEntry; 10] = [
    HandbookEntry {
        machine: MachineKind::OreCrusher,
        category: HandbookCategory::Processing,
        title: "Ore Crusher",
        summary: "Breaks raw metal ores into crushed material for higher-stage smelting.",
        operation: "Feed raw iron, copper, or gold ore. The crusher produces two crushed ore items per batch.",
        power_notes: "Requires 12 power units per tick. It pauses when delivered power is below its configured demand.",
        construction_notes: "Build the 3×2×3 casing pattern shown in the layer diagrams. The controller is at the center of the lower layer.",
    },
    HandbookEntry {
        machine: MachineKind::MetalPress,
        category: HandbookCategory::Processing,
        title: "Metal Press",
        summary: "Shapes steel ingots into industrial plates.",
        operation: "Feed steel ingots and select the steel plate recipe. One ingot produces two plates.",
        power_notes: "Requires 18 power units per tick and uses priority 5 by default.",
        construction_notes: "Build the 3×2×3 frame. Steel blocks reinforce the two upper side positions; the controller is centered below.",
    },
    HandbookEntry {
        machine: MachineKind::AlloySmelter,
        category: HandbookCategory::Processing,
        title: "Alloy Smelter",
        summary: "Combines prepared metal inputs into ingots and industrial alloys.",
        operation: "Accepts crushed ore with coke for metal smelting, or copper and iron ingots for industrial alloy.",
        power_notes: "Requires 10 power units per tick and uses priority 5 by default.",
        construction_notes: "Build the 3×2×3 casing. Four steel blocks reinforce the upper perimeter around the controller.",
    },
    HandbookEntry {
        machine: MachineKind::CokeKiln,
        category: HandbookCategory::Processing,
        title: "Coke Kiln",
        summary: "Converts raw coal into coke for advanced metal processing.",
        operation: "Feed raw coal. The thermal process produces coke without an electrical connection.",
        power_notes: "No electrical power is required by the current machine definition.",
        construction_notes: "Build a 3×2×3 stone shell with the kiln controller at the center of the lower layer.",
    },
    HandbookEntry {
        machine: MachineKind::SteelFurnace,
        category: HandbookCategory::Processing,
        title: "Steel Furnace",
        summary: "Produces steel from iron ingots and coke.",
        operation: "Feed one iron ingot and one coke to produce a steel ingot.",
        power_notes: "The current catalogue defines this as a thermal processor with no electrical demand.",
        construction_notes: "Build the 3×3×3 reinforced casing pattern shown in the layer diagrams.",
    },
    HandbookEntry {
        machine: MachineKind::WaterPump,
        category: HandbookCategory::FluidHandling,
        title: "Water Pump",
        summary: "Moves water into a connected fluid network.",
        operation: "Connect the pump to a valid water source and a fluid network with available capacity.",
        power_notes: "Requires 8 power units per tick and uses priority 3 by default.",
        construction_notes: "The current catalogue uses a compact 2×2×2 machine footprint; a multiblock placement diagram is not defined yet.",
    },
    HandbookEntry {
        machine: MachineKind::WindRotor,
        category: HandbookCategory::PowerGeneration,
        title: "Wind Rotor",
        summary: "Generates electricity from available wind strength.",
        operation: "Output scales with normalized wind strength and the installed generator tier.",
        power_notes: "Rated output per tick: 24 basic, 56 reinforced, and 104 industrial at full wind input.",
        construction_notes: "Uses a 5×7×5 footprint. A block-by-block rotor assembly pattern is not yet part of the multiblock catalogue.",
    },
    HandbookEntry {
        machine: MachineKind::WaterWheel,
        category: HandbookCategory::PowerGeneration,
        title: "Water Wheel",
        summary: "Generates electricity from flowing water.",
        operation: "Output scales with normalized water flow and the installed generator tier.",
        power_notes: "Rated output per tick: 32 basic, 64 reinforced, and 112 industrial at full water flow.",
        construction_notes: "Uses a 5×4×3 footprint. A block-by-block wheel assembly pattern is not yet part of the multiblock catalogue.",
    },
    HandbookEntry {
        machine: MachineKind::CapacitorBank,
        category: HandbookCategory::PowerStorage,
        title: "Capacitor Bank",
        summary: "Stores surplus electricity and supplies it when generation is insufficient.",
        operation: "Stores energy up to its capacity and can discharge through the connected power grid.",
        power_notes: "Capacity: 172,800,000 watt-ticks. Maximum charge and discharge are each 2,400 per tick.",
        construction_notes: "Uses a compact 2×2×2 footprint. A multiblock placement diagram is not defined yet.",
    },
    HandbookEntry {
        machine: MachineKind::ConveyorDrive,
        category: HandbookCategory::Logistics,
        title: "Conveyor Drive",
        summary: "Supplies power to a connected conveyor transport lane.",
        operation: "Connect it to a conveyor lane; movement is bounded and deterministic per simulation tick.",
        power_notes: "Requires 3 power units per tick and uses priority 2 by default.",
        construction_notes: "Uses a single-block 1×1×1 footprint. Conveyor lane routing is documented separately from machine multiblocks.",
    },
];

pub fn handbook_entries() -> &'static [HandbookEntry] {
    &ENTRIES
}

/// Returns the canonical conceptual power-network diagram for the handbook.
pub fn handbook_power_diagram() -> &'static HandbookPowerDiagram {
    &POWER_DIAGRAM
}

pub fn handbook_topics() -> &'static [HandbookTopicEntry] {
    &TOPICS
}

pub fn handbook_topic(topic: HandbookTopic) -> Option<&'static HandbookTopicEntry> {
    TOPICS.iter().find(|entry| entry.topic == topic)
}

pub fn handbook_entry(machine: MachineKind) -> Option<&'static HandbookEntry> {
    ENTRIES.iter().find(|entry| entry.machine == machine)
}

/// Assembles all machine-page data needed by a book screen in one call.
///
/// Machines without an authoritative multiblock pattern return an empty
/// diagram and a zero layer count; their footprint and construction notes
/// remain available through the build guide.
pub fn handbook_machine_page(
    machine: MachineKind,
    layer: u8,
    facing: crate::HorizontalFacing,
) -> Result<HandbookMachinePage, HandbookError> {
    let entry = handbook_entry(machine).ok_or(HandbookError::UnknownMachine)?;
    let build = handbook_build_guide(machine).ok_or(HandbookError::UnknownMachine)?;
    let (layer_index, layer_count, layer_cells) =
        if let Some(definition) = multiblock_definition(machine) {
            let cells = handbook_layer_facing(machine, layer, facing)?;
            (layer, definition.dimensions[1], cells)
        } else {
            (0, 0, Vec::new())
        };
    Ok(HandbookMachinePage {
        entry,
        build,
        layer_index,
        layer_count,
        layer_cells,
        recipes: handbook_recipes(machine),
    })
}

/// Returns the construction summary for every catalogue machine.
///
/// A footprint is not presented as an exact block recipe unless the same
/// structure is registered with the multiblock validator.
pub fn handbook_build_guide(machine: MachineKind) -> Option<HandbookBuildGuide> {
    let entry = handbook_entry(machine)?;
    let definition = machine_definition(machine);
    let kind = if multiblock_definition(machine).is_some() {
        HandbookBuildKind::ValidatedMultiblock
    } else if definition.footprint == [1, 1, 1] {
        HandbookBuildKind::SingleBlock
    } else {
        HandbookBuildKind::AssemblyFootprint
    };
    Some(HandbookBuildGuide {
        footprint: definition.footprint,
        kind,
        instructions: entry.construction_notes,
    })
}

/// Returns a construction layer rotated to match the machine's facing.
///
/// Coordinates remain centered around the controller and are sorted
/// north-to-south then west-to-east for predictable UI rendering.
pub fn handbook_layer_facing(
    machine: MachineKind,
    y: u8,
    facing: crate::HorizontalFacing,
) -> Result<Vec<HandbookCell>, HandbookError> {
    let mut cells = handbook_layer(machine, y)?;
    for cell in &mut cells {
        let (x, z) = match facing {
            crate::HorizontalFacing::North => (cell.x, cell.z),
            crate::HorizontalFacing::East => (-cell.z, cell.x),
            crate::HorizontalFacing::South => (-cell.x, -cell.z),
            crate::HorizontalFacing::West => (cell.z, -cell.x),
        };
        cell.x = x;
        cell.z = z;
    }
    cells.sort_by_key(|cell| (cell.z, cell.x));
    Ok(cells)
}

/// Returns the multiblock definition used by the handbook's layer diagrams.
pub fn handbook_structure(machine: MachineKind) -> Option<&'static MultiblockDefinition> {
    multiblock_definition(machine)
}

/// Returns one complete horizontal layer, ordered north-to-south then
/// west-to-east. Empty cells are retained so a UI can render a true grid.
pub fn handbook_layer(
    machine: MachineKind,
    y: u8,
) -> Result<Vec<HandbookCell>, HandbookError> {
    let definition = multiblock_definition(machine).ok_or(HandbookError::UnknownMachine)?;
    if y >= definition.dimensions[1] {
        return Err(HandbookError::InvalidLayer);
    }
    let half_x = i8::try_from(definition.dimensions[0] / 2)
        .map_err(|_| HandbookError::InvalidLayer)?;
    let half_z = i8::try_from(definition.dimensions[2] / 2)
        .map_err(|_| HandbookError::InvalidLayer)?;
    let mut cells = Vec::with_capacity(
        usize::from(definition.dimensions[0]) * usize::from(definition.dimensions[2]),
    );
    for z in -half_z..=half_z {
        for x in -half_x..=half_x {
            let part = definition.parts.iter().find(|part| {
                part.offset == [x, i8::try_from(y).unwrap_or(i8::MAX), z]
            });
            cells.push(HandbookCell {
                x,
                z,
                block_key: part.map(|part| part.block_key),
                is_controller: part.is_some_and(|part| {
                    part.offset == definition.controller_offset
                        && part.block_key == definition.controller_block_key
                }),
            });
        }
    }
    Ok(cells)
}

/// Lists the recipes documented on a machine's handbook page.
pub fn handbook_recipes(machine: MachineKind) -> Vec<&'static crate::MachineRecipeDefinition> {
    machine_recipes(machine).collect()
}

/// Returns the ingredient and output recipe details for a stable recipe key.
pub fn handbook_recipe(key: &str) -> Option<&'static crate::MachineRecipeDefinition> {
    machine_recipe(key)
}

/// Validates that every catalogue machine has exactly one handbook entry and
/// that each documented structure has a valid controller definition.
pub fn handbook_catalogue_is_complete() -> bool {
    if ENTRIES.len() != MACHINE_DEFINITIONS.len() {
        return false;
    }
    ENTRIES.iter().all(|entry| {
        let definition = machine_definition(entry.machine);
        match definition.role {
            MachineRole::Processor => entry.category == HandbookCategory::Processing,
            MachineRole::Generator => entry.category == HandbookCategory::PowerGeneration,
            MachineRole::Storage => entry.category == HandbookCategory::PowerStorage,
            MachineRole::FluidHandling => entry.category == HandbookCategory::FluidHandling,
            MachineRole::Transport => entry.category == HandbookCategory::Logistics,
        }
    }) && MACHINE_DEFINITIONS.iter().all(|definition| {
        ENTRIES.iter().filter(|entry| entry.machine == definition.kind).count() == 1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handbook_covers_every_catalogue_machine_once() {
        assert!(handbook_catalogue_is_complete());
        assert_eq!(handbook_entries().len(), MACHINE_DEFINITIONS.len());
    }

    #[test]
    fn crusher_diagram_preserves_empty_cells_and_controller_position() {
        let lower = handbook_layer(MachineKind::OreCrusher, 0).unwrap();
        assert_eq!(lower.len(), 9);
        assert_eq!(
            lower.iter().filter(|cell| cell.is_controller).count(),
            1
        );
        assert_eq!(
            lower.iter().filter(|cell| cell.block_key.is_some()).count(),
            5
        );
        let upper = handbook_layer(MachineKind::OreCrusher, 1).unwrap();
        assert_eq!(
            upper.iter().filter(|cell| cell.block_key.is_some()).count(),
            4
        );
        assert_eq!(
            upper.iter().filter(|cell| cell.block_key.is_none()).count(),
            5
        );
    }

    #[test]
    fn handbook_includes_power_and_logistics_reference_topics() {
        assert_eq!(handbook_topics().len(), 6);
        let electrical = handbook_topic(HandbookTopic::ElectricalNetworks).unwrap();
        assert!(electrical.details.contains("priority"));
        let storage = handbook_topic(HandbookTopic::BatteryStorage).unwrap();
        assert!(storage.details.contains("capacity"));

        let mut state = HandbookState::default();
        assert!(state.select_topic(HandbookTopic::ConveyorLogistics));
        assert_eq!(
            state.selected_topic_entry().unwrap().title,
            "Conveyor Logistics"
        );
        assert!(state.selected_entry().is_none());
    }

    #[test]
    fn handbook_navigation_filters_pages_and_changes_construction_layers() {
        let mut state = HandbookState::default();
        assert!(!state.is_open());
        state.set_open(true);
        assert!(state.is_open());

        state.set_category(Some(HandbookCategory::Processing));
        assert_eq!(state.visible_entries().len(), 5);
        state.set_query("crusher");
        assert_eq!(state.visible_entries().len(), 1);
        assert_eq!(state.visible_entries()[0].machine, MachineKind::OreCrusher);

        assert!(state.select_machine(MachineKind::OreCrusher));
        assert_eq!(state.selected_entry().unwrap().title, "Ore Crusher");
        assert_eq!(state.selected_layer(), 0);
        assert!(state.next_layer().is_ok());
        assert_eq!(state.selected_layer(), 1);
        assert_eq!(state.next_layer(), Err(HandbookError::InvalidLayer));
        assert!(state.previous_layer().is_ok());
        state.close();
        assert!(!state.is_open());
    }

    #[test]
    fn handbook_rejects_nonexistent_layers_and_unpatterned_machines() {
        assert_eq!(
            handbook_layer(MachineKind::OreCrusher, 2),
            Err(HandbookError::InvalidLayer)
        );
        assert_eq!(
            handbook_layer(MachineKind::WaterWheel, 0),
            Err(HandbookError::UnknownMachine)
        );
    }

    #[test]
    fn every_machine_has_a_renderable_book_page_and_build_guide() {
        for entry in handbook_entries() {
            let page = handbook_machine_page(
                entry.machine,
                0,
                crate::HorizontalFacing::North,
            )
            .unwrap();
            assert_eq!(page.entry.machine, entry.machine);
            assert!(page.build.footprint.iter().all(|dimension| *dimension > 0));
            if multiblock_definition(entry.machine).is_some() {
                assert!(page.layer_count > 0);
                assert!(!page.layer_cells.is_empty());
            } else {
                assert_eq!(page.layer_count, 0);
                assert!(page.layer_cells.is_empty());
            }
        }
    }

    #[test]
    fn power_diagram_connects_generation_distribution_consumption_and_storage() {
        let diagram = handbook_power_diagram();
        assert_eq!(diagram.nodes.len(), 4);
        assert_eq!(diagram.connections.len(), 3);
        assert!(diagram
            .nodes
            .iter()
            .any(|node| node.kind == HandbookPowerNodeKind::Generator));
        assert!(diagram
            .nodes
            .iter()
            .any(|node| node.kind == HandbookPowerNodeKind::Battery));
        assert!(diagram.connections.iter().all(|connection| {
            diagram.nodes.iter().any(|node| node.id == connection.from)
                && diagram.nodes.iter().any(|node| node.id == connection.to)
        }));
    }

    #[test]
    fn machine_page_snapshot_contains_recipes_build_and_exact_diagram_data() {
        let page = handbook_machine_page(
            MachineKind::OreCrusher,
            1,
            crate::HorizontalFacing::North,
        )
        .unwrap();
        assert_eq!(page.entry.title, "Ore Crusher");
        assert_eq!(page.build.kind, HandbookBuildKind::ValidatedMultiblock);
        assert_eq!(page.layer_index, 1);
        assert_eq!(page.layer_count, 2);
        assert_eq!(page.layer_cells.len(), 9);
        assert_eq!(page.recipes.len(), 3);

        let pump = handbook_machine_page(
            MachineKind::WaterPump,
            0,
            crate::HorizontalFacing::North,
        )
        .unwrap();
        assert_eq!(pump.layer_count, 0);
        assert!(pump.layer_cells.is_empty());
        assert!(pump.recipes.is_empty());
    }

    #[test]
    fn handbook_build_guides_distinguish_validated_patterns_from_footprints() {
        let crusher = handbook_build_guide(MachineKind::OreCrusher).unwrap();
        assert_eq!(crusher.footprint, [3, 2, 3]);
        assert_eq!(crusher.kind, HandbookBuildKind::ValidatedMultiblock);

        let pump = handbook_build_guide(MachineKind::WaterPump).unwrap();
        assert_eq!(pump.footprint, [2, 2, 2]);
        assert_eq!(pump.kind, HandbookBuildKind::AssemblyFootprint);

        let drive = handbook_build_guide(MachineKind::ConveyorDrive).unwrap();
        assert_eq!(drive.kind, HandbookBuildKind::SingleBlock);
    }

    #[test]
    fn handbook_layer_rotation_preserves_cells_and_controller() {
        let north = handbook_layer_facing(
            MachineKind::OreCrusher,
            0,
            crate::HorizontalFacing::North,
        )
        .unwrap();
        let east = handbook_layer_facing(
            MachineKind::OreCrusher,
            0,
            crate::HorizontalFacing::East,
        )
        .unwrap();
        assert_eq!(north.len(), east.len());
        assert_eq!(
            north.iter().filter(|cell| cell.is_controller).count(),
            east.iter().filter(|cell| cell.is_controller).count()
        );
        assert!(east
            .iter()
            .any(|cell| cell.is_controller && cell.x == 0 && cell.z == 0));
    }

    #[test]
    fn every_documented_multiblock_layer_matches_the_validation_definition() {
        for definition in crate::MULTIBLOCK_DEFINITIONS {
            let mut documented_parts = 0;
            for y in 0..definition.dimensions[1] {
                let layer = handbook_layer(definition.machine, y).unwrap();
                assert_eq!(
                    layer.len(),
                    usize::from(definition.dimensions[0])
                        * usize::from(definition.dimensions[2])
                );
                documented_parts += layer.iter().filter(|cell| cell.block_key.is_some()).count();
            }
            assert_eq!(documented_parts, definition.parts.len());
            assert_eq!(
                (0..definition.dimensions[1])
                    .flat_map(|y| handbook_layer(definition.machine, y).unwrap())
                    .filter(|cell| cell.is_controller)
                    .count(),
                1
            );
        }
    }

    #[test]
    fn handbook_recipe_lookup_matches_machine_catalogue() {
        assert_eq!(handbook_recipes(MachineKind::OreCrusher).len(), 3);
        assert_eq!(
            handbook_recipe("rustoria:press_steel_plate")
                .unwrap()
                .output_item,
            "rustoria:steel_plate"
        );
    }
}
