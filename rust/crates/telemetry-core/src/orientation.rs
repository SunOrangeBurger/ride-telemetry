use crate::types::ImuSample;
use glam::{DQuat, DVec3};

/// Rotates a sample into the Earth frame (X east, Y north, Z up) and returns it with the
/// phone's attitude. `None` when the sensor reported something unusable.
pub fn rotate_to_earth(s: &ImuSample) -> Option<(DVec3, DQuat)> {
    let q = DQuat::from_xyzw(s.rot_x.into(), s.rot_y.into(), s.rot_z.into(), s.rot_w.into());
    let a = DVec3::new(s.lin_accel_x.into(), s.lin_accel_y.into(), s.lin_accel_z.into());
    let len = q.length();
    if !a.is_finite() || !len.is_finite() || !(0.5..2.0).contains(&len) {
        return None;
    }
    let q = q.normalize();
    Some((q * a, q))
}

/// Rotation rate about Earth's vertical in rad/s, counter-clockwise seen from above.
pub fn yaw_rate(prev: DQuat, now: DQuat, dt: f64) -> f64 {
    let mut d = now * prev.conjugate();
    if d.w < 0.0 {
        d = -d;
    }
    2.0 * d.z.atan2(d.w) / dt
}
