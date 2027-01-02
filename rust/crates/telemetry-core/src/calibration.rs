use crate::types::CalibrationState;
use glam::{DQuat, DVec3};
use std::collections::VecDeque;

const HISTORY_MS: u64 = 5000;
const MIN_SPEED: f64 = 15.0 / 3.6;
const MAX_TURN_RATE: f64 = 5.0 * std::f64::consts::PI / 180.0;
const MIN_ACCEL: f64 = 0.3;
/// How far a phone's GPS speed may trail its motion sensors. Filtering inside the GPS
/// receiver delays it by up to a second, and each phone differs, so the best fit decides.
const LAGS_MS: [u64; 4] = [0, 400, 800, 1200];
/// How well the sensors must match GPS before they are trusted, and when to stop.
///
/// On a mount they nearly always do. In a pocket the phone moves by itself about as much
/// as the bike does, and on real rides agreement stayed near 0.6: enough to tell the
/// direction, but the forces would show peaks that never happened. GPS does better then.
const TRUST: f64 = 0.8;
const DISTRUST: f64 = 0.65;
const TOTAL_DECAY: f64 = 0.98;
const RECENT_DECAY: f64 = 0.7;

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
    fits: [Fit; LAGS_MS.len()],
    lag_ms: u64,
    forward: Option<DVec3>,
}

#[derive(Debug, Clone)]
struct Motion {
    t_ms: u64,
    accel_phone: DVec3,
    yaw_rate: f64,
}

/// What is known if GPS trails by one of [`LAGS_MS`].
#[derive(Debug, Clone, Default)]
struct Fit {
    total: Evidence,
    recent: Evidence,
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

    /// 1 when GPS and the accelerometer match perfectly, 0 when they are unrelated.
    fn agreement(&self) -> f64 {
        self.sa.length() / (self.ss * self.aa).sqrt().max(1e-9)
    }

    /// The forward direction, if GPS and the accelerometer agree on one.
    fn direction(&self) -> Option<DVec3> {
        if self.n < 4 || self.ss < 4.0 {
            return None;
        }
        let scale = self.sa.length() / self.ss;
        // Few readings can agree by luck, so they have to agree better.
        let doubt = (1.0 - self.agreement()) * (1.0 + 6.0 / f64::from(self.n));
        (1.0 - doubt > TRUST && (0.5..1.6).contains(&scale)).then(|| self.sa.normalize())
    }
}

impl ForwardCalibrator {
    pub fn state(&self) -> CalibrationState {
        match (self.forward, self.fits[0].total.n) {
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
        let s = (speed - v0) / (dt as f64 / 1000.0);
        if s.abs() < MIN_ACCEL {
            return false;
        }
        for (fit, lag) in self.fits.iter_mut().zip(LAGS_MS) {
            let (from, to) = (t0.saturating_sub(lag), t_ms.saturating_sub(lag));
            let (mut sum, mut turn, mut n) = (DVec3::ZERO, 0.0, 0u32);
            for m in self.history.iter().filter(|m| m.t_ms > from && m.t_ms <= to) {
                sum += m.accel_phone;
                turn += m.yaw_rate;
                n += 1;
            }
            // The net turn, so that a phone twisting to and fro does not count as a corner.
            if n < 10 || (turn / f64::from(n)).abs() > MAX_TURN_RATE {
                continue;
            }
            let a = sum / f64::from(n);
            fit.total.add(s, a, TOTAL_DECAY);
            fit.recent.add(s, a, RECENT_DECAY);
        }
        self.update()
    }

    /// Returns true if forward was found, lost or changed.
    fn update(&mut self) -> bool {
        let best = |evidence: fn(&Fit) -> &Evidence| {
            (0..LAGS_MS.len())
                .filter_map(|i| evidence(&self.fits[i]).direction().map(|d| (i, d)))
                .max_by(|a, b| {
                    let agreement = |i: usize| evidence(&self.fits[i]).agreement();
                    agreement(a.0).total_cmp(&agreement(b.0))
                })
        };
        let total = best(|f| &f.total);
        let recent = best(|f| &f.recent);
        // If the latest evidence clearly points elsewhere, the phone has been moved.
        if let (Some(old), Some((i, d))) = (self.forward, recent)
            && d.dot(old) < 0.75
        {
            for fit in &mut self.fits {
                fit.total = fit.recent.clone();
            }
            self.forward = Some(d);
            self.lag_ms = LAGS_MS[i];
            return true;
        }
        let Some((i, d)) = total else {
            let agreement = self.fits.iter().map(|f| f.total.agreement()).fold(0.0, f64::max);
            return agreement < DISTRUST && self.forward.take().is_some();
        };
        self.lag_ms = LAGS_MS[i];
        self.forward.replace(d).is_none()
    }

    /// How far GPS speed trails the motion sensors, as far as is known.
    pub fn lag_ms(&self) -> u64 {
        self.lag_ms
    }

    /// Acceleration along the bike in m/s², once forward is known.
    pub fn longitudinal(&self, accel_earth: DVec3, attitude: DQuat) -> Option<f64> {
        let forward = (attitude * self.forward?).with_z(0.0);
        // Nearly vertical means that the phone was turned over; wait for a new fit.
        (forward.length() > 0.3).then(|| accel_earth.dot(forward.normalize()))
    }
}
