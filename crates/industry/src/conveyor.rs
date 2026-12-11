//! Bounded single-lane conveyor transport with deterministic item spacing.

use rustoria_content_registry::ContentKey;

pub const MAX_CONVEYOR_STACKS: usize = 16;
pub const MAX_CONVEYOR_STACK_SIZE: u16 = 64;
pub const CONVEYOR_END_POSITION: u16 = 1_000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConveyorStack {
    pub item: ContentKey,
    pub count: u16,
    pub position_milli: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConveyorError {
    InvalidConfiguration,
    InvalidStack,
    CapacityReached,
    InputBlocked,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConveyorBelt {
    speed_milli_per_tick: u16,
    max_stacks: u8,
    spacing_milli: u16,
    stacks: Vec<ConveyorStack>,
}

impl ConveyorBelt {
    pub fn new(speed_milli_per_tick: u16, max_stacks: u8) -> Result<Self, ConveyorError> {
        if speed_milli_per_tick == 0
            || speed_milli_per_tick > CONVEYOR_END_POSITION
            || max_stacks == 0
            || usize::from(max_stacks) > MAX_CONVEYOR_STACKS
        {
            return Err(ConveyorError::InvalidConfiguration);
        }
        Ok(Self {
            speed_milli_per_tick,
            max_stacks,
            spacing_milli: CONVEYOR_END_POSITION / (u16::from(max_stacks) + 1),
            stacks: Vec::new(),
        })
    }

    pub fn enqueue(&mut self, item: ContentKey, count: u16) -> Result<(), ConveyorError> {
        if count == 0 || count > MAX_CONVEYOR_STACK_SIZE {
            return Err(ConveyorError::InvalidStack);
        }
        if self.stacks.len() >= usize::from(self.max_stacks) {
            return Err(ConveyorError::CapacityReached);
        }
        if self
            .stacks
            .iter()
            .any(|stack| stack.position_milli < self.spacing_milli)
        {
            return Err(ConveyorError::InputBlocked);
        }
        self.stacks.push(ConveyorStack {
            item,
            count,
            position_milli: 0,
        });
        Ok(())
    }

    /// Advances the belt by one fixed tick and returns stacks that reached its
    /// output. The caller commits them to the destination inventory.
    pub fn tick(&mut self) -> Vec<ConveyorStack> {
        self.stacks
            .sort_by_key(|stack| std::cmp::Reverse(stack.position_milli));
        let mut completed = Vec::new();
        let mut remaining = Vec::with_capacity(self.stacks.len());
        let mut previous_position = CONVEYOR_END_POSITION;
        for (index, mut stack) in self.stacks.drain(..).enumerate() {
            let limit = if index == 0 {
                CONVEYOR_END_POSITION
            } else {
                previous_position.saturating_sub(self.spacing_milli)
            };
            let target = stack
                .position_milli
                .saturating_add(self.speed_milli_per_tick)
                .min(limit);
            if target >= CONVEYOR_END_POSITION {
                completed.push(stack);
            } else {
                stack.position_milli = target;
                previous_position = target;
                remaining.push(stack);
            }
        }
        self.stacks = remaining;
        completed
    }

    pub fn stacks(&self) -> &[ConveyorStack] {
        &self.stacks
    }
    pub fn len(&self) -> usize {
        self.stacks.len()
    }
    pub fn is_empty(&self) -> bool {
        self.stacks.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str) -> ContentKey {
        ContentKey::new(format!("rustoria:{name}")).unwrap()
    }

    #[test]
    fn conveyor_moves_stacks_in_order_and_emits_at_output() {
        let mut belt = ConveyorBelt::new(500, 4).unwrap();
        belt.enqueue(key("iron_ingot"), 4).unwrap();
        assert!(belt.tick().is_empty());
        let completed = belt.tick();
        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].count, 4);
        assert!(belt.is_empty());
    }

    #[test]
    fn conveyor_rejects_invalid_stack_counts_and_over_capacity() {
        let mut belt = ConveyorBelt::new(100, 1).unwrap();
        assert_eq!(
            belt.enqueue(key("iron_ingot"), 0),
            Err(ConveyorError::InvalidStack)
        );
        belt.enqueue(key("iron_ingot"), 1).unwrap();
        assert_eq!(
            belt.enqueue(key("copper_ingot"), 1),
            Err(ConveyorError::CapacityReached)
        );
    }

    #[test]
    fn conveyor_enforces_spacing_at_input() {
        let mut belt = ConveyorBelt::new(100, 4).unwrap();
        belt.enqueue(key("iron_ingot"), 1).unwrap();
        assert_eq!(
            belt.enqueue(key("copper_ingot"), 1),
            Err(ConveyorError::InputBlocked)
        );
        for _ in 0..3 {
            belt.tick();
        }
        assert!(belt.enqueue(key("copper_ingot"), 1).is_ok());
    }

    #[test]
    fn completed_stack_is_returned_once() {
        let mut belt = ConveyorBelt::new(500, 4).unwrap();
        belt.enqueue(key("steel_ingot"), 2).unwrap();
        assert!(belt.tick().is_empty());
        let completed = belt.tick();
        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].item.as_str(), "rustoria:steel_ingot");
        assert_eq!(completed[0].count, 2);
        assert!(belt.tick().is_empty());
    }
}
