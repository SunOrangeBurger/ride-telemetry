//! Synthetic rides with known true motion, for tests and for the in-app demo ride.
//!
//! These follow ideal physics plus simple noise. They show that the pipeline is correct,
//! not that its thresholds suit real roads; only recorded rides can show that.

use crate::G;
use crate::rawlog::Batch;
use crate::types::{BaroSample, GpsFix, ImuSample};
use glam::{DQuat, DVec3};

const IMU_MS: u64 = 20;
const START_LAT: f64 = 12.97;
const START_LON: f64 = 77.59;

#[derive(Debug, Clone)]
pub struct Pothole {
    pub at_s: f64,
    pub duration_s: f64,
    pub vertical_g: f64,
    pub backward_g: f64,
}

#[derive(Debug, Clone)]
struct Segment {
    duration_s: f64,
    accel: f64,
    /// rad/s, positive to the right.
    turn: f64,
    mount: DQuat,
}

#[derive(Debug, Clone)]
pub struct SynthRide {
    /// Phone-to-bike rotation, where the bike's axes are X right, Y forward, Z up.
    mount: DQuat,
    pub potholes: Vec<Pothole>,
    /// Periods without GPS, in seconds from the start.
    pub gps_blackouts: Vec<(f64, f64)>,
    pub gps_latency_ms: u64,
    pub start_ms: u64,
    segments: Vec<Segment>,
}

impl SynthRide {
    pub fn new(mount: DQuat) -> Self {
        Self {
            mount,
            potholes: vec![],
            gps_blackouts: vec![],
            gps_latency_ms: 0,
            start_ms: 1_700_000_000_000,
            segments: vec![],
        }
    }

    /// A short city ride that shows off every feature.
    pub fn demo(start_ms: u64) -> Self {
        let mut r = Self::new(DQuat::from_euler(glam::EulerRot::ZYX, 0.3, 0.1, 0.9))
            .hold(4.0)
            .accel(1.8, 6.0)
            .hold(5.0)
            .accel(-1.2, 3.0)
            .accel(1.4, 4.0)
            .hold(8.0)
            .turn(0.25, 5.0)
            .hold(6.0)
            .accel(-5.2, 1.3)
            .hold(3.0)
            .accel(-1.5, 5.0)
            .hold(9.0)
            .accel(4.6, 3.4)
            .accel(2.6, 5.2)
            .hold(14.0)
            .accel(-2.0, 4.0)
            .turn(-0.30, 4.0)
            .hold(6.0)
            .accel(1.6, 3.0)
            .hold(22.0)
            .accel(-7.4, 1.6)
            .hold(4.0)
            .accel(1.5, 5.0)
            .turn(0.32, 4.5)
            .hold(10.0)
            .accel(-2.0, 10.0)
            .hold(3.0);
        r.start_ms = start_ms;
        for at_s in [33.0, 36.0, 118.0] {
            r.potholes.push(Pothole {
                at_s,
                duration_s: 0.08,
                vertical_g: 2.6,
                backward_g: 1.0,
            });
        }
        r.gps_blackouts.push((122.0, 133.0));
        r
    }

    fn segment(mut self, duration_s: f64, accel: f64, turn: f64) -> Self {
        let mount = self.mount;
        self.segments.push(Segment {
            duration_s,
            accel,
            turn,
            mount,
        });
        self
    }

    pub fn hold(self, seconds: f64) -> Self {
        self.segment(seconds, 0.0, 0.0)
    }

    pub fn accel(self, mps2: f64, seconds: f64) -> Self {
        self.segment(seconds, mps2, 0.0)
    }

    pub fn turn(self, rad_per_s_right: f64, seconds: f64) -> Self {
        self.segment(seconds, 0.0, rad_per_s_right)
    }

    /// Moves the phone from here on, with a second of steady riding.
    pub fn remount(mut self, mount: DQuat) -> Self {
        self.mount = mount;
        self.hold(1.0)
    }

    pub fn duration_s(&self) -> f64 {
        self.segments.iter().map(|s| s.duration_s).sum()
    }

    pub fn final_speed(&self) -> f64 {
        self.truth().0
    }

    pub fn true_top_speed(&self) -> f64 {
        self.truth().1
    }

    pub fn true_distance_m(&self) -> f64 {
        self.truth().2
    }

    fn truth(&self) -> (f64, f64, f64) {
        self.segments.iter().fold((0.0, 0.0, 0.0), |(v, top, d), s| {
            let end = f64::max(v + s.accel * s.duration_s, 0.0);
            let t = if s.accel < 0.0 {
                s.duration_s.min(-v / s.accel)
            } else {
                s.duration_s
            };
            (end, f64::max(top, end), d + (v + end) / 2.0 * t)
        })
    }

    /// The ride as the phone would deliver it, cut into batches of `batch_ms`.
    pub fn batches(&self, batch_ms: u64) -> Vec<Batch> {
        let total_ms = (self.duration_s() * 1000.0) as u64;
        let mut out = vec![Batch::default(); (total_ms / batch_ms + 1) as usize];
        let last = out.len() - 1;
        let mut noise = Noise(0x9E37_79B9_7F4A_7C15);
        let (mut v, mut bearing) = (0.0_f64, 0.6_f64);
        let (mut lat, mut lon) = (START_LAT, START_LON);
        let (mut seg, mut seg_end) = (0, self.segments.first().map_or(0.0, |s| s.duration_s));
        let dt = IMU_MS as f64 / 1000.0;

        for step in 1..=total_ms / IMU_MS {
            let ms = step * IMU_MS;
            let t = ms as f64 / 1000.0;
            while t > seg_end + 1e-9 && seg + 1 < self.segments.len() {
                seg += 1;
                seg_end += self.segments[seg].duration_s;
            }
            let s = &self.segments[seg];
            let accel = if v <= 0.0 { s.accel.max(0.0) } else { s.accel };
            v = (v + accel * dt).max(0.0);
            bearing += s.turn * dt;
            lat += v * dt * bearing.cos() / 111_195.0;
            lon += v * dt * bearing.sin() / (111_195.0 * lat.to_radians().cos());

            let forward = DVec3::new(bearing.sin(), bearing.cos(), 0.0);
            let right = DVec3::new(bearing.cos(), -bearing.sin(), 0.0);
            let buzz = 1.2 * (std::f64::consts::TAU * 17.0 * t).sin();
            let mut a = forward * (accel + buzz * 0.6) + right * (v * s.turn) + DVec3::Z * buzz;
            a += DVec3::new(noise.next(), noise.next(), noise.next()) * 0.2;
            for p in &self.potholes {
                if t >= p.at_s && t < p.at_s + p.duration_s {
                    a += DVec3::Z * p.vertical_g * G - forward * p.backward_g * G;
                }
            }
            let lean = (v * s.turn / G).atan();
            let attitude = DQuat::from_rotation_z(-bearing) * DQuat::from_rotation_y(lean) * s.mount;
            let a = attitude.conjugate() * a;
            let slot = ((ms / batch_ms) as usize).min(last);
            let timestamp_ms = self.start_ms + ms;
            out[slot].imu.push(ImuSample {
                timestamp_ms,
                lin_accel_x: a.x as f32,
                lin_accel_y: a.y as f32,
                lin_accel_z: a.z as f32,
                rot_w: attitude.w as f32,
                rot_x: attitude.x as f32,
                rot_y: attitude.y as f32,
                rot_z: attitude.z as f32,
            });

            let altitude = 920.0 + 12.0 * (t / 40.0).sin();
            if ms.is_multiple_of(500) {
                let pressure = 1013.25 * (1.0 - altitude / 44_330.0).powf(1.0 / 0.190_295);
                out[slot].baro.push(BaroSample {
                    timestamp_ms,
                    pressure_hpa: pressure as f32,
                });
            }
            if ms.is_multiple_of(1000) && !self.gps_blackouts.iter().any(|b| t >= b.0 && t < b.1) {
                let slot = (((ms + self.gps_latency_ms) / batch_ms) as usize).min(last);
                out[slot].gps.push(GpsFix {
                    timestamp_ms,
                    lat,
                    lon,
                    alt_m: altitude,
                    speed_mps: (v + 0.1 * noise.next()).max(0.0) as f32,
                    bearing_deg: if v > 1.0 {
                        bearing.to_degrees().rem_euclid(360.0) as f32
                    } else {
                        f32::NAN
                    },
                    accuracy_m: 4.0,
                    speed_accuracy_mps: 0.3,
                });
            }
        }
        out
    }
}

/// Repeatable noise in -1..1, so that a failing test fails every time.
struct Noise(u64);

impl Noise {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
}
