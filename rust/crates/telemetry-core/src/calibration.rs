use crate::types::CalibrationState;
use glam::{DQuat, DVec3};
use std::collections::VecDeque;

const HISTORY_MS: u64 = 5000;
const MIN_SPEED: f64 = 15.0 / 3.6;
const MAX_TURN_RATE: f64 = 5.0 * std::f64::consts::PI / 180.0;
const MIN_ACCEL: f64 = 0.3;

/// Finds which way is "forward" for a phone in an unknown position.
///
/// While the bike changes speed in a straight line, horizontal acceleration points along
/// the bike, and GPS says whether it is speeding up or slowing down. Regressing one on the
/// other gives the forward direction.
///
/// The direction is stored in the phone's frame. In the Earth frame it would only hold
/// until the first corner; stored this way, the phone's attitude carries it round bends.
#[derive(Debug, Clone, Default)]
pub struct ForwardCalibrator {
    history: VecDeque<Motion>,
    last_fix: Option<(u64, f64)>,
    total: Evidence,
    recent: Evidence,
    forward: Option<DVec3>,
}

#[derive(Debug, Clone)]
struct Motion {
    t_ms: u64,
    accel_phone: DVec3,
    yaw_rate: f64,
}

/// Running least-squares fit of `acceleration = gps_accel * forward`.
#[derive(Debug, Clone, Default)]
struct Evidence {
    sa: DVec3,
    ss: f64,
    aa: f64,
    n: u32,
}

impl Evidence {
    fn add(&mut self, s: f64, a: DVec3, decay: f64) {
        self.sa = self.sa * decay + a * s;
        self.ss = self.ss * decay + s * s;
        self.aa = self.aa * decay + a.length_squared();
        self.n += 1;
    }

    /// The forward direction, if GPS and the accelerometer agree on one.
    fn direction(&self) -> Option<DVec3> {
        if self.n < 3 || self.ss < 4.0 {
            return None;
        }
        let agreement = self.sa.length() / (self.ss * self.aa).sqrt();
        let scale = self.sa.length() / self.ss;
        (agreement > 0.75 && (0.5..1.6).contains(&scale)).then(|| self.sa.normalize())
    }
}

impl ForwardCalibrator {
    pub fn state(&self) -> CalibrationState {
        match (self.forward, self.total.n) {
            (Some(_), _) => CalibrationState::Locked,
            (None, 0) => CalibrationState::Uncalibrated,
            _ => CalibrationState::Calibrating,
        }
    }

    pub fn push_motion(&mut self, t_ms: u64, accel_earth: DVec3, attitude: DQuat, yaw_rate: f64) {
        while self.history.front().is_some_and(|m| m.t_ms + HISTORY_MS < t_ms) {
            self.history.pop_front();
        }
        let horizontal = accel_earth.with_z(0.0);
        self.history.push_back(Motion {
            t_ms,
            accel_phone: attitude.conjugate() * horizontal,
            yaw_rate,
        });
    }

    /// Learns from the interval since the previous fix. Returns true if forward changed.
    pub fn push_fix(&mut self, t_ms: u64, speed: f64) -> bool {
        let Some((t0, v0)) = self.last_fix.replace((t_ms, speed)) else {
            return false;
        };
        let dt = t_ms.saturating_sub(t0);
        if !(500..=2500).contains(&dt) || speed.min(v0) < MIN_SPEED {
            return false;
        }
        let (mut sum, mut turn, mut n) = (DVec3::ZERO, 0.0, 0u32);
        for m in self.history.iter().filter(|m| m.t_ms > t0 && m.t_ms <= t_ms) {
            sum += m.accel_phone;
            turn += m.yaw_rate.abs();
            n += 1;
        }
        let s = (speed - v0) / (dt as f64 / 1000.0);
        if n < 10 || turn / f64::from(n) > MAX_TURN_RATE || s.abs() < MIN_ACCEL {
            return false;
        }
        let a = sum / f64::from(n);
        self.total.add(s, a, 0.98);
        self.recent.add(s, a, 0.7);

        let Some(old) = self.forward else {
            self.forward = self.total.direction();
            return self.forward.is_some();
        };
        // If the latest evidence clearly points elsewhere, the phone has been moved.
        if let Some(d) = self.recent.direction()
            && d.dot(old) < 0.75
        {
            self.total = self.recent.clone();
            self.forward = Some(d);
            return true;
        }
        if let Some(d) = self.total.direction() {
            self.forward = Some(d);
        }
        false
    }

    /// Acceleration along the bike in m/s², once forward is known.
    pub fn longitudinal(&self, accel_earth: DVec3, attitude: DQuat) -> Option<f64> {
        let forward = (attitude * self.forward?).with_z(0.0);
        // Nearly vertical means that the phone was turned over; wait for a new fit.
        (forward.length() > 0.3).then(|| accel_earth.dot(forward.normalize()))
    }
}
