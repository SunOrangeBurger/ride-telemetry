use std::collections::VecDeque;

const HISTORY_MS: u64 = 3000;
const ACCEL_NOISE: f64 = 0.3; // (m/s²)²·s
const BIAS_NOISE: f64 = 0.002;

/// Fuses longitudinal acceleration with GPS speed. The state is forward speed and the
/// accelerometer's bias along the bike.
///
/// A GPS fix describes a moment that has already passed when it arrives, so a correction
/// is measured against the speed estimate from the fix's own time.
#[derive(Debug, Clone)]
pub struct SpeedKalman {
    v: f64,
    b: f64,
    p_vv: f64,
    p_vb: f64,
    p_bb: f64,
    history: VecDeque<(u64, f64)>,
}

impl Default for SpeedKalman {
    fn default() -> Self {
        Self::new()
    }
}

impl SpeedKalman {
    pub fn new() -> Self {
        Self {
            v: 0.0,
            b: 0.0,
            p_vv: 25.0,
            p_vb: 0.0,
            p_bb: 0.25,
            history: VecDeque::new(),
        }
    }

    pub fn speed(&self) -> f64 {
        self.v
    }

    pub fn bias(&self) -> f64 {
        self.b
    }

    /// Advances with a measured forward acceleration.
    pub fn predict(&mut self, t_ms: u64, accel: f64, dt: f64) {
        self.v = (self.v + (accel - self.b) * dt).max(0.0);
        self.p_vv += dt * (dt * self.p_bb - 2.0 * self.p_vb) + ACCEL_NOISE * dt;
        self.p_vb -= dt * self.p_bb;
        self.p_bb += BIAS_NOISE * dt;
        self.remember(t_ms);
    }

    /// Advances without knowing the acceleration, so that the next fix dominates.
    pub fn coast(&mut self, t_ms: u64, dt: f64) {
        self.p_vv = (self.p_vv + 16.0 * dt).min(100.0);
        self.remember(t_ms);
    }

    /// Forgets the bias, for when the forward axis has just been found or has changed.
    pub fn reset_bias(&mut self) {
        self.b = 0.0;
        self.p_vb = 0.0;
        self.p_bb = 0.25;
    }

    pub fn correct(&mut self, t_ms: u64, speed: f64, sigma: f64) {
        let idx = self.history.partition_point(|h| h.0 < t_ms);
        let then = self.history.get(idx).map_or(self.v, |h| h.1);
        let innovation = speed - then;
        let s = self.p_vv + sigma * sigma;
        let (kv, kb) = (self.p_vv / s, self.p_vb / s);
        self.v = (self.v + kv * innovation).max(0.0);
        self.b = (self.b + kb * innovation).clamp(-2.0, 2.0);
        self.p_bb -= kb * self.p_vb;
        self.p_vb *= 1.0 - kv;
        self.p_vv *= 1.0 - kv;
        for h in self.history.iter_mut().skip(idx) {
            h.1 = (h.1 + kv * innovation).max(0.0);
        }
    }

    fn remember(&mut self, t_ms: u64) {
        while self.history.front().is_some_and(|h| h.0 + HISTORY_MS < t_ms) {
            self.history.pop_front();
        }
        self.history.push_back((t_ms, self.v));
    }
}
