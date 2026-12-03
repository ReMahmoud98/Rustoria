//! Bounded CPU particle simulation with explicit per-frame work limits.
//!
//! Rendering remains a backend responsibility; this module owns deterministic
//! simulation state and never allocates beyond the configured particle capacity.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleSettings {
    pub enabled: bool,
    pub max_particles: usize,
    pub spawn_budget_per_tick: usize,
    pub gravity: f32,
}

impl Default for ParticleSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_particles: 256,
            spawn_budget_per_tick: 32,
            gravity: 9.8,
        }
    }
}

impl ParticleSettings {
    fn normalized(mut self) -> Self {
        self.max_particles = self.max_particles.min(16_384);
        self.spawn_budget_per_tick = self.spawn_budget_per_tick.min(self.max_particles);
        if !self.gravity.is_finite() {
            self.gravity = 9.8;
        }
        self.gravity = self.gravity.clamp(-100.0, 100.0);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub age_seconds: f32,
    pub lifetime_seconds: f32,
    pub size: f32,
}

impl Particle {
    pub fn is_valid(self) -> bool {
        self.position
            .iter()
            .chain(self.velocity.iter())
            .all(|v| v.is_finite())
            && self.age_seconds.is_finite()
            && self.lifetime_seconds.is_finite()
            && self.size.is_finite()
            && self.lifetime_seconds > 0.0
            && self.size >= 0.0
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ParticleTickReport {
    pub updated: usize,
    pub expired: usize,
    pub dropped_time: bool,
}

pub struct ParticleSystem {
    settings: ParticleSettings,
    particles: Vec<Particle>,
    spawned_this_tick: usize,
}

impl ParticleSystem {
    pub fn new(settings: ParticleSettings) -> Self {
        let settings = settings.normalized();
        let capacity = settings.max_particles;
        Self {
            settings,
            particles: Vec::with_capacity(capacity),
            spawned_this_tick: 0,
        }
    }

    pub fn settings(&self) -> ParticleSettings {
        self.settings
    }

    pub fn set_settings(&mut self, settings: ParticleSettings) {
        let settings = settings.normalized();
        self.settings = settings;
        self.particles.truncate(settings.max_particles);
        if self.particles.capacity() > settings.max_particles.saturating_mul(2).max(16) {
            self.particles.shrink_to(settings.max_particles);
        }
    }

    /// Adds particles until either the requested count, per-tick budget, or
    /// resident capacity is reached. Invalid particles are rejected.
    pub fn spawn(&mut self, particle: Particle) -> bool {
        if !self.settings.enabled
            || !particle.is_valid()
            || self.particles.len() >= self.settings.max_particles
            || self.particles.len() >= self.particles.capacity()
            || self.spawned_this_tick >= self.settings.spawn_budget_per_tick
        {
            return false;
        }
        self.particles.push(particle);
        self.spawned_this_tick += 1;
        true
    }

    /// Advances simulation with a bounded delta to avoid large catch-up spikes.
    pub fn tick(&mut self, delta_seconds: f32) -> ParticleTickReport {
        self.spawned_this_tick = 0;
        if !self.settings.enabled {
            return ParticleTickReport::default();
        }
        if !delta_seconds.is_finite() || delta_seconds <= 0.0 {
            return ParticleTickReport::default();
        }
        let dt = delta_seconds.min(0.05);
        let dropped_time = delta_seconds > dt;
        for particle in &mut self.particles {
            particle.age_seconds += dt;
            particle.velocity[1] -= self.settings.gravity * dt;
            for axis in 0..3 {
                particle.position[axis] += particle.velocity[axis] * dt;
            }
        }
        let before = self.particles.len();
        self.particles
            .retain(|p| p.age_seconds < p.lifetime_seconds);
        ParticleTickReport {
            updated: self.particles.len(),
            expired: before - self.particles.len(),
            dropped_time,
        }
    }

    pub fn particles(&self) -> &[Particle] {
        &self.particles
    }

    pub fn len(&self) -> usize {
        self.particles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.particles.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.particles.capacity()
    }

    pub fn allocated_bytes(&self) -> usize {
        self.particles.capacity() * std::mem::size_of::<Particle>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn particle() -> Particle {
        Particle {
            position: [0.0, 1.0, 0.0],
            velocity: [1.0, 2.0, 0.0],
            age_seconds: 0.0,
            lifetime_seconds: 1.0,
            size: 0.1,
        }
    }

    #[test]
    fn constructor_clamps_untrusted_particle_capacity_and_settings() {
        let system = ParticleSystem::new(ParticleSettings {
            max_particles: usize::MAX,
            spawn_budget_per_tick: usize::MAX,
            gravity: f32::INFINITY,
            ..ParticleSettings::default()
        });
        assert_eq!(system.capacity(), 16_384);
        assert_eq!(system.settings().max_particles, 16_384);
        assert_eq!(system.settings().spawn_budget_per_tick, 16_384);
        assert_eq!(system.settings().gravity, 9.8);
    }

    #[test]
    fn spawn_obeys_capacity_and_per_tick_budget() {
        let mut system = ParticleSystem::new(ParticleSettings {
            max_particles: 4,
            spawn_budget_per_tick: 2,
            ..ParticleSettings::default()
        });
        assert!(system.spawn(particle()));
        assert!(system.spawn(particle()));
        assert!(!system.spawn(particle()));
        assert_eq!(system.len(), 2);
    }

    #[test]
    fn disabling_particles_prevents_spawning_and_simulation() {
        let mut system = ParticleSystem::new(ParticleSettings {
            enabled: false,
            ..ParticleSettings::default()
        });
        assert!(!system.spawn(particle()));
        assert_eq!(system.tick(0.016), ParticleTickReport::default());
    }

    #[test]
    fn simulation_clamps_large_delta_and_expires_particles() {
        let mut system = ParticleSystem::new(ParticleSettings::default());
        let mut short_lived = particle();
        short_lived.lifetime_seconds = 0.02;
        assert!(system.spawn(short_lived));
        let report = system.tick(1.0);
        assert!(report.dropped_time);
        assert_eq!(report.expired, 1);
        assert!(system.is_empty());
    }

    #[test]
    fn settings_reduce_live_capacity_and_clamp_unsafe_values() {
        let mut system = ParticleSystem::new(ParticleSettings::default());
        for _ in 0..10 {
            assert!(system.spawn(particle()));
        }
        system.set_settings(ParticleSettings {
            max_particles: 3,
            spawn_budget_per_tick: usize::MAX,
            gravity: f32::NAN,
            ..ParticleSettings::default()
        });
        assert_eq!(system.len(), 3);
        assert_eq!(system.settings().spawn_budget_per_tick, 3);
        assert_eq!(system.settings().gravity, 9.8);
    }
}
