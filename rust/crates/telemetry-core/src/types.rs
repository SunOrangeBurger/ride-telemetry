/// One motion sample: linear acceleration in the phone's frame (gravity already removed)
/// and the phone's attitude as a phone-to-Earth quaternion.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ImuSample {
    pub timestamp_ms: u64,
    pub lin_accel_x: f32,
    pub lin_accel_y: f32,
    pub lin_accel_z: f32,
    pub rot_w: f32,
    pub rot_x: f32,
    pub rot_y: f32,
    pub rot_z: f32,
}

/// A location fix. `NaN` marks a field the phone did not provide.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct GpsFix {
    pub timestamp_ms: u64,
    pub lat: f64,
    pub lon: f64,
    pub alt_m: f64,
    pub speed_mps: f32,
    pub bearing_deg: f32,
    pub accuracy_m: f32,
    pub speed_accuracy_mps: f32,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct BaroSample {
    pub timestamp_ms: u64,
    pub pressure_hpa: f32,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct TelemetryPoint {
    pub timestamp_ms: u64,
    pub lat: f64,
    pub lon: f64,
    pub alt_m: f64,
    pub accuracy_m: f32,
    pub fused_speed_mps: f32,
    /// Strongest value since the previous point, signed: braking is negative.
    pub long_g: f32,
    /// Strongest value since the previous point, signed: right-hand corners are positive.
    pub lat_g: f32,
    pub lean_deg: f32,
    /// True when GPS was lost, so the position is only the last known one.
    pub interpolated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum EventType {
    HardBrake,
    EmergencyBrake,
    AggressiveLaunch,
    HardCorner,
    RoughRoad,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct RideEvent {
    pub event_type: EventType,
    pub timestamp_ms: u64,
    pub lat: f64,
    pub lon: f64,
    pub peak_g: f32,
    pub duration_ms: u32,
    pub start_speed_mps: f32,
    pub end_speed_mps: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Benchmark {
    Kmh40,
    Kmh60,
    Kmh100,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BenchmarkSplit {
    pub benchmark: Benchmark,
    pub timestamp_ms: u64,
    pub elapsed_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum CalibrationState {
    #[default]
    Uncalibrated,
    Calibrating,
    Locked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum MotionState {
    #[default]
    Moving,
    AutoPaused,
    Paused,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct HudSnapshot {
    pub speed_mps: f32,
    pub longitudinal_g: f32,
    pub lateral_g: f32,
    pub lean_deg: f32,
    pub calibration: CalibrationState,
    pub motion: MotionState,
    pub gps_ok: bool,
}

/// Everything needed to summarise a ride, or to carry on with it after a crash.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct RideTotals {
    pub distance_m: f64,
    pub elapsed_ms: u64,
    pub moving_ms: u64,
    pub top_speed_mps: f32,
    /// Strongest forces of the ride, all as positive numbers.
    pub max_accel_g: f32,
    pub max_brake_g: f32,
    pub max_lateral_g: f32,
    pub elevation_gain_m: f64,
    pub elevation_loss_m: f64,
    pub hard_brakes: u32,
    pub emergency_brakes: u32,
    pub launches: u32,
    pub hard_corners: u32,
    pub rough_road: u32,
    pub best_0_40_ms: Option<u32>,
    pub best_0_60_ms: Option<u32>,
    pub best_0_100_ms: Option<u32>,
    /// Time integral of squared longitudinal acceleration while moving, for the score.
    pub accel_sq_integral: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TickOutput {
    pub hud: HudSnapshot,
    pub totals: RideTotals,
    pub points: Vec<TelemetryPoint>,
    pub events: Vec<RideEvent>,
    pub splits: Vec<BenchmarkSplit>,
}

/// Detection thresholds. The defaults come from the product spec and are provisional
/// until they have been tuned against real rides with `telemetry-cli`.
#[derive(Debug, Clone, PartialEq)]
pub struct TelemetryConfig {
    pub lowpass_hz: f64,
    pub hard_brake_g: f64,
    pub emergency_brake_g: f64,
    pub brake_min_ms: u64,
    pub launch_g: f64,
    pub launch_min_ms: u64,
    pub corner_g: f64,
    pub corner_min_ms: u64,
    pub pothole_g: f64,
    pub pothole_max_ms: u64,
    pub point_interval_ms: u64,
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            lowpass_hz: 6.0,
            hard_brake_g: 0.45,
            emergency_brake_g: 0.65,
            brake_min_ms: 350,
            launch_g: 0.40,
            launch_min_ms: 400,
            corner_g: 0.45,
            corner_min_ms: 500,
            pothole_g: 1.8,
            pothole_max_ms: 150,
            point_interval_ms: 1000,
        }
    }
}
