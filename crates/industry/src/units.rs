//! Physical electrical units used by the deterministic 20 Hz power simulation.
//!
//! Power ratings are expressed in watts (W). Energy accumulated by one fixed
//! simulation tick is stored as watt-ticks: one watt-tick is one watt supplied
//! for 1/20 second. This keeps simulation arithmetic integer-only and exact.

use crate::power::POWER_TICKS_PER_SECOND;

/// Instantaneous or average electrical power, in watts (W).
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct PowerWatts(pub u64);

impl PowerWatts {
    pub const ZERO: Self = Self(0);

    pub const fn from_watts(watts: u64) -> Self {
        Self(watts)
    }

    pub const fn as_watts(self) -> u64 {
        self.0
    }

    pub fn as_kilowatts(self) -> f64 {
        self.0 as f64 / 1_000.0
    }

    /// Energy produced by holding this power for the given number of fixed ticks.
    pub fn energy_for_ticks(self, ticks: u64) -> EnergyWattTicks {
        EnergyWattTicks(self.0.saturating_mul(ticks))
    }
}

/// Integer energy accumulator. One unit is one watt supplied for one fixed tick.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct EnergyWattTicks(pub u64);

impl EnergyWattTicks {
    pub const ZERO: Self = Self(0);

    pub const fn from_watt_ticks(value: u64) -> Self {
        Self(value)
    }

    pub const fn as_watt_ticks(self) -> u64 {
        self.0
    }

    /// Converts accumulated fixed-tick energy to joules.
    pub fn as_joules(self) -> f64 {
        self.0 as f64 / f64::from(POWER_TICKS_PER_SECOND)
    }

    /// Converts accumulated fixed-tick energy to watt-hours (Wh).
    pub fn as_watt_hours(self) -> f64 {
        self.0 as f64 / (f64::from(POWER_TICKS_PER_SECOND) * 3_600.0)
    }

    /// Converts accumulated fixed-tick energy to kilowatt-hours (kWh).
    pub fn as_kilowatt_hours(self) -> f64 {
        self.as_watt_hours() / 1_000.0
    }

    pub fn saturating_add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}

#[cfg(test)]
mod tests {
    use super::{EnergyWattTicks, PowerWatts};

    #[test]
    fn power_integrates_into_real_world_energy_units() {
        let one_kw = PowerWatts::from_watts(1_000);
        let one_second = one_kw.energy_for_ticks(20);
        let one_hour = one_kw.energy_for_ticks(20 * 60 * 60);

        assert!((one_second.as_joules() - 1_000.0).abs() < f64::EPSILON);
        assert!((one_hour.as_watt_hours() - 1_000.0).abs() < f64::EPSILON);
        assert!((one_hour.as_kilowatt_hours() - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn energy_accumulation_saturates_instead_of_wrapping() {
        assert_eq!(
            EnergyWattTicks(u64::MAX).saturating_add(EnergyWattTicks(1)),
            EnergyWattTicks(u64::MAX)
        );
    }
}
