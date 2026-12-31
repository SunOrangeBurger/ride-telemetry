/// Sums climbs and descents, ignoring wobble smaller than the threshold.
#[derive(Debug, Clone)]
pub struct ElevationTracker {
    threshold_m: f64,
    reference: Option<f64>,
    gain: f64,
    loss: f64,
}

impl ElevationTracker {
    pub fn new(threshold_m: f64) -> Self {
        Self {
            threshold_m,
            reference: None,
            gain: 0.0,
            loss: 0.0,
        }
    }

    pub fn push(&mut self, alt_m: f64) {
        let Some(r) = self.reference else {
            self.reference = Some(alt_m);
            return;
        };
        let d = alt_m - r;
        if d.abs() >= self.threshold_m {
            if d > 0.0 {
                self.gain += d;
            } else {
                self.loss -= d;
            }
            self.reference = Some(alt_m);
        }
    }

    pub fn gain(&self) -> f64 {
        self.gain
    }

    pub fn loss(&self) -> f64 {
        self.loss
    }
}

/// Altitude in the standard atmosphere. Only differences are used, so the day's sea-level
/// pressure does not matter.
pub fn pressure_altitude_m(hpa: f64) -> f64 {
    44_330.0 * (1.0 - (hpa / 1013.25).powf(0.190_295))
}
