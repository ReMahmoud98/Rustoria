//! Rust-owned touch input mapping and HUD state.
//! Android forwards pointer/button events; this module owns game-facing intent.

#![forbid(unsafe_code)]

use crate::{
    inventory::{Inventory, HOTBAR_SLOTS},
    PlayerInput,
};

/// Built-in crafting presentation grid width; the content registry owns slot count.
pub const CRAFTING_GRID_COLUMNS: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TouchFrame {
    pub move_x: f32,
    pub move_y: f32,
    pub look_dx: f32,
    pub look_dy: f32,
    pub jump: bool,
    pub mine: bool,
    pub place: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InteractionIntent {
    None,
    Mine,
    Place,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MappedInput {
    pub player: PlayerInput,
    pub interaction: InteractionIntent,
}

/// Platform-independent defaults for Android's pointer gesture geometry.
/// Android converts the radius from dp to physical pixels but does not choose
/// the thresholds or movement-zone policy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchGesturePolicy {
    pub movement_zone_width_ratio: f32,
    pub movement_radius_dp: f32,
    pub tap_jump_threshold_ratio: f32,
}

impl Default for TouchGesturePolicy {
    fn default() -> Self {
        Self {
            movement_zone_width_ratio: 0.42,
            movement_radius_dp: 72.0,
            tap_jump_threshold_ratio: 0.18,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchSettings {
    pub sensitivity: f32,
    pub invert_look_y: bool,
}

impl Default for TouchSettings {
    fn default() -> Self {
        Self {
            // Replaces the former Android-side 0.28 look multiplier (0.28 × 0.0035).
            sensitivity: 0.00098,
            invert_look_y: false,
        }
    }
}

impl TouchSettings {
    pub fn validate(self) -> Self {
        Self {
            sensitivity: if self.sensitivity.is_finite() {
                self.sensitivity.clamp(0.0001, 0.03)
            } else {
                0.00098
            },
            invert_look_y: self.invert_look_y,
        }
    }
}

pub fn map_touch_frame(frame: TouchFrame, settings: TouchSettings) -> MappedInput {
    let settings = settings.validate();
    let finite = |value: f32| if value.is_finite() { value } else { 0.0 };
    let look_sign = if settings.invert_look_y { -1.0 } else { 1.0 };
    let player = PlayerInput {
        strafe: finite(frame.move_x).clamp(-1.0, 1.0),
        forward: finite(frame.move_y).clamp(-1.0, 1.0),
        jump_pressed: frame.jump,
        yaw_delta: finite(frame.look_dx).clamp(-2048.0, 2048.0) * settings.sensitivity,
        pitch_delta: finite(frame.look_dy).clamp(-2048.0, 2048.0)
            * settings.sensitivity
            * look_sign,
    };
    let interaction = if frame.mine {
        InteractionIntent::Mine
    } else if frame.place {
        InteractionIntent::Place
    } else {
        InteractionIntent::None
    };
    MappedInput {
        player,
        interaction,
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HudState {
    pub inventory_open: bool,
    pub pause_open: bool,
    pub crosshair_visible: bool,
    pub hotbar_visible: bool,
}

impl HudState {
    pub fn gameplay_default() -> Self {
        Self {
            inventory_open: false,
            pause_open: false,
            crosshair_visible: true,
            hotbar_visible: true,
        }
    }
    pub fn toggle_inventory(&mut self) {
        if !self.pause_open {
            self.inventory_open = !self.inventory_open;
            self.update_overlay_visibility();
        }
    }
    pub fn open_pause(&mut self) {
        self.pause_open = true;
        self.inventory_open = false;
        self.update_overlay_visibility();
    }
    pub fn close_overlay(&mut self) {
        self.pause_open = false;
        self.inventory_open = false;
        self.update_overlay_visibility();
    }
    fn update_overlay_visibility(&mut self) {
        let gameplay_visible = !self.pause_open && !self.inventory_open;
        self.crosshair_visible = gameplay_visible;
        self.hotbar_visible = gameplay_visible;
    }
    /// Stable bitfield consumed by the platform HUD renderer.
    /// Bits: pause=0, inventory=1, crosshair visible=2, hotbar visible=3.
    pub const fn presentation_flags(self) -> u8 {
        (self.pause_open as u8)
            | ((self.inventory_open as u8) << 1)
            | ((self.crosshair_visible as u8) << 2)
            | ((self.hotbar_visible as u8) << 3)
    }
    pub fn accepts_world_input(self) -> bool {
        !self.pause_open && !self.inventory_open
    }
    pub fn select_hotbar(&self, inventory: &mut Inventory, slot: usize) -> bool {
        self.accepts_world_input() && slot < HOTBAR_SLOTS && inventory.select_hotbar(slot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_gesture_policy_has_bounded_geometry() {
        let policy = TouchGesturePolicy::default();
        assert!((0.0..=1.0).contains(&policy.movement_zone_width_ratio));
        assert!(policy.movement_radius_dp.is_finite() && policy.movement_radius_dp > 0.0);
        assert!((0.0..=1.0).contains(&policy.tap_jump_threshold_ratio));
    }

    #[test]
    fn touch_mapping_clamps_axes_and_rejects_nan() {
        let mapped = map_touch_frame(
            TouchFrame {
                move_x: 3.0,
                move_y: f32::NAN,
                look_dx: 10.0,
                look_dy: -10.0,
                jump: true,
                mine: true,
                place: true,
            },
            TouchSettings::default(),
        );
        assert_eq!(mapped.player.strafe, 1.0);
        assert_eq!(mapped.player.forward, 0.0);
        assert!((mapped.player.yaw_delta - 0.0098).abs() < 0.00001);
        assert!(mapped.player.jump_pressed);
        assert_eq!(mapped.interaction, InteractionIntent::Mine);
    }

    #[test]
    fn pause_and_inventory_overlay_block_world_input() {
        let mut hud = HudState::gameplay_default();
        assert!(hud.accepts_world_input());
        hud.toggle_inventory();
        assert!(!hud.accepts_world_input());
        assert!(!hud.crosshair_visible && !hud.hotbar_visible);
        assert_eq!(hud.presentation_flags() & 0b1100, 0);
        hud.open_pause();
        assert!(hud.pause_open);
        assert!(!hud.inventory_open);
        assert_eq!(hud.presentation_flags() & 0b0011, 0b0001);
        hud.close_overlay();
        assert!(hud.accepts_world_input());
        assert!(hud.crosshair_visible && hud.hotbar_visible);
        assert_eq!(hud.presentation_flags() & 0b1100, 0b1100);
    }

    #[test]
    fn hotbar_selection_is_rejected_while_overlay_is_open() {
        let mut hud = HudState::gameplay_default();
        let mut inventory = Inventory::new();
        assert!(hud.select_hotbar(&mut inventory, 8));
        hud.toggle_inventory();
        assert!(!hud.select_hotbar(&mut inventory, 1));
    }
}
