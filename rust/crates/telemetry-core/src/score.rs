use crate::types::RideTotals;

const MIN_SCORED_DISTANCE_M: f64 = 500.0;

impl RideTotals {
    /// Mean speed while moving.
    pub fn avg_moving_speed_mps(&self) -> f64 {
        per_second(self.distance_m, self.moving_ms)
    }

    /// Mean speed including stops.
    pub fn avg_total_speed_mps(&self) -> f64 {
        per_second(self.distance_m, self.elapsed_ms)
    }

    /// Riding smoothness from 0 to 100, or `None` when the ride is too short to judge.
    /// Potholes are the road's fault and do not count.
    pub fn smoothness_score(&self) -> Option<u32> {
        if self.distance_m < MIN_SCORED_DISTANCE_M || self.moving_ms == 0 {
            return None;
        }
        // Rides under 5 km are scored as 5 km, so that one hard stop is not ruinous.
        let tens_of_km = (self.distance_m / 10_000.0).max(0.5);
        let events = 6.0 * f64::from(self.hard_brakes)
            + 12.0 * f64::from(self.emergency_brakes)
            + 4.0 * f64::from(self.launches);
        let rms = (self.accel_sq_integral * 1000.0 / self.moving_ms as f64).sqrt();
        let unsteady = ((rms - 0.7) * 20.0).clamp(0.0, 25.0);
        Some((100.0 - events / tens_of_km - unsteady).clamp(0.0, 100.0).round() as u32)
    }
}

fn per_second(distance_m: f64, ms: u64) -> f64 {
    if ms == 0 {
        0.0
    } else {
        distance_m * 1000.0 / ms as f64
    }
}
