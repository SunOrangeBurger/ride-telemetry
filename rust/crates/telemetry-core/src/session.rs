use crate::G;
use crate::calibration::ForwardCalibrator;
use crate::elevation::{ElevationTracker, pressure_altitude_m};
use crate::events::{ImpulseDetector, Sustained, SustainedDetector};
use crate::filter::LowPass;
use crate::geo::{LatLon, distance_m};
use crate::kalman::SpeedKalman;
use crate::orientation::{rotate_to_earth, yaw_rate};
use crate::splits::SplitTimer;
use crate::types::*;
use glam::{DQuat, DVec3};

const MAX_ACCURACY_M: f32 = 35.0;
const ELEVATION_ACCURACY_M: f32 = 20.0;
const GPS_TIMEOUT_MS: u64 = 4000;
/// How long a change of speed between two fixes stands for the present.
const GPS_ACCEL_MS: u64 = 2500;
/// Without GPS, integrated acceleration drifts too far to be useful after this long.
const DEAD_RECKON_MS: u64 = 10_000;
/// Longer sensor gaps restart the filters.
const SENSOR_GAP_MS: u64 = 200;
/// A longer hole than this is a clock jump, not a pause in the data.
const CLOCK_JUMP_MS: u64 = 600_000;
const MOVING_SPEED: f64 = 2.0 / 3.6;
const RESUME_SPEED: f64 = 4.0 / 3.6;
const AUTO_PAUSE_MS: u64 = 5000;
const STILL_VARIANCE: f64 = 0.25;
const MAX_YAW_RATE: f64 = 3.0;
/// Slower than this, forces come from handling the phone rather than from riding.
const MIN_FORCE_SPEED: f64 = 2.0;
const JOLT_G: f64 = 1.0;
const JOLT_ECHO_MS: u64 = 300;

/// Processes one ride. Feed it sensor batches in the order they arrive.
///
/// Neither bad input nor missing sensors is an error: unusable samples are ignored, and
/// without motion sensors the session falls back to GPS alone.
pub struct TelemetrySession {
    config: TelemetryConfig,
    totals: RideTotals,
    resumed_gain: f64,
    resumed_loss: f64,

    accel_filter: LowPass,
    yaw_filter: LowPass,
    still_filters: [LowPass; 2],
    kalman: SpeedKalman,
    calibrator: ForwardCalibrator,
    brake: SustainedDetector,
    launch: SustainedDetector,
    corner_left: SustainedDetector,
    corner_right: SustainedDetector,
    impulse: ImpulseDetector,
    split_timer: SplitTimer,
    baro_elevation: ElevationTracker,
    gps_elevation: ElevationTracker,
    baro_alt: Option<f64>,
    /// GPS height minus barometric height, averaged over about half a minute.
    baro_offset: Option<f64>,
    last_jolt_ms: Option<u64>,

    paused: bool,
    auto_paused: bool,
    still_since: Option<u64>,
    still_mean: DVec3,
    still_var: f64,

    now_ms: Option<u64>,
    last_imu: Option<(u64, DQuat)>,
    pending_fixes: Vec<GpsFix>,
    batches_waiting: u32,
    fix: Option<Fix>,
    gps_accel: f64,

    long_g: f64,
    lat_g: f64,
    peak_long_g: f64,
    peak_lat_g: f64,
    last_point_ms: Option<u64>,
    out: TickOutput,
}

#[derive(Debug, Clone)]
struct Fix {
    t_ms: u64,
    pos: LatLon,
    alt_m: f64,
    accuracy_m: f32,
    speed: f64,
}

impl TelemetrySession {
    pub fn new(config: TelemetryConfig) -> Self {
        Self::resume(config, RideTotals::default())
    }

    /// Continues a ride from its saved totals. Calibration starts again.
    pub fn resume(config: TelemetryConfig, totals: RideTotals) -> Self {
        let corner = || SustainedDetector::new(config.corner_g, f64::INFINITY, config.corner_min_ms);
        Self {
            resumed_gain: totals.elevation_gain_m,
            resumed_loss: totals.elevation_loss_m,
            totals,
            accel_filter: LowPass::new(config.lowpass_hz),
            yaw_filter: LowPass::new(2.0),
            still_filters: [LowPass::new(2.0), LowPass::new(2.0)],
            kalman: SpeedKalman::new(),
            calibrator: ForwardCalibrator::default(),
            brake: SustainedDetector::new(config.hard_brake_g, config.emergency_brake_g, config.brake_min_ms),
            launch: SustainedDetector::new(config.launch_g, f64::INFINITY, config.launch_min_ms),
            corner_left: corner(),
            corner_right: corner(),
            impulse: ImpulseDetector::new(config.pothole_g, config.pothole_max_ms),
            split_timer: SplitTimer::default(),
            baro_elevation: ElevationTracker::new(2.0),
            gps_elevation: ElevationTracker::new(8.0),
            baro_alt: None,
            baro_offset: None,
            last_jolt_ms: None,
            paused: false,
            auto_paused: false,
            still_since: None,
            still_mean: DVec3::ZERO,
            still_var: 0.0,
            now_ms: None,
            last_imu: None,
            pending_fixes: vec![],
            batches_waiting: 0,
            fix: None,
            gps_accel: 0.0,
            long_g: 0.0,
            lat_g: 0.0,
            peak_long_g: 0.0,
            peak_lat_g: 0.0,
            last_point_ms: None,
            out: TickOutput::default(),
            config,
        }
    }

    /// Pauses or continues at the rider's request.
    pub fn set_paused(&mut self, paused: bool) {
        if self.paused != paused {
            self.paused = paused;
            self.auto_paused = false;
            self.still_since = None;
            self.restart_filters();
            self.split_timer.reset();
            // The sensors may have been off in between, so the clock starts afresh.
            self.now_ms = None;
            self.last_imu = None;
        }
    }

    pub fn ingest(&mut self, imu: &[ImuSample], gps: &[GpsFix], baro: &[BaroSample]) -> TickOutput {
        for b in baro {
            self.on_baro(b);
        }
        self.pending_fixes.extend(gps.iter().cloned());
        self.pending_fixes.sort_by_key(|f| f.timestamp_ms);
        for s in imu {
            // A fix is applied only once the motion samples up to its time are in.
            while self
                .pending_fixes
                .first()
                .is_some_and(|f| f.timestamp_ms < s.timestamp_ms)
            {
                let f = self.pending_fixes.remove(0);
                self.on_fix(&f);
            }
            self.on_imu(s);
        }
        self.batches_waiting = if self.pending_fixes.is_empty() {
            0
        } else {
            self.batches_waiting + 1
        };
        let imu_t = self.last_imu.map(|i| i.0);
        let sensors_silent = imu_t.is_none() || self.batches_waiting > 5;
        while let Some(f) = self.pending_fixes.first()
            && (sensors_silent || imu_t.is_some_and(|t| f.timestamp_ms <= t))
        {
            let f = self.pending_fixes.remove(0);
            self.on_fix(&f);
        }
        self.take_output()
    }

    /// Closes the ride, including any fix or event still in progress.
    pub fn finish(&mut self) -> TickOutput {
        for f in std::mem::take(&mut self.pending_fixes) {
            self.on_fix(&f);
        }
        let v = self.kalman.speed();
        let done = self.brake.finish(v);
        self.emit_brake(done);
        let done = self.launch.finish(v);
        self.emit(EventType::AggressiveLaunch, 1.0, done);
        let done = self.corner_right.finish(v);
        self.emit(EventType::HardCorner, 1.0, done);
        let done = self.corner_left.finish(v);
        self.emit(EventType::HardCorner, -1.0, done);
        self.take_output()
    }

    fn take_output(&mut self) -> TickOutput {
        let mut out = std::mem::take(&mut self.out);
        out.hud = HudSnapshot {
            speed_mps: self.kalman.speed() as f32,
            longitudinal_g: self.long_g as f32,
            lateral_g: self.lat_g as f32,
            lean_deg: lean_deg(self.lat_g),
            calibration: self.calibrator.state(),
            motion: self.motion(),
            gps_ok: self.fix.is_some() && !self.gps_lost(),
        };
        out.totals = self.totals.clone();
        out
    }

    fn motion(&self) -> MotionState {
        if self.paused {
            MotionState::Paused
        } else if self.auto_paused {
            MotionState::AutoPaused
        } else {
            MotionState::Moving
        }
    }

    fn gps_age_ms(&self) -> u64 {
        match (self.now_ms, &self.fix) {
            (Some(now), Some(f)) => now.saturating_sub(f.t_ms),
            _ => u64::MAX,
        }
    }

    fn gps_lost(&self) -> bool {
        self.gps_age_ms() > GPS_TIMEOUT_MS
    }

    fn restart_filters(&mut self) {
        self.accel_filter.reset();
        self.yaw_filter.reset();
        self.still_filters.iter_mut().for_each(LowPass::reset);
        self.brake.reset();
        self.launch.reset();
        self.corner_left.reset();
        self.corner_right.reset();
        self.impulse.reset();
        self.long_g = 0.0;
        self.lat_g = 0.0;
    }

    fn on_imu(&mut self, s: &ImuSample) {
        let Some((accel, attitude)) = rotate_to_earth(s) else {
            return;
        };
        let t = s.timestamp_ms;
        let Some((prev_t, prev_attitude)) = self.last_imu else {
            self.last_imu = Some((t, attitude));
            self.advance(t, self.kalman.speed());
            return;
        };
        if t <= prev_t {
            return;
        }
        self.last_imu = Some((t, attitude));
        let gap = t - prev_t;
        let dt = gap as f64 / 1000.0;
        if gap > SENSOR_GAP_MS {
            self.restart_filters();
            self.kalman.coast(t, dt.min(5.0));
            self.advance(t, self.kalman.speed());
            return;
        }

        let raw_yaw = yaw_rate(prev_attitude, attitude, dt);
        let raw_yaw = if raw_yaw.abs() < MAX_YAW_RATE {
            raw_yaw
        } else {
            0.0
        };
        let yaw = self.yaw_filter.step(raw_yaw, dt);
        self.update_stillness(accel, dt);
        self.calibrator.push_motion(t, accel, attitude, yaw);

        let raw_long = self.calibrator.longitudinal(accel, attitude);
        match raw_long {
            Some(a) if self.gps_age_ms() <= DEAD_RECKON_MS => self.kalman.predict(t, a, dt),
            _ => self.kalman.coast(t, dt),
        }
        let v = self.kalman.speed();
        self.long_g = match raw_long {
            Some(a) => self.accel_filter.step(a, dt) / G,
            None if self.gps_age_ms() <= GPS_ACCEL_MS => self.gps_accel / G,
            None => 0.0,
        };
        // Lateral force comes from speed and turn rate, not from the accelerometer: in a
        // steady corner the phone's gravity estimate leans with the bike and hides it.
        self.lat_g = -yaw * v / G;

        self.advance(t, v);
        if !self.paused {
            self.detect(t, dt, accel.z.abs() / G, raw_long.is_some());
        }
        self.maybe_emit_point(t);
    }

    fn detect(&mut self, t: u64, dt: f64, vertical_g: f64, calibrated: bool) {
        let v = self.kalman.speed();
        if v > MIN_FORCE_SPEED && !self.jolted(t, vertical_g) {
            let totals = &mut self.totals;
            totals.max_lateral_g = totals.max_lateral_g.max(self.lat_g.abs() as f32);
            totals.max_accel_g = totals.max_accel_g.max(self.long_g as f32);
            totals.max_brake_g = totals.max_brake_g.max(-self.long_g as f32);
        }
        // Until the sensors can be trusted this is GPS's average over a second. It misses a
        // short stab at the brakes, but not a hard stop.
        let done = self.brake.push(t, -self.long_g, v);
        self.emit_brake(done);
        let done = self.launch.push(t, self.long_g, v);
        self.emit(EventType::AggressiveLaunch, 1.0, done);
        if calibrated {
            // GPS alone gives speed once a second, which is too coarse to time a start.
            let mut splits = std::mem::take(&mut self.out.splits);
            let known = splits.len();
            self.split_timer.push(t, v, &mut splits);
            splits[known..].iter().for_each(|s| self.record_best(s));
            self.out.splits = splits;
            self.totals.accel_sq_integral += self.moving_accel_sq(dt);
        }
        let done = self.corner_right.push(t, self.lat_g, v);
        self.emit(EventType::HardCorner, 1.0, done);
        let done = self.corner_left.push(t, -self.lat_g, v);
        self.emit(EventType::HardCorner, -1.0, done);
        if let Some((start_ms, duration_ms, peak)) = self.impulse.push(t, vertical_g)
            && v > RESUME_SPEED
        {
            let hit = Sustained {
                start_ms,
                duration_ms,
                peak,
                start_speed: v,
                end_speed: v,
                severe: false,
            };
            self.emit(EventType::RoughRoad, 1.0, Some(hit));
        }
    }

    /// True just after a jolt, while it still echoes through the filter. Potholes would
    /// otherwise hold every braking record.
    fn jolted(&mut self, t: u64, vertical_g: f64) -> bool {
        if vertical_g > JOLT_G {
            self.last_jolt_ms = Some(t);
        }
        self.last_jolt_ms.is_some_and(|j| t < j + JOLT_ECHO_MS)
    }

    fn on_fix(&mut self, f: &GpsFix) {
        let pos = LatLon::new(f.lat, f.lon);
        // Written so that a missing (NaN) accuracy is rejected as well.
        let accurate = f.accuracy_m > 0.0 && f.accuracy_m <= MAX_ACCURACY_M;
        let newer = self.fix.as_ref().is_none_or(|p| f.timestamp_ms > p.t_ms);
        if !pos.is_valid() || !accurate || !newer {
            return;
        }
        let t = f.timestamp_ms;
        let prev = self.fix.take();
        let speed = if f.speed_mps.is_finite() && f.speed_mps >= 0.0 {
            f64::from(f.speed_mps)
        } else {
            prev.as_ref()
                .map_or(0.0, |p| distance_m(p.pos, pos) * 1000.0 / (t - p.t_ms) as f64)
        };
        self.gps_accel = match &prev {
            // Two fixes close together would turn a small error in speed into a large force.
            Some(p) if t - p.t_ms < 500 => self.gps_accel,
            Some(p) if t - p.t_ms <= GPS_TIMEOUT_MS => (speed - p.speed) * 1000.0 / (t - p.t_ms) as f64,
            _ => 0.0,
        };
        let alt_m = self.height(f.alt_m);
        self.fix = Some(Fix {
            t_ms: t,
            pos,
            alt_m,
            accuracy_m: f.accuracy_m,
            speed,
        });

        let gps_only = self.last_imu.is_none_or(|(imu_t, _)| t > imu_t + 1000);
        let v_before = self.kalman.speed();
        if gps_only && let Some(now) = self.now_ms {
            self.kalman
                .coast(t, (t.saturating_sub(now) as f64 / 1000.0).min(5.0));
        }
        let sigma = if f.speed_accuracy_mps > 0.0 {
            f64::from(f.speed_accuracy_mps).clamp(0.2, 3.0)
        } else {
            0.5
        };
        // Without motion sensors there is nothing to line GPS up with.
        let lag = if gps_only { 0 } else { self.calibrator.lag_ms() };
        self.kalman.correct(t.saturating_sub(lag), speed, sigma);
        if speed < 0.3 && self.is_quiet() {
            self.kalman.correct(t, 0.0, 0.1);
        }
        if self.calibrator.push_fix(t, speed) {
            self.kalman.reset_bias();
            self.accel_filter.reset();
            self.brake.reset();
            self.launch.reset();
            self.split_timer.reset();
        }
        if gps_only {
            self.long_g = self.gps_accel / G;
            self.lat_g = 0.0;
            self.advance(t, (v_before + self.kalman.speed()) / 2.0);
            self.maybe_emit_point(t);
        }
        if self.calibrator.state() != CalibrationState::Locked {
            self.totals.accel_sq_integral += self.moving_accel_sq(1.0);
        }
        if self.baro_alt.is_none()
            && f.accuracy_m < ELEVATION_ACCURACY_M
            && f.alt_m.is_finite()
            && !self.paused
        {
            self.gps_elevation.push(f.alt_m);
            self.update_elevation();
        }
    }

    /// Height for the path trace. GPS height is right on average but jumps about; the
    /// barometer is steady but off by the day's weather. This takes the best of each.
    fn height(&mut self, gps_alt: f64) -> f64 {
        let Some(baro) = self.baro_alt else { return gps_alt };
        if gps_alt.is_finite() {
            let d = gps_alt - baro;
            self.baro_offset = Some(self.baro_offset.map_or(d, |o| o + 0.04 * (d - o)));
        }
        baro + self.baro_offset.unwrap_or(0.0)
    }

    fn on_baro(&mut self, b: &BaroSample) {
        let hpa = f64::from(b.pressure_hpa);
        if !(300.0..1100.0).contains(&hpa) {
            return;
        }
        let alt = pressure_altitude_m(hpa);
        // Wind and traffic push the pressure around, so it is averaged over a few seconds.
        let smooth = self.baro_alt.map_or(alt, |a| a + 0.15 * (alt - a));
        self.baro_alt = Some(smooth);
        if !self.paused {
            self.baro_elevation.push(smooth);
            self.update_elevation();
        }
    }

    fn update_elevation(&mut self) {
        self.totals.elevation_gain_m =
            self.resumed_gain + self.baro_elevation.gain() + self.gps_elevation.gain();
        self.totals.elevation_loss_m =
            self.resumed_loss + self.baro_elevation.loss() + self.gps_elevation.loss();
    }

    /// Moves the ride clock to `t`, adding time and distance at speed `v`.
    fn advance(&mut self, t: u64, v: f64) {
        let Some(now) = self.now_ms else {
            self.now_ms = Some(t);
            return;
        };
        if t <= now {
            return;
        }
        self.now_ms = Some(t);
        let gap = t - now;
        if self.paused || gap > CLOCK_JUMP_MS {
            return;
        }
        self.totals.elapsed_ms += gap;
        self.update_auto_pause(t);
        if self.auto_paused || self.fix.is_none() || v < MOVING_SPEED {
            return;
        }
        self.totals.moving_ms += gap;
        if !self.gps_lost() {
            self.totals.distance_m += v * gap as f64 / 1000.0;
            self.totals.top_speed_mps = self.totals.top_speed_mps.max(v as f32);
        }
    }

    fn update_auto_pause(&mut self, t: u64) {
        let Some(speed) = self.fix.as_ref().map(|f| f.speed) else {
            return;
        };
        if self.auto_paused {
            if speed > RESUME_SPEED {
                self.auto_paused = false;
                self.still_since = None;
            }
        } else if speed < MOVING_SPEED && self.is_quiet() && !self.gps_lost() {
            self.auto_paused = t - *self.still_since.get_or_insert(t) > AUTO_PAUSE_MS;
        } else {
            self.still_since = None;
        }
    }

    /// Variance of slow horizontal acceleration. An idling engine shakes the phone, so the
    /// vibration is filtered out first; otherwise no motorcycle would ever auto-pause.
    fn update_stillness(&mut self, accel: DVec3, dt: f64) {
        let [fx, fy] = &mut self.still_filters;
        let a = DVec3::new(fx.step(accel.x, dt), fy.step(accel.y, dt), 0.0);
        let k = dt.min(1.0);
        let d = a - self.still_mean;
        self.still_mean += d * k;
        self.still_var += k * (d.length_squared() - self.still_var);
    }

    fn is_quiet(&self) -> bool {
        self.still_var < STILL_VARIANCE
    }

    fn moving_accel_sq(&self, seconds: f64) -> f64 {
        if self.paused || self.auto_paused || self.kalman.speed() < MOVING_SPEED {
            return 0.0;
        }
        (self.long_g * G).powi(2) * seconds
    }

    fn record_best(&mut self, s: &BenchmarkSplit) {
        let best = match s.benchmark {
            Benchmark::Kmh40 => &mut self.totals.best_0_40_ms,
            Benchmark::Kmh60 => &mut self.totals.best_0_60_ms,
            Benchmark::Kmh100 => &mut self.totals.best_0_100_ms,
        };
        *best = Some(best.map_or(s.elapsed_ms, |b| b.min(s.elapsed_ms)));
    }

    fn emit_brake(&mut self, done: Option<Sustained>) {
        let severe = done.as_ref().is_some_and(|d| d.severe);
        let kind = if severe {
            EventType::EmergencyBrake
        } else {
            EventType::HardBrake
        };
        self.emit(kind, -1.0, done);
    }

    fn emit(&mut self, event_type: EventType, sign: f64, done: Option<Sustained>) {
        let (Some(d), Some(fix)) = (done, &self.fix) else {
            return;
        };
        let count = match event_type {
            EventType::HardBrake => &mut self.totals.hard_brakes,
            EventType::EmergencyBrake => &mut self.totals.emergency_brakes,
            EventType::AggressiveLaunch => &mut self.totals.launches,
            EventType::HardCorner => &mut self.totals.hard_corners,
            EventType::RoughRoad => &mut self.totals.rough_road,
        };
        *count += 1;
        self.out.events.push(RideEvent {
            event_type,
            timestamp_ms: d.start_ms,
            lat: fix.pos.lat,
            lon: fix.pos.lon,
            peak_g: (sign * d.peak) as f32,
            duration_ms: d.duration_ms as u32,
            start_speed_mps: d.start_speed as f32,
            end_speed_mps: d.end_speed as f32,
        });
    }

    fn maybe_emit_point(&mut self, t: u64) {
        if self.long_g.abs() > self.peak_long_g.abs() {
            self.peak_long_g = self.long_g;
        }
        if self.lat_g.abs() > self.peak_lat_g.abs() {
            self.peak_lat_g = self.lat_g;
        }
        let Some(fix) = &self.fix else { return };
        let due = self
            .last_point_ms
            .is_none_or(|l| t >= l + self.config.point_interval_ms);
        if !due || self.paused || self.auto_paused {
            return;
        }
        self.out.points.push(TelemetryPoint {
            timestamp_ms: t,
            lat: fix.pos.lat,
            lon: fix.pos.lon,
            alt_m: fix.alt_m,
            accuracy_m: fix.accuracy_m,
            fused_speed_mps: self.kalman.speed() as f32,
            long_g: self.peak_long_g as f32,
            lat_g: self.peak_lat_g as f32,
            lean_deg: lean_deg(self.peak_lat_g),
            interpolated: self.gps_lost(),
        });
        self.last_point_ms = Some(t);
        self.peak_long_g = 0.0;
        self.peak_lat_g = 0.0;
    }
}

/// The lean that balances a lateral force, positive to the right.
fn lean_deg(lat_g: f64) -> f32 {
    lat_g.atan().to_degrees() as f32
}
