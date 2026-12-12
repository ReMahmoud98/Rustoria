//! Rust-owned touch input mapping and HUD state.
//! Android forwards pointer/button events; this module owns game-facing intent.

#![forbid(unsafe_code)]

use crate::{
    inventory::{Inventory, HOTBAR_SLOTS},
    PlayerInput,
};

/// Built-in crafting presentation grid width; the content registry owns slot count.
pub const CRAFTING_GRID_COLUMNS: usize = 3;

/// Canonical Android HUD layout metrics in dp, exported as a stable ordered
/// array through JNI. Android converts dp to pixels and creates native views.
pub const HUD_LAYOUT_METRICS: [i32; 43] = [
    68,  // action control size
    20,  // jump control outer margin
    100, // mine control right margin
    180, // place control right margin
    20,  // bag control right margin
    100, // pause control right margin
    180, // resume control right margin
    82,  // top action controls top margin
    48,  // hotbar container height
    112, // hotbar bottom margin
    34,  // hotbar cell width
    44,  // hotbar cell height
    324, // inventory panel width
    424, // inventory panel height for crafting controls and four inventory rows
    260, // pause panel width
    208, // pause panel height for status and two actions
    32,  // crosshair width and height
    38,  // crafting cell width
    32,  // crafting cell height
    36,  // crafting grid row height
    38,  // crafting action row height
    76,  // crafting output/return action width
    34,  // crafting output/return action height
    8,   // return action horizontal gap
    48,  // inventory row height
    32,  // inventory cell width
    42,  // inventory cell height
    28,  // inventory heading height
    24,  // crafting heading height
    1,   // hotbar cell horizontal gap
    2,   // crafting cell horizontal gap
    1,   // inventory cell horizontal gap
    440, // item browser panel height
    24,  // item browser horizontal outer margin
    12,  // item browser panel padding
    48,  // item browser search row height
    40,  // item browser category tab height
    12,  // item browser search button horizontal padding
    8,   // item browser search button vertical padding
    8,   // item browser result row padding
    12,  // item browser launcher left margin
    58,  // item browser launcher top margin
    8,   // inventory/crafting drag activation threshold
];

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

/// Maximum number of simultaneous Android pointers accepted by the built-in gesture mapper.
pub const MAX_TOUCH_POINTERS: usize = 10;

/// Android MotionEvent action codes used only at the platform boundary.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TouchGestureAction {
    Down,
    PointerDown,
    Move,
    Up,
    PointerUp,
    Cancel,
    #[default]
    Other,
}

impl TouchGestureAction {
    pub const fn from_android_action(action: i32) -> Self {
        match action {
            0 => Self::Down,
            1 => Self::Up,
            2 => Self::Move,
            3 => Self::Cancel,
            5 => Self::PointerDown,
            6 => Self::PointerUp,
            _ => Self::Other,
        }
    }
}

/// One raw Android pointer sample. Coordinates are physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TouchPointerSample {
    pub id: i32,
    pub x: f32,
    pub y: f32,
}

/// Normalized gesture result consumed by the Rust gameplay frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TouchGestureOutput {
    pub move_x: f32,
    pub move_y: f32,
    pub look_dx: f32,
    pub look_dy: f32,
    pub jump_pressed: bool,
}

/// Stateful mapping of raw multi-pointer events into movement/look/jump intent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TouchGestureTracker {
    movement_pointer_id: Option<i32>,
    look_pointer_id: Option<i32>,
    movement_origin: [f32; 2],
    last_look_position: [f32; 2],
    movement_moved: bool,
    move_x: f32,
    move_y: f32,
}

impl TouchGestureTracker {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn handle_event(
        &mut self,
        action: TouchGestureAction,
        action_pointer_id: i32,
        view_width_px: f32,
        density: f32,
        pointers: &[TouchPointerSample],
        policy: TouchGesturePolicy,
    ) -> TouchGestureOutput {
        if action == TouchGestureAction::Cancel {
            self.reset();
            return TouchGestureOutput::default();
        }

        let width = finite_non_negative(view_width_px);
        let density = if density.is_finite() && density > 0.0 {
            density
        } else {
            1.0
        };
        let zone_ratio = if policy.movement_zone_width_ratio.is_finite() {
            policy.movement_zone_width_ratio.clamp(0.0, 1.0)
        } else {
            0.42
        };
        let radius_dp = if policy.movement_radius_dp.is_finite() && policy.movement_radius_dp > 0.0
        {
            policy.movement_radius_dp
        } else {
            72.0
        };
        let tap_threshold = if policy.tap_jump_threshold_ratio.is_finite() {
            policy.tap_jump_threshold_ratio.clamp(0.0, 1.0)
        } else {
            0.18
        };
        let radius_px = (radius_dp * density).max(1.0);
        let mut output = TouchGestureOutput {
            move_x: self.move_x,
            move_y: self.move_y,
            ..TouchGestureOutput::default()
        };

        match action {
            TouchGestureAction::Down | TouchGestureAction::PointerDown => {
                if let Some(pointer) = pointers.iter().find(|pointer| {
                    pointer.id == action_pointer_id
                        && pointer.x.is_finite()
                        && pointer.y.is_finite()
                }) {
                    if self.movement_pointer_id.is_none() && pointer.x < width * zone_ratio {
                        self.movement_pointer_id = Some(pointer.id);
                        self.movement_origin = [pointer.x, pointer.y];
                        self.movement_moved = false;
                        self.move_x = 0.0;
                        self.move_y = 0.0;
                    } else if self.look_pointer_id.is_none() {
                        self.look_pointer_id = Some(pointer.id);
                        self.last_look_position = [pointer.x, pointer.y];
                    }
                }
            }
            TouchGestureAction::Move => {
                for pointer in pointers {
                    if !pointer.x.is_finite() || !pointer.y.is_finite() {
                        continue;
                    }
                    if self.movement_pointer_id == Some(pointer.id) {
                        let dx = pointer.x - self.movement_origin[0];
                        let dy = pointer.y - self.movement_origin[1];
                        self.movement_moved |= dx.abs() + dy.abs() > radius_px * tap_threshold;
                        self.move_x = (dx / radius_px).clamp(-1.0, 1.0);
                        self.move_y = (-dy / radius_px).clamp(-1.0, 1.0);
                    } else if self.look_pointer_id == Some(pointer.id) {
                        output.look_dx += pointer.x - self.last_look_position[0];
                        output.look_dy += pointer.y - self.last_look_position[1];
                        self.last_look_position = [pointer.x, pointer.y];
                    }
                }
            }
            TouchGestureAction::Up | TouchGestureAction::PointerUp => {
                if self.movement_pointer_id == Some(action_pointer_id) {
                    output.jump_pressed = !self.movement_moved;
                    self.movement_pointer_id = None;
                    self.movement_moved = false;
                    self.move_x = 0.0;
                    self.move_y = 0.0;
                }
                if self.look_pointer_id == Some(action_pointer_id) {
                    self.look_pointer_id = None;
                }
            }
            TouchGestureAction::Cancel | TouchGestureAction::Other => {}
        }

        output.move_x = self.move_x;
        output.move_y = self.move_y;
        output
    }
}

fn finite_non_negative(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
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

/// One frame of pressed gameplay HUD actions consumed by the Rust simulation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HudActionFrame {
    pub jump_held: bool,
    pub mine_held: bool,
    pub place_held: bool,
    pub pause_pressed: bool,
    pub inventory_pressed: bool,
    pub resume_pressed: bool,
    pub use_pressed: bool,
}

/// Stateful action latch shared by Android's touch adapter and the Rust frame loop.
/// IDs are stable and match the Rust-owned HUD action descriptors.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HudActionState {
    frame: HudActionFrame,
}

impl HudActionState {
    pub fn set_action(&mut self, action_id: i32, pressed: bool) -> bool {
        match action_id {
            0 => self.frame.jump_held = pressed,
            1 => self.frame.mine_held = pressed,
            2 => self.frame.place_held = pressed,
            3 if pressed => self.frame.pause_pressed = true,
            4 if pressed => self.frame.inventory_pressed = true,
            5 if pressed => self.frame.resume_pressed = true,
            6 if pressed => self.frame.use_pressed = true,
            3..=6 => {}
            _ => return false,
        }
        true
    }

    /// Returns held states and consumes one-shot overlay actions exactly once.
    pub fn take_frame(&mut self) -> HudActionFrame {
        let frame = self.frame;
        self.frame.pause_pressed = false;
        self.frame.inventory_pressed = false;
        self.frame.resume_pressed = false;
        self.frame.use_pressed = false;
        frame
    }

    pub fn reset(&mut self) {
        self.frame = HudActionFrame::default();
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
    fn hud_layout_metrics_are_positive_and_match_the_jni_contract() {
        assert_eq!(HUD_LAYOUT_METRICS.len(), 43);
        assert!(HUD_LAYOUT_METRICS.iter().all(|metric| *metric > 0));
        assert_eq!(HUD_LAYOUT_METRICS[42], 8);
        assert!(HUD_LAYOUT_METRICS[10] < HUD_LAYOUT_METRICS[0]);
        assert!(HUD_LAYOUT_METRICS[12] > HUD_LAYOUT_METRICS[10]);
        assert!(
            HUD_LAYOUT_METRICS[13] >= 424,
            "the 36-slot inventory requires four rows below the crafting controls"
        );
    }

    #[test]
    fn touch_pointer_limit_is_bounded_for_the_android_bridge() {
        assert!((1..=10).contains(&MAX_TOUCH_POINTERS));
    }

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
    fn gesture_tracker_maps_movement_and_clamps_axes() {
        let mut tracker = TouchGestureTracker::default();
        let policy = TouchGesturePolicy::default();
        let down = [TouchPointerSample {
            id: 1,
            x: 20.0,
            y: 50.0,
        }];
        let output = tracker.handle_event(TouchGestureAction::Down, 1, 1000.0, 1.0, &down, policy);
        assert_eq!((output.move_x, output.move_y), (0.0, 0.0));

        let moved = [TouchPointerSample {
            id: 1,
            x: 500.0,
            y: -500.0,
        }];
        let output = tracker.handle_event(TouchGestureAction::Move, 1, 1000.0, 1.0, &moved, policy);
        assert_eq!((output.move_x, output.move_y), (1.0, 1.0));
        let output = tracker.handle_event(TouchGestureAction::Up, 1, 1000.0, 1.0, &moved, policy);
        assert!(!output.jump_pressed);
        assert_eq!((output.move_x, output.move_y), (0.0, 0.0));
    }

    #[test]
    fn gesture_tracker_turns_a_movement_zone_tap_into_one_jump_pulse() {
        let mut tracker = TouchGestureTracker::default();
        let policy = TouchGesturePolicy::default();
        let pointer = [TouchPointerSample {
            id: 4,
            x: 10.0,
            y: 10.0,
        }];
        tracker.handle_event(TouchGestureAction::Down, 4, 500.0, 1.0, &pointer, policy);
        let output = tracker.handle_event(TouchGestureAction::Up, 4, 500.0, 1.0, &pointer, policy);
        assert!(output.jump_pressed);
        let output = tracker.handle_event(TouchGestureAction::Other, -1, 500.0, 1.0, &[], policy);
        assert!(!output.jump_pressed);
        assert_eq!((output.move_x, output.move_y), (0.0, 0.0));
    }

    #[test]
    fn gesture_tracker_separates_movement_and_look_pointers() {
        let mut tracker = TouchGestureTracker::default();
        let policy = TouchGesturePolicy::default();
        let first = [TouchPointerSample {
            id: 1,
            x: 10.0,
            y: 10.0,
        }];
        tracker.handle_event(TouchGestureAction::Down, 1, 1000.0, 1.0, &first, policy);
        let second = [
            TouchPointerSample {
                id: 1,
                x: 10.0,
                y: 10.0,
            },
            TouchPointerSample {
                id: 2,
                x: 800.0,
                y: 200.0,
            },
        ];
        tracker.handle_event(
            TouchGestureAction::PointerDown,
            2,
            1000.0,
            1.0,
            &second,
            policy,
        );
        let moved = [
            TouchPointerSample {
                id: 1,
                x: 30.0,
                y: 10.0,
            },
            TouchPointerSample {
                id: 2,
                x: 825.0,
                y: 190.0,
            },
        ];
        let output =
            tracker.handle_event(TouchGestureAction::Move, -1, 1000.0, 1.0, &moved, policy);
        assert!(output.move_x > 0.0);
        assert_eq!((output.look_dx, output.look_dy), (25.0, -10.0));
        let output =
            tracker.handle_event(TouchGestureAction::Move, -1, 1000.0, 1.0, &moved, policy);
        assert_eq!((output.look_dx, output.look_dy), (0.0, 0.0));
    }

    #[test]
    fn gesture_tracker_cancel_resets_all_active_pointer_state() {
        let mut tracker = TouchGestureTracker::default();
        let policy = TouchGesturePolicy::default();
        let pointer = [TouchPointerSample {
            id: 7,
            x: 10.0,
            y: 10.0,
        }];
        tracker.handle_event(TouchGestureAction::Down, 7, 500.0, 1.0, &pointer, policy);
        let output = tracker.handle_event(TouchGestureAction::Cancel, -1, 500.0, 1.0, &[], policy);
        assert_eq!(output, TouchGestureOutput::default());
        let output = tracker.handle_event(TouchGestureAction::Up, 7, 500.0, 1.0, &pointer, policy);
        assert!(!output.jump_pressed);
    }

    #[test]
    fn hud_action_state_latches_holds_and_consumes_overlay_pulses_once() {
        let mut actions = HudActionState::default();
        assert!(actions.set_action(0, true));
        assert!(actions.set_action(1, true));
        assert!(actions.set_action(3, true));
        assert!(actions.set_action(4, true));
        assert!(actions.set_action(5, true));
        assert!(actions.set_action(6, true));
        let first = actions.take_frame();
        assert!(first.jump_held && first.mine_held);
        assert!(first.pause_pressed && first.inventory_pressed && first.resume_pressed);
        assert!(first.use_pressed);
        let second = actions.take_frame();
        assert!(second.jump_held && second.mine_held);
        assert!(!second.pause_pressed && !second.inventory_pressed && !second.resume_pressed);
        assert!(!second.use_pressed);
        assert!(actions.set_action(0, false));
        assert!(actions.set_action(1, false));
        assert!(!actions.take_frame().jump_held);
        assert!(!actions.take_frame().mine_held);
        assert!(!actions.set_action(99, true));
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
