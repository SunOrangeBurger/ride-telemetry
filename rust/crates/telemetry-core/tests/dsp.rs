use telemetry_core::elevation::ElevationTracker;
use telemetry_core::filter::LowPass;
use telemetry_core::geo::{LatLon, distance_m, privacy_trim, simplify};
use telemetry_core::kalman::SpeedKalman;
use telemetry_core::orientation::{rotate_to_earth, yaw_rate};
use telemetry_core::types::ImuSample;

fn gain_at(freq_hz: f64) -> f64 {
    let mut lp = LowPass::new(6.0);
    let dt = 0.02;
    let mut peak: f64 = 0.0;
    for i in 0..500 {
        let y = lp.step((std::f64::consts::TAU * freq_hz * i as f64 * dt).sin(), dt);
        if i > 250 {
            peak = peak.max(y.abs());
        }
    }
    peak
}

#[test]
fn butterworth_settles_to_a_step_without_large_overshoot() {
    let mut lp = LowPass::new(6.0);
    lp.step(0.0, 0.02);
    let out: Vec<f64> = (0..100).map(|_| lp.step(1.0, 0.02)).collect();
    assert!((out[99] - 1.0).abs() < 1e-6);
    let peak = out.iter().cloned().fold(0.0, f64::max);
    assert!(peak < 1.06, "a Butterworth step overshoots about 4%, got {peak}");
}

#[test]
fn butterworth_is_3db_down_at_cutoff_and_removes_engine_buzz() {
    assert!((gain_at(1.0) - 1.0).abs() < 0.02);
    assert!((gain_at(6.0) - 0.707).abs() < 0.04, "{}", gain_at(6.0));
    assert!(gain_at(20.0) < 0.03);
}

#[test]
fn filter_tracks_a_sensor_that_runs_faster_than_requested() {
    let mut lp = LowPass::new(6.0);
    let dt = 0.005;
    let mut peak: f64 = 0.0;
    for i in 0..4000 {
        let y = lp.step((std::f64::consts::TAU * 6.0 * i as f64 * dt).sin(), dt);
        if i > 3000 {
            peak = peak.max(y.abs());
        }
    }
    assert!((peak - 0.707).abs() < 0.04, "{peak}");
}

fn imu(acc: [f32; 3], q: [f32; 4]) -> ImuSample {
    ImuSample {
        timestamp_ms: 0,
        lin_accel_x: acc[0],
        lin_accel_y: acc[1],
        lin_accel_z: acc[2],
        rot_w: q[0],
        rot_x: q[1],
        rot_y: q[2],
        rot_z: q[3],
    }
}

#[test]
fn upright_phone_top_edge_acceleration_is_vertical_in_earth_frame() {
    // Rotating +90 degrees about X takes the phone's Y axis to Earth's up.
    let h = std::f32::consts::FRAC_1_SQRT_2;
    let (a, _) = rotate_to_earth(&imu([0.0, 3.0, 0.0], [h, h, 0.0, 0.0])).unwrap();
    assert!(a.x.abs() < 1e-5 && a.y.abs() < 1e-5 && (a.z - 3.0).abs() < 1e-5);
}

#[test]
fn broken_sensor_values_are_rejected_not_propagated() {
    assert!(rotate_to_earth(&imu([f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0])).is_none());
    assert!(rotate_to_earth(&imu([1.0, 0.0, 0.0], [0.0; 4])).is_none());
    assert!(rotate_to_earth(&imu([1.0, 0.0, 0.0], [f32::INFINITY, 0.0, 0.0, 0.0])).is_none());
}

#[test]
fn yaw_rate_is_positive_counter_clockwise_and_ignores_quaternion_sign() {
    let q0 = glam::DQuat::from_rotation_z(0.10);
    let q1 = glam::DQuat::from_rotation_z(0.12);
    assert!((yaw_rate(q0, q1, 0.02) - 1.0).abs() < 1e-6);
    assert!((yaw_rate(q0, -q1, 0.02) - 1.0).abs() < 1e-6);
}

#[test]
fn kalman_converges_on_speed_and_learns_accelerometer_bias() {
    let mut k = SpeedKalman::new();
    let (mut v, a, bias) = (0.0, 0.5, 0.3);
    let mut t = 0u64;
    for _ in 0..40 {
        for _ in 0..50 {
            v += a * 0.02;
            t += 20;
            k.predict(t, a + bias, 0.02);
        }
        k.correct(t, v, 0.3);
    }
    assert!((k.speed() - v).abs() < 0.15, "{} vs {v}", k.speed());
    assert!((k.bias() - bias).abs() < 0.1, "{}", k.bias());
}

#[test]
fn kalman_compares_a_late_fix_with_the_speed_at_fix_time() {
    // 5 m/s2 pull; each fix is delivered 600 ms after it was measured.
    let mut k = SpeedKalman::new();
    let mut fixes: Vec<(u64, f64)> = vec![];
    for i in 1..=250u64 {
        let t = i * 20;
        k.predict(t, 5.0, 0.02);
        if i % 50 == 0 {
            fixes.push((t, 5.0 * t as f64 / 1000.0));
        }
        if t > 600 && (t - 600) % 1000 == 0 {
            let (ft, fv) = fixes.remove(0);
            k.correct(ft, fv, 0.3);
        }
    }
    assert!((k.speed() - 25.0).abs() < 0.2, "lagging: {}", k.speed());
}

#[test]
fn haversine_matches_one_degree_of_latitude() {
    let d = distance_m(LatLon::new(12.0, 77.0), LatLon::new(13.0, 77.0));
    assert!((d - 111_195.0).abs() < 50.0, "{d}");
}

#[test]
fn simplify_drops_collinear_points_and_keeps_corners() {
    let mut line: Vec<LatLon> = (0..100)
        .map(|i| LatLon::new(12.0 + i as f64 * 1e-4, 77.0))
        .collect();
    line.extend((1..100).map(|i| LatLon::new(12.0 + 99.0 * 1e-4, 77.0 + i as f64 * 1e-4)));
    assert_eq!(simplify(&line, 5.0), vec![0, 99, 198]);
    assert_eq!(simplify(&line[..1], 5.0), vec![0]);
    assert!(simplify(&[], 5.0).is_empty());
}

#[test]
fn simplify_handles_a_long_ride_without_overflowing_the_stack() {
    let line: Vec<LatLon> = (0..100_000)
        .map(|i| LatLon::new(12.0 + i as f64 * 1e-5, 77.0 + (i as f64 * 0.01).sin() * 1e-3))
        .collect();
    let kept = simplify(&line, 10.0);
    assert!(kept.len() > 100 && kept.len() < 10_000, "{}", kept.len());
}

#[test]
fn privacy_trim_hides_everything_within_radius_of_home_even_when_the_ride_returns() {
    // Out 1 km and back to the start: a path-length trim would still pass close to home.
    let step = 10.0 / 111_195.0;
    let out = (0..=100).map(|i| LatLon::new(12.0 + i as f64 * step, 77.0));
    let back = (0..=100).rev().map(|i| LatLon::new(12.0 + i as f64 * step, 77.0));
    let line: Vec<LatLon> = out.chain(back).collect();
    let r = privacy_trim(&line, 200.0);
    assert!(!r.is_empty());
    for p in &line[r] {
        assert!(distance_m(*p, line[0]) >= 200.0);
    }
}

#[test]
fn privacy_trim_of_a_ride_that_never_leaves_the_zone_is_empty() {
    let line = [LatLon::new(12.0, 77.0), LatLon::new(12.0001, 77.0)];
    assert!(privacy_trim(&line, 200.0).is_empty());
}

#[test]
fn elevation_ignores_jitter_and_counts_climbs_and_descents() {
    let mut e = ElevationTracker::new(2.0);
    for i in 0..200 {
        e.push(100.0 + if i % 2 == 0 { 0.8 } else { -0.8 });
    }
    assert_eq!((e.gain(), e.loss()), (0.0, 0.0));
    for i in 0..500 {
        e.push(100.0 + i as f64 * 0.1);
    }
    for i in 0..500 {
        e.push(150.0 - i as f64 * 0.04);
    }
    assert!((e.gain() - 50.0).abs() < 4.0, "{}", e.gain());
    assert!((e.loss() - 20.0).abs() < 4.0, "{}", e.loss());
}
