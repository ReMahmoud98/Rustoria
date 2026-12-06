//! Deterministic health, hunger, exhaustion and regeneration simulation.

#![forbid(unsafe_code)]

pub const MAX_HEALTH: u8 = 20;
pub const MAX_FOOD: u8 = 20;
pub const MAX_SATURATION: f32 = 20.0;
pub const EXHAUSTION_PER_HUNGER: f32 = 4.0;
pub const REGEN_INTERVAL_SECONDS: f32 = 4.0;
pub const STARVATION_INTERVAL_SECONDS: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurvivalSnapshot {
    pub health: u8,
    pub food: u8,
    pub saturation: f32,
    pub exhaustion: f32,
    pub regen_elapsed: f32,
    pub starvation_elapsed: f32,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SurvivalError {
    InvalidAmount,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurvivalState {
    health: u8,
    food: u8,
    saturation: f32,
    exhaustion: f32,
    regen_elapsed: f32,
    starvation_elapsed: f32,
    pub enabled: bool,
}

impl Default for SurvivalState {
    fn default() -> Self {
        Self {
            health: MAX_HEALTH,
            food: MAX_FOOD,
            saturation: 5.0,
            exhaustion: 0.0,
            regen_elapsed: 0.0,
            starvation_elapsed: 0.0,
            enabled: true,
        }
    }
}

impl SurvivalState {
    pub fn new() -> Self {
        Self::default()
    }
    pub const fn health(&self) -> u8 {
        self.health
    }
    pub const fn food(&self) -> u8 {
        self.food
    }
    pub const fn is_alive(&self) -> bool {
        self.health > 0
    }
    pub fn saturation(&self) -> f32 {
        self.saturation
    }

    pub fn snapshot(&self) -> SurvivalSnapshot {
        SurvivalSnapshot {
            health: self.health,
            food: self.food,
            saturation: self.saturation,
            exhaustion: self.exhaustion,
            regen_elapsed: self.regen_elapsed,
            starvation_elapsed: self.starvation_elapsed,
            enabled: self.enabled,
        }
    }

    pub fn from_snapshot(snapshot: SurvivalSnapshot) -> Result<Self, SurvivalError> {
        if snapshot.health > MAX_HEALTH
            || snapshot.food > MAX_FOOD
            || !snapshot.saturation.is_finite()
            || !(0.0..=MAX_SATURATION).contains(&snapshot.saturation)
            || !snapshot.exhaustion.is_finite()
            || !(0.0..=1000.0).contains(&snapshot.exhaustion)
            || !snapshot.regen_elapsed.is_finite()
            || !(0.0..=REGEN_INTERVAL_SECONDS).contains(&snapshot.regen_elapsed)
            || !snapshot.starvation_elapsed.is_finite()
            || !(0.0..=STARVATION_INTERVAL_SECONDS).contains(&snapshot.starvation_elapsed)
        {
            return Err(SurvivalError::InvalidAmount);
        }
        Ok(Self {
            health: snapshot.health,
            food: snapshot.food,
            saturation: snapshot.saturation,
            exhaustion: snapshot.exhaustion,
            regen_elapsed: snapshot.regen_elapsed,
            starvation_elapsed: snapshot.starvation_elapsed,
            enabled: snapshot.enabled,
        })
    }

    pub fn apply_damage(&mut self, amount: u8) {
        if !self.enabled || amount == 0 {
            return;
        }
        self.health = self.health.saturating_sub(amount);
        self.regen_elapsed = 0.0;
    }

    pub fn heal(&mut self, amount: u8) {
        if self.enabled {
            self.health = self.health.saturating_add(amount).min(MAX_HEALTH);
        }
    }

    pub fn consume_food(&mut self, food: u8, saturation: f32) -> Result<(), SurvivalError> {
        if !saturation.is_finite() || saturation < 0.0 {
            return Err(SurvivalError::InvalidAmount);
        }
        if !self.enabled {
            return Ok(());
        }
        self.food = self.food.saturating_add(food).min(MAX_FOOD);
        self.saturation = (self.saturation + saturation.min(food as f32))
            .min(self.food as f32)
            .min(MAX_SATURATION);
        self.starvation_elapsed = 0.0;
        Ok(())
    }

    pub fn add_exhaustion(&mut self, amount: f32) -> Result<(), SurvivalError> {
        if !amount.is_finite() || amount < 0.0 {
            return Err(SurvivalError::InvalidAmount);
        }
        if self.enabled {
            self.exhaustion = (self.exhaustion + amount).min(1000.0);
        }
        Ok(())
    }

    /// Advances survival timers. Call with a bounded fixed simulation delta.
    pub fn tick(&mut self, delta_seconds: f32) {
        if !self.enabled || !self.is_alive() || !delta_seconds.is_finite() || delta_seconds <= 0.0 {
            return;
        }
        // Process elapsed time in bounded one-second slices instead of
        // silently discarding every frame's time beyond one second. A hard
        // 60-second catch-up ceiling prevents a corrupted/stalled frame delta
        // from creating an unbounded loop after the app resumes.
        let mut remaining = delta_seconds.min(60.0);
        while remaining > 0.0 {
            let dt = remaining.min(1.0);
            remaining -= dt;

            while self.exhaustion >= EXHAUSTION_PER_HUNGER {
                self.exhaustion -= EXHAUSTION_PER_HUNGER;
                if self.saturation > 0.0 {
                    self.saturation = (self.saturation - 1.0).max(0.0);
                } else if self.food > 0 {
                    self.food -= 1;
                }
            }

            if self.food >= 18 && self.health < MAX_HEALTH {
                self.regen_elapsed += dt;
                while self.regen_elapsed >= REGEN_INTERVAL_SECONDS {
                    self.regen_elapsed -= REGEN_INTERVAL_SECONDS;
                    self.heal(1);
                    self.exhaustion = (self.exhaustion + 3.0).min(1000.0);
                }
            } else {
                self.regen_elapsed = 0.0;
            }

            if self.food == 0 {
                self.starvation_elapsed += dt;
                while self.starvation_elapsed >= STARVATION_INTERVAL_SECONDS {
                    self.starvation_elapsed -= STARVATION_INTERVAL_SECONDS;
                    if self.health > 1 {
                        self.apply_damage(1);
                    }
                }
            } else {
                self.starvation_elapsed = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exhaustion_consumes_saturation_before_food() {
        let mut state = SurvivalState::new();
        state.add_exhaustion(4.0).unwrap();
        state.tick(0.05);
        assert_eq!(state.saturation(), 4.0);
        assert_eq!(state.food(), 20);
        state.saturation = 0.0;
        state.add_exhaustion(4.0).unwrap();
        state.tick(0.05);
        assert_eq!(state.food(), 19);
    }

    #[test]
    fn regeneration_requires_food_and_has_bounded_rate() {
        let mut state = SurvivalState::new();
        state.apply_damage(3);
        state.tick(1.0);
        state.tick(1.0);
        state.tick(1.0);
        state.tick(1.0);
        assert_eq!(state.health(), 18);
        state.food = 10;
        state.apply_damage(2);
        state.tick(8.0);
        assert_eq!(state.health(), 16);
    }

    #[test]
    fn starvation_does_not_reduce_health_below_one() {
        let mut state = SurvivalState::new();
        state.food = 0;
        state.health = 2;
        state.tick(1.0);
        state.tick(1.0);
        state.tick(1.0);
        state.tick(1.0);
        assert_eq!(state.health(), 1);
    }

    #[test]
    fn large_delta_matches_equivalent_bounded_ticks() {
        let mut large = SurvivalState::new();
        let mut stepped = SurvivalState::new();
        large.apply_damage(5);
        stepped.apply_damage(5);
        large.tick(8.0);
        for _ in 0..8 {
            stepped.tick(1.0);
        }
        assert_eq!(large.snapshot(), stepped.snapshot());
    }

    #[test]
    fn catch_up_delta_is_bounded_to_sixty_seconds() {
        let mut state = SurvivalState::new();
        state.food = 0;
        state.health = 20;
        state.tick(10_000.0);
        assert_eq!(state.health(), 5);
    }

    #[test]
    fn invalid_exhaustion_is_rejected() {
        let mut state = SurvivalState::new();
        assert_eq!(
            state.add_exhaustion(f32::NAN),
            Err(SurvivalError::InvalidAmount)
        );
        assert_eq!(
            state.consume_food(1, f32::INFINITY),
            Err(SurvivalError::InvalidAmount)
        );
    }
}
