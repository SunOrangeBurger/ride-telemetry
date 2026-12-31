use std::f64::consts::{PI, SQRT_2};

/// Second-order Butterworth low-pass.
///
/// Android treats the requested sensor rate as a hint, so the coefficients follow the
/// measured sample interval instead of assuming 50 Hz.
#[derive(Debug, Clone)]
pub struct LowPass {
    cutoff_hz: f64,
    dt_avg: f64,
    dt_design: f64,
    b0: f64,
    b1: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
    primed: bool,
}

impl LowPass {
    pub fn new(cutoff_hz: f64) -> Self {
        let mut f = Self {
            cutoff_hz,
            dt_avg: 0.0,
            dt_design: 0.0,
            b0: 0.0,
            b1: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
            primed: false,
        };
        f.design(0.02);
        f
    }

    fn design(&mut self, dt: f64) {
        // Below twice the cutoff the filter is undefined; pin it just inside the limit.
        let k = (PI * (self.cutoff_hz * dt).min(0.45)).tan();
        let norm = 1.0 / (1.0 + SQRT_2 * k + k * k);
        self.b0 = k * k * norm;
        self.b1 = 2.0 * self.b0;
        self.a1 = 2.0 * (k * k - 1.0) * norm;
        self.a2 = (1.0 - SQRT_2 * k + k * k) * norm;
        self.dt_avg = dt;
        self.dt_design = dt;
    }

    pub fn reset(&mut self) {
        self.primed = false;
    }

    pub fn step(&mut self, x: f64, dt: f64) -> f64 {
        self.dt_avg += 0.05 * (dt - self.dt_avg);
        if (self.dt_avg / self.dt_design - 1.0).abs() > 0.1 {
            self.design(self.dt_avg);
        }
        if !self.primed {
            // Start settled at the first value, so that a reset does not ring.
            self.z2 = x * (self.b0 - self.a2);
            self.z1 = x * (1.0 - self.b0);
            self.primed = true;
        }
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b0 * x - self.a2 * y;
        y
    }
}
