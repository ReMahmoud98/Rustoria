//! Rust-owned gameplay frame coordinator.
//!
//! Android forwards raw touch/button events. This module owns overlay state,
//! input gating, simulation stepping, hotbar selection and edge-triggered
//! block interactions so the platform layer never implements game rules.

#![forbid(unsafe_code)]

use crate::{
    controls::{map_touch_frame, HudState, InteractionIntent, TouchFrame, TouchSettings},
    entities::EntityId,
    inventory::{ItemStack, INVENTORY_SLOTS},
    projectiles::{
        ProjectileId, ProjectileImpact, ProjectileSnapshot, ProjectileSpawnError,
        ProjectileTickReport,
    },
    session::{GameSession, InteractionError},
    Block, BlockHit, GameplayWorldAccess, PlayerState, Vec3, MAX_INTERACTION_DISTANCE,
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GameFrameInput {
    pub touch: TouchFrame,
    pub pause_pressed: bool,
    pub inventory_pressed: bool,
    pub resume_pressed: bool,
    pub hotbar_slot: Option<usize>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InteractionOutcome {
    Mined(Block),
    Placed([i32; 3]),
    Attacked(EntityId, u8),
    Collected(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InteractionFailure {
    Mine(InteractionError),
    Place(InteractionError),
    Combat(rustoria_content_registry::items::ItemRegistryError),
    Pickup(rustoria_content_registry::items::ItemRegistryError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InteractionResult {
    Success(InteractionOutcome),
    Failed(InteractionFailure),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameFrameReport {
    pub tick_number: u64,
    pub player: PlayerState,
    pub target: Option<BlockHit>,
    pub hud: HudState,
    pub world_input_enabled: bool,
    pub simulation_advanced: bool,
    pub interaction: Option<InteractionResult>,
    pub selected_hotbar: usize,
    pub inventory: [ItemStack; INVENTORY_SLOTS],
    /// Renderer-facing stable item index/count pairs; index zero denotes an empty slot.
    pub item_inventory: [(u16, u16); rustoria_content_registry::items::CRAFTING_INVENTORY_SLOTS],
    /// False when a legacy inventory contains content without a safe built-in item binding.
    pub item_inventory_valid: bool,
    /// Remaining durability for each stable-key inventory slot; zero means not a tool or empty.
    pub item_durability: [u16; rustoria_content_registry::items::CRAFTING_INVENTORY_SLOTS],
    /// Normalized progress toward breaking the currently targeted block (0..=1).
    pub mining_progress: f32,
}

/// Coordinates one authoritative local gameplay session on the Rust owner thread.
pub struct GameplayController {
    session: GameSession,
    hud: HudState,
    touch_settings: TouchSettings,
    mine_was_down: bool,
    place_was_down: bool,
    mine_entity_action_consumed: bool,
    mining_target: Option<([i32; 3], Block)>,
    mining_progress: f32,
}

impl GameplayController {
    pub fn new(session: GameSession) -> Self {
        Self {
            session,
            hud: HudState::gameplay_default(),
            touch_settings: TouchSettings::default(),
            mine_was_down: false,
            place_was_down: false,
            mine_entity_action_consumed: false,
            mining_target: None,
            mining_progress: 0.0,
        }
    }

    pub fn session(&self) -> &GameSession {
        &self.session
    }

    pub fn session_mut(&mut self) -> &mut GameSession {
        &mut self.session
    }

    pub fn hud(&self) -> HudState {
        self.hud
    }

    /// Clears transient inventory UI and held gameplay actions without changing pause state.
    pub fn reset_transient_ui_state(&mut self) {
        if !self.hud.pause_open {
            self.hud.close_overlay();
        }
        self.mine_was_down = false;
        self.place_was_down = false;
        self.mine_entity_action_consumed = false;
        self.mining_target = None;
        self.mining_progress = 0.0;
    }

    pub fn set_touch_settings(&mut self, settings: TouchSettings) {
        self.touch_settings = settings.validate();
    }
    /// Launches a built-in projectile from the player's eye along the current
    /// view direction. The caller supplies the compiled entity registry and
    /// projectile content key; no external content or mod loader is involved.
    pub fn launch_projectile(
        &mut self,
        registry: &rustoria_content_registry::EntityRegistry,
        key: &rustoria_content_registry::ContentKey,
        speed: f32,
    ) -> Result<ProjectileId, ProjectileSpawnError> {
        if !speed.is_finite() || speed <= 0.0 || speed > 100.0 {
            return Err(ProjectileSpawnError::InvalidVelocity);
        }
        let player = self.session.player();
        let direction = player.look_direction();
        let origin = player.eye_position();
        let position = Vec3::new(
            origin.x + direction.x * 0.7,
            origin.y + direction.y * 0.7,
            origin.z + direction.z * 0.7,
        );
        let velocity = Vec3::new(
            direction.x * speed,
            direction.y * speed,
            direction.z * speed,
        );
        self.session
            .spawn_projectile(registry, key, position, velocity, None)
    }

    /// Advances transient projectiles against the same world and entity manager
    /// used by this gameplay session. Call from the simulation owner thread.
    pub fn advance_projectiles(
        &mut self,
        world: &rustoria_world::World,
        delta_seconds: f32,
    ) -> (ProjectileTickReport, Vec<ProjectileImpact>) {
        self.session.advance_projectiles(world, delta_seconds)
    }

    pub fn projectile_snapshots(&self) -> Vec<ProjectileSnapshot> {
        self.session.projectile_snapshots()
    }

    pub fn clear_projectiles(&mut self) {
        self.session.clear_projectiles();
    }

    /// Applies one platform input snapshot and advances the fixed-step game.
    ///
    /// Mining/placing are edge-triggered to avoid applying a destructive action
    /// on every rendered frame while a touch remains held. A held action while
    /// an overlay is open is consumed and cannot fire unexpectedly on resume.
    pub fn frame(&mut self, input: GameFrameInput, delta_seconds: f32) -> GameFrameReport {
        if input.resume_pressed {
            self.hud.close_overlay();
        } else if input.pause_pressed {
            self.hud.open_pause();
        } else if input.inventory_pressed {
            self.hud.toggle_inventory();
        }

        if let Some(slot) = input.hotbar_slot {
            let _ = self.hud.select_hotbar(self.session.inventory_mut(), slot);
        }

        let mapped = map_touch_frame(input.touch, self.touch_settings);
        let mine_pressed = input.touch.mine && !self.mine_was_down;
        let place_pressed = input.touch.place && !self.place_was_down;
        self.mine_was_down = input.touch.mine;
        self.place_was_down = input.touch.place;

        let world_input_enabled = self.hud.accepts_world_input();
        let previous_tick = self.session.tick_number();
        let mut interaction = None;

        if world_input_enabled {
            self.session.tick(mapped.player, delta_seconds);
            let interaction_intent = if mine_pressed {
                InteractionIntent::Mine
            } else if place_pressed {
                InteractionIntent::Place
            } else {
                InteractionIntent::None
            };
            interaction = match interaction_intent {
                InteractionIntent::Mine => {
                    Some(match self.session.mine_target(MAX_INTERACTION_DISTANCE) {
                        Ok(block) => InteractionResult::Success(InteractionOutcome::Mined(block)),
                        Err(error) => InteractionResult::Failed(InteractionFailure::Mine(error)),
                    })
                }
                InteractionIntent::Place => Some(
                    match self.session.place_selected(MAX_INTERACTION_DISTANCE) {
                        Ok(position) => {
                            InteractionResult::Success(InteractionOutcome::Placed(position))
                        }
                        Err(error) => InteractionResult::Failed(InteractionFailure::Place(error)),
                    },
                ),
                InteractionIntent::None => None,
            };
        }

        GameFrameReport {
            tick_number: self.session.tick_number(),
            player: self.session.player(),
            target: if world_input_enabled {
                self.session.target_block(MAX_INTERACTION_DISTANCE)
            } else {
                None
            },
            hud: self.hud,
            world_input_enabled,
            simulation_advanced: self.session.tick_number() > previous_tick,
            interaction,
            selected_hotbar: self.session.inventory().selected_hotbar(),
            inventory: self.session.inventory().snapshot_slots(),
            item_inventory: [(0, 0); rustoria_content_registry::items::CRAFTING_INVENTORY_SLOTS],
            item_inventory_valid: false,
            item_durability: [0; rustoria_content_registry::items::CRAFTING_INVENTORY_SLOTS],
            mining_progress: 0.0,
        }
    }

    /// Runs the gameplay frame against the engine's authoritative world owner.
    ///
    /// Unlike `frame`, this path never reads or edits the session's legacy
    /// embedded world. The supplied access object owns the exact world used by
    /// terrain streaming and rendering.
    pub fn frame_with_world<W: GameplayWorldAccess>(
        &mut self,
        input: GameFrameInput,
        delta_seconds: f32,
        world: &mut W,
    ) -> GameFrameReport {
        if input.resume_pressed {
            self.hud.close_overlay();
        } else if input.pause_pressed {
            self.hud.open_pause();
        } else if input.inventory_pressed {
            self.hud.toggle_inventory();
        }

        if let Some(slot) = input.hotbar_slot {
            let _ = self.hud.select_hotbar(self.session.inventory_mut(), slot);
        }

        let mapped = map_touch_frame(input.touch, self.touch_settings);
        let mine_pressed = input.touch.mine && !self.mine_was_down;
        let place_pressed = input.touch.place && !self.place_was_down;
        self.mine_was_down = input.touch.mine;
        self.place_was_down = input.touch.place;

        let world_input_enabled = self.hud.accepts_world_input();
        let previous_tick = self.session.tick_number();
        let mut interaction = None;

        if world_input_enabled {
            self.session.tick_in_world_with_content(
                mapped.player,
                delta_seconds,
                world.world(),
                items,
            );
            let intent = if mine_pressed {
                InteractionIntent::Mine
            } else if place_pressed {
                InteractionIntent::Place
            } else {
                InteractionIntent::None
            };
            interaction = match intent {
                InteractionIntent::Mine => Some(
                    match self.session.mine_target_in(world, MAX_INTERACTION_DISTANCE) {
                        Ok(block) => InteractionResult::Success(InteractionOutcome::Mined(block)),
                        Err(error) => InteractionResult::Failed(InteractionFailure::Mine(error)),
                    },
                ),
                InteractionIntent::Place => Some(
                    match self
                        .session
                        .place_selected_in(world, MAX_INTERACTION_DISTANCE)
                    {
                        Ok(position) => {
                            InteractionResult::Success(InteractionOutcome::Placed(position))
                        }
                        Err(error) => InteractionResult::Failed(InteractionFailure::Place(error)),
                    },
                ),
                InteractionIntent::None => None,
            };
        }

        GameFrameReport {
            tick_number: self.session.tick_number(),
            player: self.session.player(),
            target: if world_input_enabled {
                self.session
                    .target_block_in(world.world(), MAX_INTERACTION_DISTANCE)
            } else {
                None
            },
            hud: self.hud,
            world_input_enabled,
            simulation_advanced: self.session.tick_number() > previous_tick,
            interaction,
            selected_hotbar: self.session.inventory().selected_hotbar(),
            inventory: self.session.inventory().snapshot_slots(),
            item_inventory: [(0, 0); rustoria_content_registry::items::CRAFTING_INVENTORY_SLOTS],
            item_inventory_valid: false,
            item_durability: [0; rustoria_content_registry::items::CRAFTING_INVENTORY_SLOTS],
            mining_progress: 0.0,
        }
    }

    /// Runs gameplay using ContentInventory as the authoritative live inventory.
    /// Mining, placement, hotbar selection and renderer snapshots all read/write
    /// the same stable-key stacks; the legacy block inventory is compatibility-only.
    pub fn frame_with_content_world<W: GameplayWorldAccess>(
        &mut self,
        input: GameFrameInput,
        delta_seconds: f32,
        world: &mut W,
        blocks: &rustoria_content_registry::BlockRegistry,
        items: &rustoria_content_registry::items::ItemRegistry,
    ) -> GameFrameReport {
        if input.resume_pressed {
            self.hud.close_overlay();
        } else if input.pause_pressed {
            self.hud.open_pause();
        } else if input.inventory_pressed {
            self.hud.toggle_inventory();
        }

        let content_ready = self
            .session
            .activate_content_inventory(blocks, items)
            .is_ok();
        if content_ready && self.hud.accepts_world_input() {
            if let Some(slot) = input.hotbar_slot {
                let _ = self.session.select_content_hotbar(slot);
            }
        }

        let mapped = map_touch_frame(input.touch, self.touch_settings);
        let mine_pressed = input.touch.mine && !self.mine_was_down;
        let place_pressed = input.touch.place && !self.place_was_down;
        if !input.touch.mine {
            self.mine_entity_action_consumed = false;
        }
        self.mine_was_down = input.touch.mine;
        self.place_was_down = input.touch.place;

        let world_input_enabled = self.hud.accepts_world_input();
        let previous_tick = self.session.tick_number();
        let mut interaction = None;

        if world_input_enabled {
            self.session
                .tick_in_world(mapped.player, delta_seconds, world.world());
            if content_ready {
                match self.session.collect_nearby_dropped_items(items, 1.5) {
                    Ok(count) if count > 0 => {
                        interaction = Some(InteractionResult::Success(
                            InteractionOutcome::Collected(count),
                        ));
                    }
                    Ok(_) => {}
                    Err(error) => {
                        interaction =
                            Some(InteractionResult::Failed(InteractionFailure::Pickup(error)));
                    }
                }
                if input.touch.mine {
                    let entity_target = self
                        .session
                        .entities()
                        .target_entity(self.session.player(), MAX_INTERACTION_DISTANCE);
                    if entity_target.is_some() {
                        self.mining_target = None;
                        self.mining_progress = 0.0;
                        if mine_pressed && !self.mine_entity_action_consumed {
                            self.mine_entity_action_consumed = true;
                            interaction = match self.session.attack_target_entity_with_drops(
                                MAX_INTERACTION_DISTANCE,
                                4,
                                2.5,
                                1.0,
                                items,
                            ) {
                                Ok(Some((id, remaining))) => Some(InteractionResult::Success(
                                    InteractionOutcome::Attacked(id, remaining),
                                )),
                                Ok(None) => None,
                                Err(error) => Some(InteractionResult::Failed(
                                    InteractionFailure::Combat(error),
                                )),
                            };
                        } else {
                            self.mine_entity_action_consumed = true;
                        }
                    } else if self.mine_entity_action_consumed {
                        self.mining_target = None;
                        self.mining_progress = 0.0;
                    } else {
                        let target = self
                            .session
                            .target_block_in(world.world(), MAX_INTERACTION_DISTANCE);
                        if let Some(hit) = target {
                            if self.mining_target != Some((hit.position, hit.block)) {
                                self.mining_target = Some((hit.position, hit.block));
                                self.mining_progress = 0.0;
                            }
                            let selected_tool_speed = self
                                .session
                                .content_inventory()
                                .and_then(|inventory| inventory.selected_stack())
                                .and_then(|stack| items.tool(&stack.item))
                                .map(|tool| tool.mining_speed)
                                .unwrap_or(1.0);
                            let hardness = mining_hardness(hit.block);
                            let elapsed = if delta_seconds.is_finite() {
                                delta_seconds.clamp(0.0, 0.25)
                            } else {
                                0.0
                            };
                            self.mining_progress = (self.mining_progress
                                + elapsed * selected_tool_speed / hardness)
                                .min(1.0);
                            if self.mining_progress >= 1.0 {
                                interaction = Some(
                                    match self.session.mine_target_content_in(
                                        world,
                                        MAX_INTERACTION_DISTANCE,
                                        blocks,
                                        items,
                                    ) {
                                        Ok(block) => InteractionResult::Success(
                                            InteractionOutcome::Mined(block),
                                        ),
                                        Err(error) => InteractionResult::Failed(
                                            InteractionFailure::Mine(error),
                                        ),
                                    },
                                );
                                self.mining_target = None;
                                self.mining_progress = 0.0;
                            }
                        } else {
                            self.mining_target = None;
                            self.mining_progress = 0.0;
                        }
                    }
                } else {
                    self.mining_target = None;
                    self.mining_progress = 0.0;
                }
                if place_pressed && !input.touch.mine {
                    interaction = Some(
                        match self.session.place_selected_content_in(
                            world,
                            MAX_INTERACTION_DISTANCE,
                            blocks,
                            items,
                        ) {
                            Ok(position) => {
                                InteractionResult::Success(InteractionOutcome::Placed(position))
                            }
                            Err(error) => {
                                InteractionResult::Failed(InteractionFailure::Place(error))
                            }
                        },
                    );
                }
            } else {
                self.mining_target = None;
                self.mining_progress = 0.0;
            }
        } else {
            self.mining_target = None;
            self.mining_progress = 0.0;
        }

        let mut item_inventory =
            [(0, 0); rustoria_content_registry::items::CRAFTING_INVENTORY_SLOTS];
        let item_inventory_valid = self
            .session
            .content_inventory()
            .and_then(|inventory| inventory.presentation_snapshot(items).ok())
            .map(|snapshot| {
                item_inventory = snapshot;
            })
            .is_some();
        GameFrameReport {
            tick_number: self.session.tick_number(),
            player: self.session.player(),
            target: if world_input_enabled {
                self.session
                    .target_block_in(world.world(), MAX_INTERACTION_DISTANCE)
            } else {
                None
            },
            hud: self.hud,
            world_input_enabled,
            simulation_advanced: self.session.tick_number() > previous_tick,
            interaction,
            selected_hotbar: self.session.selected_hotbar(),
            inventory: self.session.inventory().snapshot_slots(),
            item_inventory,
            item_inventory_valid,
            item_durability: self
                .session
                .content_inventory()
                .map(|inventory| inventory.snapshot_tool_durability())
                .unwrap_or([0; rustoria_content_registry::items::CRAFTING_INVENTORY_SLOTS]),
            mining_progress: self.mining_progress,
        }
    }
}

fn mining_hardness(block: Block) -> f32 {
    match block {
        Block::DIRT | Block::GRASS | Block::SAND => 0.5,
        Block::LEAVES => 0.25,
        Block::LOG => 2.0,
        Block::STONE => 1.5,
        Block::COAL_ORE | Block::IRON_ORE => 3.0,
        Block::BEDROCK => f32::INFINITY,
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{session::GameSession, Vec3};
    use rustoria_world::{Chunk, ChunkPosition, World};

    fn make_session(with_target: bool) -> GameSession {
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, 0, z, Block::STONE);
            }
        }
        if with_target {
            chunk.set(1, 2, 4, Block::DIRT);
        }
        world.insert_chunk(chunk);
        GameSession::new(world, Vec3::new(1.5, 1.0, 2.5))
    }

    #[test]
    fn external_world_frame_mines_the_supplied_authoritative_world() {
        let mut controller = GameplayController::new(make_session(true));
        let mut authoritative = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, 0, z, Block::STONE);
            }
        }
        chunk.set(1, 2, 4, Block::DIRT);
        authoritative.insert_chunk(chunk);
        let report = controller.frame_with_world(
            GameFrameInput {
                touch: TouchFrame {
                    mine: true,
                    ..TouchFrame::default()
                },
                ..GameFrameInput::default()
            },
            0.0,
            &mut authoritative,
        );

        assert_eq!(
            report.interaction,
            Some(InteractionResult::Success(InteractionOutcome::Mined(
                Block::DIRT
            )))
        );
        assert_eq!(authoritative.get_block(1, 2, 4), Some(Block::AIR));
        assert_eq!(report.selected_hotbar, 0);
        assert_eq!(report.inventory[0].block, Block::DIRT);
        assert_eq!(report.inventory[0].count, 1);
        // The old embedded world is deliberately not consulted or mutated by
        // frame_with_world; the runtime-owned world is the edit authority.
        assert_eq!(
            controller.session().world().get_block(1, 2, 4),
            Some(Block::DIRT)
        );
    }

    #[test]
    fn content_frame_reports_stable_item_indices_for_mined_blocks() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut controller = GameplayController::new(make_session(true));
        let mut authoritative = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, 0, z, Block::STONE);
            }
        }
        chunk.set(1, 2, 4, Block::DIRT);
        authoritative.insert_chunk(chunk);
        let held_input = GameFrameInput {
            touch: TouchFrame {
                mine: true,
                ..TouchFrame::default()
            },
            hotbar_slot: Some(3),
            ..GameFrameInput::default()
        };
        let first = controller.frame_with_content_world(
            held_input,
            0.25,
            &mut authoritative,
            &content.blocks,
            &content.items,
        );
        assert_eq!(first.mining_progress, 0.5);
        assert_eq!(authoritative.get_block(1, 2, 4), Some(Block::DIRT));
        let report = controller.frame_with_content_world(
            held_input,
            0.25,
            &mut authoritative,
            &content.blocks,
            &content.items,
        );
        assert_eq!(report.mining_progress, 0.0);
        assert!(report.item_inventory_valid);
        assert_eq!(report.selected_hotbar, 3);
        assert!(controller.session().inventory().slot(0).unwrap().is_empty());
        let live_stack = controller
            .session()
            .content_inventory()
            .unwrap()
            .slot(0)
            .unwrap();
        assert_eq!(live_stack.item.as_str(), "rustoria:dirt");
        let (item_index, count) = report.item_inventory[0];
        assert_eq!(count, 1);
        let (key, _) = content
            .items
            .item_at_presentation_index(item_index)
            .unwrap();
        assert_eq!(key.as_str(), "rustoria:dirt");
    }

    #[test]
    fn content_frame_uses_mine_press_to_attack_targeted_creatures_and_spawn_world_drops() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut controller = GameplayController::new(make_session(false));
        let id = controller
            .session_mut()
            .spawn_entity(crate::EntityKind::Cow, Vec3::new(1.5, 2.0, 4.5))
            .unwrap();
        let mut authoritative = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, 0, z, Block::STONE);
            }
        }
        authoritative.insert_chunk(chunk);
        let held = GameFrameInput {
            touch: TouchFrame {
                mine: true,
                ..TouchFrame::default()
            },
            ..GameFrameInput::default()
        };
        let first = controller.frame_with_content_world(
            held,
            0.0,
            &mut authoritative,
            &content.blocks,
            &content.items,
        );
        assert_eq!(
            first.interaction,
            Some(InteractionResult::Success(InteractionOutcome::Attacked(
                id, 6
            )))
        );
        let _ = controller.frame_with_content_world(
            GameFrameInput::default(),
            0.0,
            &mut authoritative,
            &content.blocks,
            &content.items,
        );
        let second = controller.frame_with_content_world(
            held,
            0.0,
            &mut authoritative,
            &content.blocks,
            &content.items,
        );
        assert_eq!(
            second.interaction,
            Some(InteractionResult::Success(InteractionOutcome::Attacked(
                id, 2
            )))
        );
        let _ = controller.frame_with_content_world(
            GameFrameInput::default(),
            0.0,
            &mut authoritative,
            &content.blocks,
            &content.items,
        );
        let third = controller.frame_with_content_world(
            held,
            0.0,
            &mut authoritative,
            &content.blocks,
            &content.items,
        );
        assert_eq!(
            third.interaction,
            Some(InteractionResult::Success(InteractionOutcome::Attacked(
                id, 0
            )))
        );
        assert!(controller
            .session()
            .dropped_items()
            .snapshots()
            .any(|stack| stack.item.as_str() == "rustoria:raw_beef"));
    }

    #[test]
    fn releasing_mine_resets_partial_block_break_progress() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut controller = GameplayController::new(make_session(false));
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        chunk.set(1, 2, 4, Block::DIRT);
        world.insert_chunk(chunk);
        let held = GameFrameInput {
            touch: TouchFrame {
                mine: true,
                ..TouchFrame::default()
            },
            ..GameFrameInput::default()
        };

        let first = controller.frame_with_content_world(
            held,
            0.25,
            &mut world,
            &content.blocks,
            &content.items,
        );
        assert_eq!(first.mining_progress, 0.5);
        let released = controller.frame_with_content_world(
            GameFrameInput::default(),
            0.0,
            &mut world,
            &content.blocks,
            &content.items,
        );
        assert_eq!(released.mining_progress, 0.0);
        assert!(controller.session().entities().snapshots().next().is_none());
        assert!(!controller.mine_entity_action_consumed);
        assert!(!controller.mine_was_down);
        assert!(controller.hud.accepts_world_input());
        assert!(controller.session().content_inventory().is_some());
        assert!(controller
            .session()
            .target_block_in(&world, MAX_INTERACTION_DISTANCE)
            .is_some());
        controller.session_mut().player_mut().on_ground = true;
        controller.session_mut().player_mut().velocity = Vec3::new(0.0, 0.0, 0.0);
        let restarted = controller.frame_with_content_world(
            held,
            0.25,
            &mut world,
            &content.blocks,
            &content.items,
        );
        assert_eq!(restarted.mining_progress, 0.5);
        assert_eq!(world.get_block(1, 2, 4), Some(Block::DIRT));
    }

    #[test]
    fn touch_look_and_movement_are_applied_by_rust_controller() {
        let mut controller = GameplayController::new(make_session(false));
        let report = controller.frame(
            GameFrameInput {
                touch: TouchFrame {
                    move_y: 1.0,
                    look_dx: 100.0,
                    ..TouchFrame::default()
                },
                ..GameFrameInput::default()
            },
            0.1,
        );
        assert!(report.simulation_advanced);
        assert!(report.player.yaw > 0.0);
        assert!(report.player.position.z > 2.5);
    }

    #[test]
    fn mining_is_edge_triggered_not_repeated_while_touch_is_held() {
        let mut controller = GameplayController::new(make_session(true));
        let held = TouchFrame {
            mine: true,
            ..TouchFrame::default()
        };
        let first = controller.frame(
            GameFrameInput {
                touch: held,
                ..GameFrameInput::default()
            },
            1.0 / 60.0,
        );
        assert_eq!(
            first.interaction,
            Some(InteractionResult::Success(InteractionOutcome::Mined(
                Block::DIRT
            )))
        );
        assert_eq!(controller.session().inventory().slot(0).unwrap().count, 1);

        let second = controller.frame(
            GameFrameInput {
                touch: held,
                ..GameFrameInput::default()
            },
            1.0 / 60.0,
        );
        assert_eq!(second.interaction, None);
        assert_eq!(controller.session().inventory().slot(0).unwrap().count, 1);
    }

    #[test]
    fn newly_pressed_place_is_not_blocked_by_an_already_held_mine_button() {
        let mut session = make_session(true);
        session
            .world_mut()
            .set_block(1, 2, 5, Block::STONE)
            .unwrap();
        let mut controller = GameplayController::new(session);
        let first = controller.frame(
            GameFrameInput {
                touch: TouchFrame {
                    mine: true,
                    ..TouchFrame::default()
                },
                ..GameFrameInput::default()
            },
            0.0,
        );
        assert_eq!(
            first.interaction,
            Some(InteractionResult::Success(InteractionOutcome::Mined(
                Block::DIRT
            )))
        );

        let second = controller.frame(
            GameFrameInput {
                touch: TouchFrame {
                    mine: true,
                    place: true,
                    ..TouchFrame::default()
                },
                ..GameFrameInput::default()
            },
            0.0,
        );
        assert_eq!(
            second.interaction,
            Some(InteractionResult::Success(InteractionOutcome::Placed([
                1, 2, 4
            ])))
        );
        assert_eq!(
            controller.session().world().get_block(1, 2, 4),
            Some(Block::DIRT)
        );
    }

    #[test]
    fn pause_and_inventory_overlays_stop_simulation_and_world_input() {
        let mut controller = GameplayController::new(make_session(false));
        let paused = controller.frame(
            GameFrameInput {
                pause_pressed: true,
                touch: TouchFrame {
                    move_y: 1.0,
                    look_dx: 100.0,
                    ..TouchFrame::default()
                },
                ..GameFrameInput::default()
            },
            0.2,
        );
        assert!(!paused.world_input_enabled);
        assert!(!paused.simulation_advanced);
        assert_eq!(paused.tick_number, 0);
        assert_eq!(paused.player.yaw, 0.0);

        let inventory = controller.frame(
            GameFrameInput {
                resume_pressed: true,
                inventory_pressed: false,
                ..GameFrameInput::default()
            },
            1.0 / 60.0,
        );
        assert!(inventory.world_input_enabled);

        let opened = controller.frame(
            GameFrameInput {
                inventory_pressed: true,
                touch: TouchFrame {
                    move_y: 1.0,
                    ..TouchFrame::default()
                },
                ..GameFrameInput::default()
            },
            0.2,
        );
        assert!(opened.hud.inventory_open);
        assert!(!opened.world_input_enabled);
        assert!(!opened.simulation_advanced);
    }

    #[test]
    fn transient_ui_reset_closes_inventory_and_preserves_pause_state() {
        let mut controller = GameplayController::new(make_session(false));
        controller.frame(
            GameFrameInput {
                inventory_pressed: true,
                ..GameFrameInput::default()
            },
            0.0,
        );
        assert!(controller.hud().inventory_open);
        controller.reset_transient_ui_state();
        assert!(!controller.hud().inventory_open);
        assert!(!controller.hud().pause_open);

        controller.frame(
            GameFrameInput {
                pause_pressed: true,
                ..GameFrameInput::default()
            },
            0.0,
        );
        controller.reset_transient_ui_state();
        assert!(controller.hud().pause_open);
    }

    #[test]
    fn hotbar_selection_is_rejected_while_inventory_overlay_is_open() {
        let mut controller = GameplayController::new(make_session(false));
        let initial = controller.session().inventory().selected_hotbar();
        controller.frame(
            GameFrameInput {
                inventory_pressed: true,
                hotbar_slot: Some(3),
                ..GameFrameInput::default()
            },
            0.0,
        );
        assert_eq!(controller.session().inventory().selected_hotbar(), initial);

        controller.frame(
            GameFrameInput {
                resume_pressed: true,
                hotbar_slot: Some(3),
                ..GameFrameInput::default()
            },
            0.0,
        );
        assert_eq!(controller.session().inventory().selected_hotbar(), 3);
    }

    #[test]
    fn held_mining_input_does_not_fire_after_overlay_closes() {
        let mut controller = GameplayController::new(make_session(true));
        let held = TouchFrame {
            mine: true,
            ..TouchFrame::default()
        };
        controller.frame(
            GameFrameInput {
                inventory_pressed: true,
                touch: held,
                ..GameFrameInput::default()
            },
            0.0,
        );
        let resumed = controller.frame(
            GameFrameInput {
                resume_pressed: true,
                touch: held,
                ..GameFrameInput::default()
            },
            0.0,
        );
        assert_eq!(resumed.interaction, None);
        assert_eq!(
            controller.session().world().get_block(1, 2, 4),
            Some(Block::DIRT)
        );
    }
}
