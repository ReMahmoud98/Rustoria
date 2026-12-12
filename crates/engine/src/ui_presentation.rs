//! Rust-owned text presentation for the built-in HUD, inventory and crafting grid.

use rustoria_content_registry::items::CRAFTING_INVENTORY_SLOTS as INVENTORY_SLOTS;
use rustoria_content_registry::items::{base_presentation_label, CRAFTING_GRID_SLOTS};
use rustoria_content_registry::villages::{Profession, VillagerActivity};
use rustoria_gameplay::inventory::HOTBAR_SLOTS;

/// Rust-owned copy for the built-in villager delivery objective.
pub const VILLAGER_QUEST_OBJECTIVE_LABEL: &str = "Delivery quest: bring 3 logs · reward: 2 bread";

pub const fn villager_profession_label(profession: Profession) -> &'static str {
    match profession {
        Profession::Farmer => "Farmer",
        Profession::Fisher => "Fisher",
        Profession::Shepherd => "Shepherd",
        Profession::Fletcher => "Fletcher",
        Profession::Librarian => "Librarian",
        Profession::Cartographer => "Cartographer",
        Profession::Cleric => "Cleric",
        Profession::Armorer => "Armorer",
        Profession::Weaponsmith => "Weaponsmith",
        Profession::Toolsmith => "Toolsmith",
        Profession::Butcher => "Butcher",
        Profession::Leatherworker => "Leatherworker",
        Profession::Mason => "Mason",
        Profession::None => "Villager",
    }
}

pub const fn villager_activity_label(activity: VillagerActivity) -> &'static str {
    match activity {
        VillagerActivity::Idle => "Idle",
        VillagerActivity::FollowingPlayer => "Following you",
        VillagerActivity::WaitingAtHome => "Staying at home",
        VillagerActivity::Working => "Working",
        VillagerActivity::Trading => "Trading",
        VillagerActivity::QuestAvailable => "Quest available",
        VillagerActivity::QuestAccepted => "Quest accepted",
        VillagerActivity::Gathering => "Gathering",
        VillagerActivity::DefendingVillage => "Defending",
    }
}

/// Platform-neutral gravity identifiers used by the Android view adapter.
pub const HUD_GRAVITY_BOTTOM_RIGHT: i32 = 0;
pub const HUD_GRAVITY_TOP_RIGHT: i32 = 1;
pub const HUD_ACTION_DESCRIPTOR_STRIDE: usize = 5;

/// Ordered records: action id, gravity id, right margin dp, bottom margin dp, top margin dp.
pub const HUD_ACTION_DESCRIPTORS: [i32; 35] = [
    0,
    HUD_GRAVITY_BOTTOM_RIGHT,
    20,
    20,
    0, // jump
    1,
    HUD_GRAVITY_BOTTOM_RIGHT,
    100,
    20,
    0, // mine
    2,
    HUD_GRAVITY_BOTTOM_RIGHT,
    180,
    20,
    0, // place
    3,
    HUD_GRAVITY_TOP_RIGHT,
    100,
    0,
    82, // pause
    4,
    HUD_GRAVITY_TOP_RIGHT,
    20,
    0,
    82, // inventory
    5,
    HUD_GRAVITY_TOP_RIGHT,
    180,
    0,
    82, // resume
    6,
    HUD_GRAVITY_BOTTOM_RIGHT,
    260,
    20,
    0, // use selected throwable
];

/// Labels are index-aligned with HUD_ACTION_DESCRIPTORS.
pub const HUD_ACTION_LABELS: [&str; 7] = ["JUMP", "MINE", "PLACE", "PAUSE", "BAG", "PLAY", "USE"];

/// Static built-in HUD labels: inventory, crafting, output, return, pause panel, banner.
pub const HUD_STATIC_LABELS: [&str; 50] = [
    "INVENTORY",
    "CRAFTING",
    "OUTPUT",
    "RETURN",
    "PAUSED",
    "RUSTORIA · RUST PLAYER SESSION · GLES2\nLeft finger: move · second finger: look · JUMP button",
    "ITEMS",
    "Base-game item browser",
    "Close",
    "Search item keys",
    "Search",
    "All",
    "Blocks",
    "Tools",
    "Items",
    "Previous",
    "Next",
    "Talk",
    "Follow",
    "Stay",
    "Directions",
    "Offer",
    "Accept",
    "Deliver",
    VILLAGER_QUEST_OBJECTIVE_LABEL,
    "Villager",
    "Nearby villager",
    "Select Villager to inspect someone nearby.",
    "Looking for a registered villager…",
    "No registered villager within 4 blocks.",
    "Villager data is unavailable.",
    "Bring 3 logs and make room for 2 bread before delivery.",
    "Inspect a nearby villager first.",
    "Move closer and inspect the villager again.",
    "That interaction is not available right now.",
    "Unknown quest action.",
    "The villager is no longer available.",
    "Propose",
    "Accept",
    "Cancel",
    "Divorce",
    "That marriage action is not available right now.",
    "Resume",
    "Save now",
    "Your world saves automatically when you pause or leave.",
    "Saving world…",
    "A save is already running or could not be started.",
    "Stack could not be moved into crafting.",
    "Crafting stack could not be moved.",
    "Stack could not be moved.",
];

/// Canonical HUD palette and typography used by the Android view adapter.
/// Colors are Android-compatible ARGB integers; font sizes are sp.
pub const HUD_STYLE_METRICS: [i32; 24] = [
    0xFF0A0F18_u32 as i32, // root background
    0xFFF3F7FC_u32 as i32, // primary text
    0xFFEFF5FA_u32 as i32, // heading text
    0xFFE0E8F0_u32 as i32, // telemetry text
    0xAA182435_u32 as i32, // control fill
    0xFF71859A_u32 as i32, // panel/control border
    0xFF8A5A24_u32 as i32, // inventory selection fill
    0xFFFFE0A3_u32 as i32, // inventory selection border
    0xDD315F83_u32 as i32, // selected control fill
    0xFFF4F8FC_u32 as i32, // selected control border
    0xEE0A1422_u32 as i32, // panel fill
    0xFFFFD9A0_u32 as i32, // close/action accent
    0xFF9BAABD_u32 as i32, // input hint
    0xFFE6EEF7_u32 as i32, // category label
    0xFFB9C7D8_u32 as i32, // status label
    0xFFEAF0F7_u32 as i32, // item row
    0xF2FFFFFF_u32 as i32, // crosshair
    10,                    // small text
    11,                    // body text
    12,                    // button text
    14,                    // section text
    15,                    // title text
    16,                    // pause title text
    24,                    // crosshair text
];

/// Persistent Rust-owned navigation state for the built-in item browser.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ItemBrowserState {
    query: String,
    category: u8,
    offset: usize,
    page_size: usize,
    open: bool,
}

impl ItemBrowserState {
    pub const MAX_QUERY_CHARS: usize = 96;
    pub const MAX_PAGE_SIZE: usize = 64;

    pub fn set_open(&mut self, open: bool) {
        self.open = open;
    }

    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Applies UI intent and clamps the current page against the latest result count.
    /// Category -1 preserves the current category; -2 navigation resets to page zero.
    pub fn update(
        &mut self,
        query: &str,
        category: Option<u8>,
        navigation: i32,
        page_size: usize,
        total_matches: usize,
    ) -> (String, u8, usize, usize) {
        let normalized_query: String = query.chars().take(Self::MAX_QUERY_CHARS).collect();
        let mut changed = normalized_query != self.query;
        if changed {
            self.query = normalized_query;
        }
        if let Some(category) = category.filter(|value| *value <= 3) {
            if self.category != category {
                self.category = category;
                changed = true;
            }
        }
        let page_size = page_size.clamp(1, Self::MAX_PAGE_SIZE);
        if self.page_size != page_size {
            self.page_size = page_size;
            changed = true;
        }
        if changed || navigation == -2 {
            self.offset = 0;
        } else {
            match navigation {
                -1 => self.offset = self.offset.saturating_sub(page_size),
                1 => self.offset = self.offset.saturating_add(page_size),
                _ => {}
            }
        }
        let last_page = total_matches
            .saturating_sub(1)
            .checked_div(page_size)
            .unwrap_or(0)
            .saturating_mul(page_size);
        self.offset = self.offset.min(last_page);
        (
            self.query.clone(),
            self.category,
            self.offset,
            self.page_size,
        )
    }

    pub fn reset(&mut self) {
        self.offset = 0;
    }
}

/// Rust-owned two-tap inventory selection policy. Android only forwards slot taps.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct InventorySelection {
    selected: Option<usize>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InventoryTap {
    Selected(usize),
    Activate { source: usize, destination: usize },
    Invalid,
}

/// Rust-owned source selection for moving a crafting-grid stack back to inventory.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CraftingSelection {
    selected: Option<usize>,
}

impl CraftingSelection {
    pub fn select(&mut self, slot: usize, slot_count: usize) -> bool {
        if slot >= slot_count {
            return false;
        }
        self.selected = Some(slot);
        true
    }

    pub fn clear(&mut self) {
        self.selected = None;
    }

    pub const fn selected(&self) -> Option<usize> {
        self.selected
    }
}

impl InventorySelection {
    pub fn tap(&mut self, slot: usize, slot_count: usize) -> InventoryTap {
        if slot >= slot_count {
            return InventoryTap::Invalid;
        }
        match self.selected.take() {
            None => {
                self.selected = Some(slot);
                InventoryTap::Selected(slot)
            }
            Some(source) => InventoryTap::Activate {
                source,
                destination: slot,
            },
        }
    }

    pub fn clear(&mut self) {
        self.selected = None;
    }

    pub const fn selected(&self) -> Option<usize> {
        self.selected
    }
}

/// Formats one stable content index/count pair without exposing item rules to Android.
fn format_item_stack(presentation_index: i32, count: i32, empty_label: &str) -> String {
    if presentation_index <= 0 || count <= 0 {
        return empty_label.to_owned();
    }
    let label = u16::try_from(presentation_index)
        .ok()
        .and_then(base_presentation_label)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("#{presentation_index}"));
    format!("{label}\n{count}")
}

/// Decodes the compact HUD flags into platform-neutral presentation values.
///
/// Result order: selected hotbar slot, paused, inventory open, crosshair visible,
/// hotbar visible. All booleans are encoded as 0 or 1.
pub fn hud_metadata(state: &[i32]) -> Option<[i32; 5]> {
    if state.len() < INVENTORY_SLOTS * 2 + 2 {
        return None;
    }
    let flags = state[1 + INVENTORY_SLOTS * 2];
    Some([
        state[0].clamp(0, HOTBAR_SLOTS.saturating_sub(1) as i32),
        i32::from(flags & 1 != 0),
        i32::from(flags & 2 != 0),
        i32::from(flags & 4 != 0),
        i32::from(flags & 8 != 0),
    ])
}

/// Reports whether the crafting result slot contains a usable output stack.
pub fn crafting_output_available(state: &[i32]) -> Option<bool> {
    if state.len() < CRAFTING_GRID_SLOTS * 2 + 2 {
        return None;
    }
    Some(state[CRAFTING_GRID_SLOTS * 2 + 1] > 0)
}

/// Returns hotbar labels followed by the inventory-panel labels.
pub fn format_hud_labels(state: &[i32]) -> Option<Vec<String>> {
    if state.len() < INVENTORY_SLOTS * 2 + 2 {
        return None;
    }
    let mut labels = Vec::with_capacity(HOTBAR_SLOTS + INVENTORY_SLOTS);
    for slot in 0..HOTBAR_SLOTS {
        let item = state[1 + slot * 2];
        let count = state[2 + slot * 2];
        labels.push(format_item_stack(item, count, &(slot + 1).to_string()));
    }
    for slot in 0..INVENTORY_SLOTS {
        let item = state[1 + slot * 2];
        let count = state[2 + slot * 2];
        labels.push(format_item_stack(item, count, &(slot + 1).to_string()));
    }
    Some(labels)
}

/// Returns the crafting-cell labels followed by the recipe output label.
pub fn format_crafting_labels(state: &[i32]) -> Option<Vec<String>> {
    if state.len() < CRAFTING_GRID_SLOTS * 2 + 2 {
        return None;
    }
    let mut labels = Vec::with_capacity(CRAFTING_GRID_SLOTS + 1);
    for slot in 0..CRAFTING_GRID_SLOTS {
        let item = state[slot * 2];
        let count = state[slot * 2 + 1];
        labels.push(format_item_stack(item, count, "·"));
    }
    labels.push(format_item_stack(
        state[CRAFTING_GRID_SLOTS * 2],
        state[CRAFTING_GRID_SLOTS * 2 + 1],
        "OUTPUT",
    ));
    Some(labels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn villager_presentation_labels_cover_every_registered_profession_and_activity() {
        let professions = [
            Profession::None,
            Profession::Farmer,
            Profession::Fisher,
            Profession::Shepherd,
            Profession::Fletcher,
            Profession::Librarian,
            Profession::Cartographer,
            Profession::Cleric,
            Profession::Armorer,
            Profession::Weaponsmith,
            Profession::Toolsmith,
            Profession::Butcher,
            Profession::Leatherworker,
            Profession::Mason,
        ];
        assert!(professions
            .into_iter()
            .all(|profession| !villager_profession_label(profession).is_empty()));

        let activities = [
            VillagerActivity::Idle,
            VillagerActivity::FollowingPlayer,
            VillagerActivity::WaitingAtHome,
            VillagerActivity::Working,
            VillagerActivity::Trading,
            VillagerActivity::QuestAvailable,
            VillagerActivity::QuestAccepted,
            VillagerActivity::Gathering,
            VillagerActivity::DefendingVillage,
        ];
        assert!(activities
            .into_iter()
            .all(|activity| !villager_activity_label(activity).is_empty()));
        assert!(!VILLAGER_QUEST_OBJECTIVE_LABEL.is_empty());
    }

    #[test]
    fn hud_static_labels_cover_the_item_browser_adapter() {
        assert_eq!(HUD_STATIC_LABELS.len(), 50);
        assert_eq!(HUD_STATIC_LABELS[6], "ITEMS");
        assert_eq!(HUD_STATIC_LABELS[7], "Base-game item browser");
        assert_eq!(HUD_STATIC_LABELS[8], "Close");
        assert_eq!(HUD_STATIC_LABELS[9], "Search item keys");
        assert_eq!(HUD_STATIC_LABELS[10], "Search");
        assert_eq!(
            &HUD_STATIC_LABELS[11..17],
            &["All", "Blocks", "Tools", "Items", "Previous", "Next"]
        );
        assert_eq!(
            &HUD_STATIC_LABELS[17..24],
            &[
                "Talk",
                "Follow",
                "Stay",
                "Directions",
                "Offer",
                "Accept",
                "Deliver"
            ]
        );
        assert_eq!(HUD_STATIC_LABELS[24], VILLAGER_QUEST_OBJECTIVE_LABEL);
        assert_eq!(HUD_STATIC_LABELS[25], "Villager");
        assert_eq!(HUD_STATIC_LABELS[26], "Nearby villager");
        assert_eq!(
            &HUD_STATIC_LABELS[37..41],
            &["Propose", "Accept", "Cancel", "Divorce"]
        );
        assert_eq!(
            HUD_STATIC_LABELS[41],
            "That marriage action is not available right now."
        );
        assert_eq!(
            &HUD_STATIC_LABELS[42..45],
            &[
                "Resume",
                "Save now",
                "Your world saves automatically when you pause or leave."
            ]
        );
        assert_eq!(HUD_STATIC_LABELS[45], "Saving world…");
        assert_eq!(
            HUD_STATIC_LABELS[46],
            "A save is already running or could not be started."
        );
        assert_eq!(
            &HUD_STATIC_LABELS[47..50],
            &[
                "Stack could not be moved into crafting.",
                "Crafting stack could not be moved.",
                "Stack could not be moved."
            ]
        );
        assert_eq!(
            HUD_STATIC_LABELS[31],
            "Bring 3 logs and make room for 2 bread before delivery."
        );
        assert_eq!(
            HUD_STATIC_LABELS[36],
            "The villager is no longer available."
        );
    }

    #[test]
    fn hud_style_palette_and_typography_contract_is_complete() {
        assert_eq!(HUD_STYLE_METRICS.len(), 24);
        assert!(HUD_STYLE_METRICS[..17].iter().all(|value| *value != 0));
        assert!(HUD_STYLE_METRICS[17..].iter().all(|value| *value > 0));
        assert!(HUD_STYLE_METRICS[17] < HUD_STYLE_METRICS[23]);
    }

    #[test]
    fn hud_action_descriptors_and_labels_have_stable_matching_order() {
        assert_eq!(
            HUD_ACTION_DESCRIPTORS.len(),
            HUD_ACTION_LABELS.len() * HUD_ACTION_DESCRIPTOR_STRIDE
        );
        assert_eq!(HUD_ACTION_DESCRIPTORS[0], 0);
        assert_eq!(HUD_ACTION_DESCRIPTORS[HUD_ACTION_DESCRIPTOR_STRIDE], 1);
        assert_eq!(HUD_ACTION_LABELS[0], "JUMP");
        assert_eq!(HUD_ACTION_LABELS[5], "PLAY");
        assert_eq!(HUD_ACTION_LABELS[6], "USE");
        assert!(HUD_ACTION_DESCRIPTORS
            .chunks_exact(HUD_ACTION_DESCRIPTOR_STRIDE)
            .all(|row| {
                row[0] >= 0
                    && (row[1] == HUD_GRAVITY_BOTTOM_RIGHT || row[1] == HUD_GRAVITY_TOP_RIGHT)
                    && row[2..].iter().all(|value| *value >= 0)
            }));
    }

    #[test]
    fn hud_metadata_clamps_selection_and_decodes_visibility_flags() {
        let mut state = vec![0; INVENTORY_SLOTS * 2 + 2];
        state[0] = i32::MAX;
        state[1 + INVENTORY_SLOTS * 2] = 0b1101;
        assert_eq!(
            hud_metadata(&state),
            Some([HOTBAR_SLOTS as i32 - 1, 1, 0, 1, 1])
        );
        state[0] = -1;
        assert_eq!(hud_metadata(&state).unwrap()[0], 0);
    }

    #[test]
    fn crafting_output_availability_uses_rust_stack_count() {
        let mut state = vec![0; CRAFTING_GRID_SLOTS * 2 + 2];
        assert_eq!(crafting_output_available(&state), Some(false));
        state[CRAFTING_GRID_SLOTS * 2 + 1] = 1;
        assert_eq!(crafting_output_available(&state), Some(true));
    }

    #[test]
    fn hud_labels_format_stacks_and_empty_slot_numbers() {
        let mut state = vec![0; INVENTORY_SLOTS * 2 + 2];
        state[1] = 1;
        state[2] = 3;
        let labels = format_hud_labels(&state).unwrap();
        assert_eq!(labels.len(), HOTBAR_SLOTS + INVENTORY_SLOTS);
        assert_eq!(
            labels[0],
            format!("{}\n3", base_presentation_label(1).unwrap())
        );
        assert_eq!(labels[1], "2");
        assert_eq!(labels[HOTBAR_SLOTS], labels[0]);
    }

    #[test]
    fn crafting_labels_keep_empty_cells_and_output_fallbacks() {
        let mut state = vec![0; CRAFTING_GRID_SLOTS * 2 + 2];
        state[0] = 1;
        state[1] = 2;
        let labels = format_crafting_labels(&state).unwrap();
        assert_eq!(labels.len(), CRAFTING_GRID_SLOTS + 1);
        assert_eq!(
            labels[0],
            format!("{}\n2", base_presentation_label(1).unwrap())
        );
        assert_eq!(labels[1], "·");
        assert_eq!(labels[CRAFTING_GRID_SLOTS], "OUTPUT");
    }

    #[test]
    fn inventory_selection_owns_two_tap_swap_and_same_slot_split_intent() {
        let mut selection = InventorySelection::default();
        assert_eq!(selection.tap(2, INVENTORY_SLOTS), InventoryTap::Selected(2));
        assert_eq!(selection.selected(), Some(2));
        assert_eq!(
            selection.tap(5, INVENTORY_SLOTS),
            InventoryTap::Activate {
                source: 2,
                destination: 5
            }
        );
        assert_eq!(selection.selected(), None);
        assert_eq!(selection.tap(4, INVENTORY_SLOTS), InventoryTap::Selected(4));
        assert_eq!(
            selection.tap(4, INVENTORY_SLOTS),
            InventoryTap::Activate {
                source: 4,
                destination: 4
            }
        );
        assert_eq!(
            selection.tap(INVENTORY_SLOTS, INVENTORY_SLOTS),
            InventoryTap::Invalid
        );
        assert_eq!(selection.selected(), None);
    }

    #[test]
    fn inventory_selection_can_be_cleared_when_panel_closes() {
        let mut selection = InventorySelection::default();
        assert_eq!(selection.tap(1, INVENTORY_SLOTS), InventoryTap::Selected(1));
        selection.clear();
        assert_eq!(selection.selected(), None);
        assert_eq!(selection.tap(2, INVENTORY_SLOTS), InventoryTap::Selected(2));
    }

    #[test]
    fn crafting_selection_rejects_out_of_range_and_can_be_replaced() {
        let mut selection = CraftingSelection::default();
        assert!(!selection.select(CRAFTING_GRID_SLOTS, CRAFTING_GRID_SLOTS));
        assert_eq!(selection.selected(), None);
        assert!(selection.select(3, CRAFTING_GRID_SLOTS));
        assert_eq!(selection.selected(), Some(3));
        assert!(selection.select(7, CRAFTING_GRID_SLOTS));
        assert_eq!(selection.selected(), Some(7));
        selection.clear();
        assert_eq!(selection.selected(), None);
    }

    #[test]
    fn item_browser_navigation_is_rust_owned_and_clamped_to_available_pages() {
        let mut state = ItemBrowserState::default();
        assert_eq!(
            state.update("ore", Some(1), -2, 32, 70),
            ("ore".to_owned(), 1, 0, 32)
        );
        assert_eq!(
            state.update("ore", None, 1, 32, 70),
            ("ore".to_owned(), 1, 32, 32)
        );
        assert_eq!(
            state.update("ore", None, 1, 32, 70),
            ("ore".to_owned(), 1, 64, 32)
        );
        assert_eq!(
            state.update("ore", None, 1, 32, 70),
            ("ore".to_owned(), 1, 64, 32)
        );
        assert_eq!(
            state.update("ore", None, -1, 32, 70),
            ("ore".to_owned(), 1, 32, 32)
        );
        assert_eq!(
            state.update("stone", None, 0, 32, 12),
            ("stone".to_owned(), 1, 0, 32)
        );
        assert_eq!(
            state.update("stone", Some(3), 0, 32, 12),
            ("stone".to_owned(), 3, 0, 32)
        );
    }

    #[test]
    fn item_browser_limits_query_and_page_size_without_overflow() {
        let mut state = ItemBrowserState::default();
        let query = "x".repeat(ItemBrowserState::MAX_QUERY_CHARS + 20);
        let (normalized, category, offset, page_size) =
            state.update(&query, Some(0), -2, usize::MAX, usize::MAX);
        assert_eq!(normalized.len(), ItemBrowserState::MAX_QUERY_CHARS);
        assert_eq!(category, 0);
        assert_eq!(offset, 0);
        assert_eq!(page_size, ItemBrowserState::MAX_PAGE_SIZE);
        let (_, _, next_offset, _) = state.update(&normalized, None, 1, usize::MAX, usize::MAX);
        assert_eq!(next_offset, ItemBrowserState::MAX_PAGE_SIZE);
    }

    #[test]
    fn item_browser_open_state_is_owned_by_rust_and_defaults_closed() {
        let mut state = ItemBrowserState::default();
        assert!(!state.is_open());
        state.set_open(true);
        assert!(state.is_open());
        state.set_open(false);
        assert!(!state.is_open());
    }

    #[test]
    fn presentation_rejects_truncated_state_buffers() {
        assert!(format_hud_labels(&[0; 8]).is_none());
        assert!(format_crafting_labels(&[0; 8]).is_none());
    }
}
