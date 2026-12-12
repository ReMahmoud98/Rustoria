//! Built-in machine catalogue and fixed-tick processing state.
//!
//! Definitions are compiled into Rustoria. This module deliberately does not
//! own item stacks or inventories; those transactions stay with gameplay and
//! the content registry.

#![forbid(unsafe_code)]

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum MachineKind {
    OreCrusher,
    MetalPress,
    AlloySmelter,
    CokeKiln,
    SteelFurnace,
    WaterPump,
    WindRotor,
    WaterWheel,
    CapacitorBank,
    ConveyorDrive,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MachineRole {
    Processor,
    Generator,
    Storage,
    FluidHandling,
    Transport,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MachineDefinition {
    pub kind: MachineKind,
    pub stable_key: &'static str,
    pub role: MachineRole,
    pub footprint: [u8; 3],
    pub input_slots: u8,
    pub output_slots: u8,
    pub work_ticks_per_batch: u32,
    pub power_demand_per_tick: u32,
    pub power_priority: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MachineIngredient {
    pub item_key: &'static str,
    pub count: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MachineRecipeDefinition {
    pub key: &'static str,
    pub machine: MachineKind,
    pub ingredients: &'static [MachineIngredient],
    pub output_item: &'static str,
    pub output_count: u16,
    pub work_ticks: u32,
}

const CRUSH_IRON: [MachineIngredient; 1] = [MachineIngredient {
    item_key: "rustoria:raw_iron",
    count: 1,
}];
const CRUSH_COPPER: [MachineIngredient; 1] = [MachineIngredient {
    item_key: "rustoria:raw_copper",
    count: 1,
}];
const CRUSH_GOLD: [MachineIngredient; 1] = [MachineIngredient {
    item_key: "rustoria:raw_gold",
    count: 1,
}];
const COKE_INPUT: [MachineIngredient; 1] = [MachineIngredient {
    item_key: "rustoria:raw_coal",
    count: 1,
}];
const IRON_SMELT: [MachineIngredient; 2] = [
    MachineIngredient {
        item_key: "rustoria:crushed_iron_ore",
        count: 1,
    },
    MachineIngredient {
        item_key: "rustoria:coke",
        count: 1,
    },
];
const COPPER_SMELT: [MachineIngredient; 2] = [
    MachineIngredient {
        item_key: "rustoria:crushed_copper_ore",
        count: 1,
    },
    MachineIngredient {
        item_key: "rustoria:coke",
        count: 1,
    },
];
const GOLD_SMELT: [MachineIngredient; 2] = [
    MachineIngredient {
        item_key: "rustoria:crushed_gold_ore",
        count: 1,
    },
    MachineIngredient {
        item_key: "rustoria:coke",
        count: 1,
    },
];
const ALLOY_INPUT: [MachineIngredient; 2] = [
    MachineIngredient {
        item_key: "rustoria:copper_ingot",
        count: 1,
    },
    MachineIngredient {
        item_key: "rustoria:iron_ingot",
        count: 1,
    },
];
const STEEL_INPUT: [MachineIngredient; 2] = [
    MachineIngredient {
        item_key: "rustoria:iron_ingot",
        count: 1,
    },
    MachineIngredient {
        item_key: "rustoria:coke",
        count: 1,
    },
];
const PRESS_INPUT: [MachineIngredient; 1] = [MachineIngredient {
    item_key: "rustoria:steel_ingot",
    count: 1,
}];

/// Built-in generator technologies have three upgrade tiers. Ratings are in
/// watts (W); at 20 fixed ticks per second, the numeric per-tick budget equals
/// the average watts delivered during that tick.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GeneratorTier {
    Basic,
    Reinforced,
    Industrial,
}

impl GeneratorTier {
    pub const fn index(self) -> usize {
        match self {
            Self::Basic => 0,
            Self::Reinforced => 1,
            Self::Industrial => 2,
        }
    }
}

/// Environmental input is normalized to 0..=1000 permille. A generator
/// produces no power when its physical source is absent.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GeneratorOperatingInput {
    pub water_flow_permille: u16,
    pub wind_strength_permille: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GeneratorDefinition {
    pub machine: MachineKind,
    pub source: GeneratorSource,
    pub output_by_tier_per_tick: [u32; 3],
    pub max_output_per_tick: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GeneratorSource {
    WaterFlow,
    Wind,
}

impl GeneratorDefinition {
    /// Returns average electrical output in watts (W).
    pub fn output_watts_for(
        &self,
        tier: GeneratorTier,
        input: GeneratorOperatingInput,
    ) -> crate::units::PowerWatts {
        crate::units::PowerWatts(u64::from(self.output_for(tier, input)))
    }

    /// Returns the fixed-tick power budget. Numerically this is also watts
    /// because the simulation advances at exactly 20 ticks per second.
    pub fn output_for(&self, tier: GeneratorTier, input: GeneratorOperatingInput) -> u32 {
        let source = match self.source {
            GeneratorSource::WaterFlow => input.water_flow_permille,
            GeneratorSource::Wind => input.wind_strength_permille,
        };
        if source == 0 {
            return 0;
        }
        let source = u32::from(source.min(1_000));
        let rated = self.output_by_tier_per_tick[tier.index()];
        let scaled = u64::from(rated) * u64::from(source) / 1_000;
        u32::try_from(scaled).unwrap_or(u32::MAX)
    }
}

pub const GENERATOR_DEFINITIONS: [GeneratorDefinition; 2] = [
    GeneratorDefinition {
        machine: MachineKind::WaterWheel,
        source: GeneratorSource::WaterFlow,
        output_by_tier_per_tick: [32, 64, 112],
        max_output_per_tick: 112,
    },
    GeneratorDefinition {
        machine: MachineKind::WindRotor,
        source: GeneratorSource::Wind,
        output_by_tier_per_tick: [24, 56, 104],
        max_output_per_tick: 104,
    },
];

pub fn generator_definition(kind: MachineKind) -> Option<&'static GeneratorDefinition> {
    GENERATOR_DEFINITIONS
        .iter()
        .find(|definition| definition.machine == kind)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StorageDefinition {
    pub machine: MachineKind,
    pub capacity: u64,
    pub max_charge_per_tick: u32,
    pub max_discharge_per_tick: u32,
}

pub const STORAGE_DEFINITIONS: [StorageDefinition; 1] = [StorageDefinition {
    machine: MachineKind::CapacitorBank,
    // 2.4 kWh = 2,400 Wh * 72,000 watt-ticks per Wh at 20 Hz.
    capacity: 172_800_000,
    max_charge_per_tick: 2_400,
    max_discharge_per_tick: 2_400,
}];

pub fn storage_definition(kind: MachineKind) -> Option<&'static StorageDefinition> {
    STORAGE_DEFINITIONS
        .iter()
        .find(|definition| definition.machine == kind)
}

pub const MACHINE_RECIPES: [MachineRecipeDefinition; 10] = [
    MachineRecipeDefinition {
        key: "rustoria:crush_iron_ore",
        machine: MachineKind::OreCrusher,
        ingredients: &CRUSH_IRON,
        output_item: "rustoria:crushed_iron_ore",
        output_count: 2,
        work_ticks: 80,
    },
    MachineRecipeDefinition {
        key: "rustoria:crush_copper_ore",
        machine: MachineKind::OreCrusher,
        ingredients: &CRUSH_COPPER,
        output_item: "rustoria:crushed_copper_ore",
        output_count: 2,
        work_ticks: 80,
    },
    MachineRecipeDefinition {
        key: "rustoria:crush_gold_ore",
        machine: MachineKind::OreCrusher,
        ingredients: &CRUSH_GOLD,
        output_item: "rustoria:crushed_gold_ore",
        output_count: 2,
        work_ticks: 100,
    },
    MachineRecipeDefinition {
        key: "rustoria:make_coke",
        machine: MachineKind::CokeKiln,
        ingredients: &COKE_INPUT,
        output_item: "rustoria:coke",
        output_count: 1,
        work_ticks: 200,
    },
    MachineRecipeDefinition {
        key: "rustoria:smelt_iron",
        machine: MachineKind::AlloySmelter,
        ingredients: &IRON_SMELT,
        output_item: "rustoria:iron_ingot",
        output_count: 1,
        work_ticks: 100,
    },
    MachineRecipeDefinition {
        key: "rustoria:smelt_copper",
        machine: MachineKind::AlloySmelter,
        ingredients: &COPPER_SMELT,
        output_item: "rustoria:copper_ingot",
        output_count: 1,
        work_ticks: 100,
    },
    MachineRecipeDefinition {
        key: "rustoria:smelt_gold",
        machine: MachineKind::AlloySmelter,
        ingredients: &GOLD_SMELT,
        output_item: "rustoria:gold_ingot",
        output_count: 1,
        work_ticks: 120,
    },
    MachineRecipeDefinition {
        key: "rustoria:make_alloy",
        machine: MachineKind::AlloySmelter,
        ingredients: &ALLOY_INPUT,
        output_item: "rustoria:industrial_alloy_ingot",
        output_count: 1,
        work_ticks: 140,
    },
    MachineRecipeDefinition {
        key: "rustoria:make_steel",
        machine: MachineKind::SteelFurnace,
        ingredients: &STEEL_INPUT,
        output_item: "rustoria:steel_ingot",
        output_count: 1,
        work_ticks: 160,
    },
    MachineRecipeDefinition {
        key: "rustoria:press_steel_plate",
        machine: MachineKind::MetalPress,
        ingredients: &PRESS_INPUT,
        output_item: "rustoria:steel_plate",
        output_count: 2,
        work_ticks: 60,
    },
];

pub fn machine_recipe(key: &str) -> Option<&'static MachineRecipeDefinition> {
    MACHINE_RECIPES.iter().find(|recipe| recipe.key == key)
}

/// Iterates the built-in recipes supported by a specific machine.
///
/// The returned definitions are static catalogue data, so callers can build
/// machine selection screens and automation planners without copying recipes
/// or depending on the order of the global recipe catalogue.
pub fn machine_recipes(
    kind: MachineKind,
) -> impl Iterator<Item = &'static MachineRecipeDefinition> {
    MACHINE_RECIPES
        .iter()
        .filter(move |recipe| recipe.machine == kind)
}

pub const MACHINE_DEFINITIONS: [MachineDefinition; 10] = [
    MachineDefinition {
        kind: MachineKind::OreCrusher,
        stable_key: "rustoria:ore_crusher",
        role: MachineRole::Processor,
        footprint: [3, 2, 3],
        input_slots: 2,
        output_slots: 2,
        work_ticks_per_batch: 80,
        power_demand_per_tick: 12,
        power_priority: 4,
    },
    MachineDefinition {
        kind: MachineKind::MetalPress,
        stable_key: "rustoria:metal_press",
        role: MachineRole::Processor,
        footprint: [3, 2, 3],
        input_slots: 2,
        output_slots: 1,
        work_ticks_per_batch: 60,
        power_demand_per_tick: 18,
        power_priority: 5,
    },
    MachineDefinition {
        kind: MachineKind::AlloySmelter,
        stable_key: "rustoria:alloy_smelter",
        role: MachineRole::Processor,
        footprint: [3, 3, 3],
        input_slots: 2,
        output_slots: 1,
        work_ticks_per_batch: 100,
        power_demand_per_tick: 10,
        power_priority: 5,
    },
    MachineDefinition {
        kind: MachineKind::CokeKiln,
        stable_key: "rustoria:coke_kiln",
        role: MachineRole::Processor,
        footprint: [3, 2, 3],
        input_slots: 1,
        output_slots: 2,
        work_ticks_per_batch: 200,
        power_demand_per_tick: 0,
        power_priority: 2,
    },
    MachineDefinition {
        kind: MachineKind::SteelFurnace,
        stable_key: "rustoria:steel_furnace",
        role: MachineRole::Processor,
        footprint: [3, 3, 4],
        input_slots: 2,
        output_slots: 1,
        work_ticks_per_batch: 160,
        power_demand_per_tick: 0,
        power_priority: 6,
    },
    MachineDefinition {
        kind: MachineKind::WaterPump,
        stable_key: "rustoria:water_pump",
        role: MachineRole::FluidHandling,
        footprint: [2, 2, 2],
        input_slots: 0,
        output_slots: 0,
        work_ticks_per_batch: 0,
        power_demand_per_tick: 8,
        power_priority: 3,
    },
    MachineDefinition {
        kind: MachineKind::WindRotor,
        stable_key: "rustoria:wind_rotor",
        role: MachineRole::Generator,
        footprint: [5, 7, 5],
        input_slots: 0,
        output_slots: 0,
        work_ticks_per_batch: 0,
        power_demand_per_tick: 0,
        power_priority: 0,
    },
    MachineDefinition {
        kind: MachineKind::WaterWheel,
        stable_key: "rustoria:water_wheel",
        role: MachineRole::Generator,
        footprint: [5, 4, 3],
        input_slots: 0,
        output_slots: 0,
        work_ticks_per_batch: 0,
        power_demand_per_tick: 0,
        power_priority: 0,
    },
    MachineDefinition {
        kind: MachineKind::CapacitorBank,
        stable_key: "rustoria:capacitor_bank",
        role: MachineRole::Storage,
        footprint: [2, 2, 2],
        input_slots: 0,
        output_slots: 0,
        work_ticks_per_batch: 0,
        power_demand_per_tick: 0,
        power_priority: 0,
    },
    MachineDefinition {
        kind: MachineKind::ConveyorDrive,
        stable_key: "rustoria:conveyor_drive",
        role: MachineRole::Transport,
        footprint: [1, 1, 1],
        input_slots: 0,
        output_slots: 0,
        work_ticks_per_batch: 0,
        power_demand_per_tick: 3,
        power_priority: 2,
    },
];

pub fn machine_definition(kind: MachineKind) -> &'static MachineDefinition {
    MACHINE_DEFINITIONS
        .iter()
        .find(|definition| definition.kind == kind)
        .expect("every built-in machine kind has one definition")
}

/// Catalogue validation failures suitable for build-time checks and diagnostics.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MachineCatalogueIssue {
    DuplicateMachineKey(MachineKind),
    InvalidMachineKey(MachineKind),
    InvalidFootprint(MachineKind),
    InvalidProcessorDuration(MachineKind),
    UnexpectedNonProcessorDuration(MachineKind),
    DuplicateRecipeKey(&'static str),
    InvalidRecipeKey(&'static str),
    InvalidRecipeOutput(&'static str),
    InvalidRecipeIngredient(&'static str),
    RecipeAssignedToNonProcessor(&'static str),
}

/// Checks structural invariants for every built-in machine and recipe.
pub fn validate_machine_catalogue() -> Vec<MachineCatalogueIssue> {
    let mut issues = Vec::new();
    for (index, definition) in MACHINE_DEFINITIONS.iter().enumerate() {
        if !definition.stable_key.starts_with("rustoria:")
            || definition.stable_key.len() <= "rustoria:".len()
        {
            issues.push(MachineCatalogueIssue::InvalidMachineKey(definition.kind));
        }
        if MACHINE_DEFINITIONS[..index]
            .iter()
            .any(|previous| previous.stable_key == definition.stable_key)
        {
            issues.push(MachineCatalogueIssue::DuplicateMachineKey(definition.kind));
        }
        if definition.footprint.iter().any(|dimension| *dimension == 0) {
            issues.push(MachineCatalogueIssue::InvalidFootprint(definition.kind));
        }
        match definition.role {
            MachineRole::Processor if definition.work_ticks_per_batch == 0 => {
                issues.push(MachineCatalogueIssue::InvalidProcessorDuration(
                    definition.kind,
                ));
            }
            MachineRole::Processor => {}
            _ if definition.work_ticks_per_batch != 0 => {
                issues.push(MachineCatalogueIssue::UnexpectedNonProcessorDuration(
                    definition.kind,
                ));
            }
            _ => {}
        }
    }

    for (index, recipe) in MACHINE_RECIPES.iter().enumerate() {
        if !recipe.key.starts_with("rustoria:") || recipe.key.len() <= "rustoria:".len() {
            issues.push(MachineCatalogueIssue::InvalidRecipeKey(recipe.key));
        }
        if MACHINE_RECIPES[..index]
            .iter()
            .any(|previous| previous.key == recipe.key)
        {
            issues.push(MachineCatalogueIssue::DuplicateRecipeKey(recipe.key));
        }
        if !recipe.output_item.starts_with("rustoria:")
            || recipe.output_item.len() <= "rustoria:".len()
            || recipe.output_count == 0
            || recipe.work_ticks == 0
        {
            issues.push(MachineCatalogueIssue::InvalidRecipeOutput(recipe.key));
        }
        if recipe.ingredients.is_empty()
            || recipe.ingredients.iter().any(|ingredient| {
                !ingredient.item_key.starts_with("rustoria:")
                    || ingredient.item_key.len() <= "rustoria:".len()
                    || ingredient.count == 0
            })
        {
            issues.push(MachineCatalogueIssue::InvalidRecipeIngredient(recipe.key));
        }
        if machine_definition(recipe.machine).role != MachineRole::Processor {
            issues.push(MachineCatalogueIssue::RecipeAssignedToNonProcessor(
                recipe.key,
            ));
        }
    }
    issues
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MachineStatus {
    Idle,
    WaitingForInput,
    WaitingForPower,
    OutputBlocked,
    Working,
    OutputReady,
    UnsupportedRole,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MachineTickInput {
    pub has_required_inputs: bool,
    pub has_output_space: bool,
    pub has_power: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MachineTickReport {
    pub status: MachineStatus,
    pub progress_ticks: u32,
    pub total_work_ticks: u32,
    pub batch_completed: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MachineRuntime {
    kind: MachineKind,
    progress_ticks: u32,
    pending_output: bool,
    completed_batches: u64,
    status: MachineStatus,
}

/// Stable in-memory representation of a machine's fixed-tick processing state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MachineRuntimeSnapshot {
    pub kind: MachineKind,
    pub progress_ticks: u32,
    pub pending_output: bool,
    pub completed_batches: u64,
    pub status: MachineStatus,
}

impl MachineRuntime {
    pub fn new(kind: MachineKind) -> Self {
        Self {
            kind,
            progress_ticks: 0,
            pending_output: false,
            completed_batches: 0,
            status: MachineStatus::Idle,
        }
    }

    pub fn kind(&self) -> MachineKind {
        self.kind
    }

    pub fn status(&self) -> MachineStatus {
        self.status
    }

    pub fn progress_ticks(&self) -> u32 {
        self.progress_ticks
    }

    pub fn completed_batches(&self) -> u64 {
        self.completed_batches
    }

    pub fn snapshot(&self) -> MachineRuntimeSnapshot {
        MachineRuntimeSnapshot {
            kind: self.kind,
            progress_ticks: self.progress_ticks,
            pending_output: self.pending_output,
            completed_batches: self.completed_batches,
            status: self.status,
        }
    }

    pub fn from_snapshot(snapshot: MachineRuntimeSnapshot) -> Option<Self> {
        let definition = machine_definition(snapshot.kind);
        let maximum_recipe_ticks = machine_recipes(snapshot.kind)
            .map(|recipe| recipe.work_ticks)
            .max()
            .unwrap_or(definition.work_ticks_per_batch);
        let invalid_non_processor_status = definition.role != MachineRole::Processor
            && !matches!(
                snapshot.status,
                MachineStatus::Idle | MachineStatus::UnsupportedRole
            );
        if snapshot.progress_ticks > maximum_recipe_ticks
            || (snapshot.pending_output
                && (snapshot.progress_ticks != 0
                    || snapshot.completed_batches == 0
                    || snapshot.status != MachineStatus::OutputReady))
            || (!snapshot.pending_output && snapshot.status == MachineStatus::OutputReady)
            || (snapshot.status == MachineStatus::Working && snapshot.progress_ticks == 0)
            || (snapshot.status == MachineStatus::Idle && snapshot.progress_ticks != 0)
            || invalid_non_processor_status
            || (definition.role != MachineRole::Processor
                && (snapshot.progress_ticks != 0 || snapshot.pending_output))
        {
            return None;
        }
        Some(Self {
            kind: snapshot.kind,
            progress_ticks: snapshot.progress_ticks,
            pending_output: snapshot.pending_output,
            completed_batches: snapshot.completed_batches,
            status: snapshot.status,
        })
    }

    /// Advances one fixed machine tick using its default processing duration.
    pub fn tick(&mut self, input: MachineTickInput) -> MachineTickReport {
        self.tick_with_work(input, machine_definition(self.kind).work_ticks_per_batch)
    }

    /// Advances a selected built-in machine recipe. Input consumption and
    /// output insertion remain atomic operations owned by gameplay inventory.
    pub fn tick_recipe(
        &mut self,
        recipe: &'static MachineRecipeDefinition,
        input: MachineTickInput,
    ) -> MachineTickReport {
        let is_registered_recipe =
            machine_recipe(recipe.key).is_some_and(|registered| std::ptr::eq(registered, recipe));
        if !is_registered_recipe || recipe.machine != self.kind || recipe.work_ticks == 0 {
            self.status = MachineStatus::UnsupportedRole;
            return self.report(false, recipe.work_ticks);
        }
        self.tick_with_work(input, recipe.work_ticks)
    }

    fn tick_with_work(
        &mut self,
        input: MachineTickInput,
        total_work_ticks: u32,
    ) -> MachineTickReport {
        let definition = machine_definition(self.kind);
        if definition.role != MachineRole::Processor || total_work_ticks == 0 {
            self.status = MachineStatus::UnsupportedRole;
            return self.report(false, total_work_ticks);
        }
        if self.pending_output {
            self.status = MachineStatus::OutputReady;
            return self.report(false, total_work_ticks);
        }
        if !input.has_required_inputs {
            self.status = MachineStatus::WaitingForInput;
            return self.report(false, total_work_ticks);
        }
        if !input.has_output_space {
            self.status = MachineStatus::OutputBlocked;
            return self.report(false, total_work_ticks);
        }
        if definition.power_demand_per_tick > 0 && !input.has_power {
            self.status = MachineStatus::WaitingForPower;
            return self.report(false, total_work_ticks);
        }

        self.progress_ticks = self.progress_ticks.saturating_add(1);
        if self.progress_ticks >= total_work_ticks {
            self.progress_ticks = 0;
            self.pending_output = true;
            self.completed_batches = self.completed_batches.saturating_add(1);
            self.status = MachineStatus::OutputReady;
            self.report(true, total_work_ticks)
        } else {
            self.status = MachineStatus::Working;
            self.report(false, total_work_ticks)
        }
    }

    /// Called only after the output inventory transaction has committed.
    pub fn acknowledge_output(&mut self) -> bool {
        if !self.pending_output {
            return false;
        }
        self.pending_output = false;
        self.status = MachineStatus::Idle;
        true
    }

    fn report(&self, batch_completed: bool, total_work_ticks: u32) -> MachineTickReport {
        MachineTickReport {
            status: self.status,
            progress_ticks: self.progress_ticks,
            total_work_ticks,
            batch_completed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn powered_input() -> MachineTickInput {
        MachineTickInput {
            has_required_inputs: true,
            has_output_space: true,
            has_power: true,
        }
    }

    #[test]
    fn machine_runtime_snapshot_round_trip_preserves_work_and_pending_output() {
        let recipe = machine_recipe("rustoria:crush_iron_ore").unwrap();
        let mut working = MachineRuntime::new(MachineKind::OreCrusher);
        for _ in 0..17 {
            working.tick_recipe(
                recipe,
                MachineTickInput {
                    has_required_inputs: true,
                    has_output_space: true,
                    has_power: true,
                },
            );
        }
        let restored = MachineRuntime::from_snapshot(working.snapshot()).unwrap();
        assert_eq!(restored, working);

        for _ in 17..recipe.work_ticks {
            working.tick_recipe(
                recipe,
                MachineTickInput {
                    has_required_inputs: true,
                    has_output_space: true,
                    has_power: true,
                },
            );
        }
        assert_eq!(working.status(), MachineStatus::OutputReady);
        let mut pending = MachineRuntime::from_snapshot(working.snapshot()).unwrap();
        assert_eq!(pending, working);
        assert!(pending.acknowledge_output());
    }

    #[test]
    fn machine_runtime_rejects_unregistered_static_recipe_definitions() {
        static UNREGISTERED_RECIPE: MachineRecipeDefinition = MachineRecipeDefinition {
            key: "rustoria:unregistered_recipe",
            machine: MachineKind::OreCrusher,
            ingredients: &[],
            output_item: "rustoria:unregistered_output",
            output_count: 1,
            work_ticks: 1,
        };
        let mut runtime = MachineRuntime::new(MachineKind::OreCrusher);
        let report = runtime.tick_recipe(
            &UNREGISTERED_RECIPE,
            MachineTickInput {
                has_required_inputs: true,
                has_output_space: true,
                has_power: true,
            },
        );
        assert_eq!(report.status, MachineStatus::UnsupportedRole);
        assert_eq!(report.progress_ticks, 0);
        assert_eq!(runtime.completed_batches(), 0);
    }

    #[test]
    fn machine_runtime_snapshot_rejects_inconsistent_pending_output() {
        let mut snapshot = MachineRuntime::new(MachineKind::OreCrusher).snapshot();
        snapshot.pending_output = true;
        snapshot.status = MachineStatus::OutputReady;
        assert!(MachineRuntime::from_snapshot(snapshot).is_none());

        snapshot.completed_batches = 1;
        snapshot.progress_ticks = 1;
        assert!(MachineRuntime::from_snapshot(snapshot).is_none());
    }

    #[test]
    fn catalogue_has_unique_stable_keys_and_valid_footprints() {
        for (index, definition) in MACHINE_DEFINITIONS.iter().enumerate() {
            assert!(definition.stable_key.starts_with("rustoria:"));
            assert!(definition.footprint.iter().all(|dimension| *dimension > 0));
            assert!(MACHINE_DEFINITIONS[index + 1..]
                .iter()
                .all(|other| other.stable_key != definition.stable_key));
        }
    }

    #[test]
    fn built_in_machine_catalogue_passes_reusable_validation() {
        assert!(validate_machine_catalogue().is_empty());
    }

    #[test]
    fn machine_recipes_use_registered_style_stable_keys_and_valid_processors() {
        let mut keys = std::collections::BTreeSet::new();
        for recipe in MACHINE_RECIPES {
            assert!(keys.insert(recipe.key));
            assert!(recipe.key.starts_with("rustoria:"));
            assert!(recipe.output_item.starts_with("rustoria:"));
            assert!(recipe.output_count > 0);
            assert!(recipe.work_ticks > 0);
            assert_eq!(
                machine_definition(recipe.machine).role,
                MachineRole::Processor
            );
            assert!(recipe.ingredients.iter().all(|ingredient| {
                ingredient.item_key.starts_with("rustoria:") && ingredient.count > 0
            }));
        }
    }

    #[test]
    fn generators_have_tiered_source_limited_ratings() {
        let water = generator_definition(MachineKind::WaterWheel).unwrap();
        assert_eq!(water.output_by_tier_per_tick, [32, 64, 112]);
        assert_eq!(
            water.output_for(
                GeneratorTier::Industrial,
                GeneratorOperatingInput::default(),
            ),
            0
        );
        assert_eq!(
            water.output_for(
                GeneratorTier::Industrial,
                GeneratorOperatingInput {
                    water_flow_permille: 500,
                    wind_strength_permille: 0,
                },
            ),
            56
        );
        let wind = generator_definition(MachineKind::WindRotor).unwrap();
        assert_eq!(wind.output_by_tier_per_tick, [24, 56, 104]);
        assert_eq!(
            wind.output_for(
                GeneratorTier::Reinforced,
                GeneratorOperatingInput {
                    water_flow_permille: 0,
                    wind_strength_permille: 1_000,
                },
            ),
            56
        );
        assert!(generator_definition(MachineKind::OreCrusher).is_none());
        let storage = storage_definition(MachineKind::CapacitorBank).unwrap();
        assert_eq!(storage.capacity, 172_800_000);
        assert_eq!(storage.max_charge_per_tick, 2_400);
        assert_eq!(storage.max_discharge_per_tick, 2_400);
    }

    #[test]
    fn machine_recipe_catalogue_can_be_queried_by_machine() {
        let crusher_recipes: Vec<_> = machine_recipes(MachineKind::OreCrusher).collect();
        assert_eq!(crusher_recipes.len(), 3);
        assert!(crusher_recipes
            .iter()
            .all(|recipe| recipe.machine == MachineKind::OreCrusher));
        assert_eq!(
            machine_recipes(MachineKind::MetalPress)
                .map(|recipe| recipe.key)
                .collect::<Vec<_>>(),
            vec!["rustoria:press_steel_plate"]
        );
        assert_eq!(machine_recipes(MachineKind::WaterWheel).count(), 0);
    }

    #[test]
    fn selected_recipe_controls_machine_work_duration() {
        let recipe = machine_recipe("rustoria:press_steel_plate").unwrap();
        let mut machine = MachineRuntime::new(MachineKind::MetalPress);
        for _ in 0..recipe.work_ticks - 1 {
            assert!(!machine.tick_recipe(recipe, powered_input()).batch_completed);
        }
        assert!(machine.tick_recipe(recipe, powered_input()).batch_completed);
    }

    #[test]
    fn electrically_powered_machine_waits_without_power() {
        let mut machine = MachineRuntime::new(MachineKind::OreCrusher);
        let report = machine.tick(MachineTickInput {
            has_required_inputs: true,
            has_output_space: true,
            has_power: false,
        });
        assert_eq!(report.status, MachineStatus::WaitingForPower);
        assert_eq!(report.progress_ticks, 0);
    }

    #[test]
    fn thermal_coke_kiln_can_run_without_electricity() {
        let mut machine = MachineRuntime::new(MachineKind::CokeKiln);
        let mut input = powered_input();
        input.has_power = false;
        let report = machine.tick(input);
        assert_eq!(report.status, MachineStatus::Working);
        assert_eq!(report.progress_ticks, 1);
    }

    #[test]
    fn missing_inputs_and_full_output_pause_progress() {
        let mut machine = MachineRuntime::new(MachineKind::MetalPress);
        let no_inputs = machine.tick(MachineTickInput {
            has_required_inputs: false,
            has_output_space: true,
            has_power: true,
        });
        assert_eq!(no_inputs.status, MachineStatus::WaitingForInput);
        let no_space = machine.tick(MachineTickInput {
            has_required_inputs: true,
            has_output_space: false,
            has_power: true,
        });
        assert_eq!(no_space.status, MachineStatus::OutputBlocked);
        assert_eq!(machine.progress_ticks(), 0);
    }

    #[test]
    fn completed_batch_waits_for_output_commit_before_restarting() {
        let mut machine = MachineRuntime::new(MachineKind::MetalPress);
        let mut completed = false;
        for _ in 0..60 {
            completed = machine.tick(powered_input()).batch_completed;
        }
        assert!(completed);
        assert_eq!(machine.status(), MachineStatus::OutputReady);
        assert_eq!(machine.completed_batches(), 1);
        assert!(!machine.tick(powered_input()).batch_completed);
        assert!(machine.acknowledge_output());
        assert_eq!(machine.status(), MachineStatus::Idle);
        assert_eq!(machine.tick(powered_input()).progress_ticks, 1);
    }

    #[test]
    fn non_processor_machines_do_not_run_processing_work() {
        let mut machine = MachineRuntime::new(MachineKind::WindRotor);
        let report = machine.tick(powered_input());
        assert_eq!(report.status, MachineStatus::UnsupportedRole);
        assert_eq!(report.progress_ticks, 0);
    }
}
