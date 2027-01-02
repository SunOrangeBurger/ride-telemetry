//! Whole-pipeline tests. Every scenario is a synthetic ride whose true motion is known.
use glam::DQuat;
use telemetry_core::session::TelemetrySession;
use telemetry_core::synth::{Pothole, SynthRide};
use telemetry_core::types::*;

/// A phone tilted on the bars, pointing nowhere near straight ahead.
fn crooked_mount() -> DQuat {
    DQuat::from_euler(glam::EulerRot::ZYX, 1.9, 0.4, 0.8)
}

/// Gentle speed changes on a straight road: what the calibrator needs to lock.
fn warm_up() -> SynthRide {
    warm_up_with(crooked_mount())
}

fn warm_up_with(mount: DQuat) -> SynthRide {
    SynthRide::new(mount)
        .hold(3.0)
        .accel(2.0, 5.0)
        .hold(3.0)
        .accel(-1.5, 3.0)
        .accel(1.5, 3.0)
        .hold(3.0)
}

struct Outcome {
    events: Vec<RideEvent>,
    splits: Vec<BenchmarkSplit>,
    points: Vec<TelemetryPoint>,
    huds: Vec<HudSnapshot>,
    totals: RideTotals,
}

fn run_from(ride: &SynthRide, mut s: TelemetrySession) -> Outcome {
    let mut o = Outcome {
        events: vec![],
        splits: vec![],
        points: vec![],
        huds: vec![],
        totals: RideTotals::default(),
    };
    let mut take = |out: TickOutput| {
        o.events.extend(out.events);
        o.splits.extend(out.splits);
        o.points.extend(out.points);
        o.huds.push(out.hud);
        o.totals = out.totals;
    };
    for b in ride.batches(200) {
        take(s.ingest(&b.imu, &b.gps, &b.baro));
    }
    take(s.finish());
    o
}

fn run(ride: &SynthRide) -> Outcome {
    run_from(ride, TelemetrySession::new(TelemetryConfig::default()))
}

fn count(o: &Outcome, t: EventType) -> usize {
    o.events.iter().filter(|e| e.event_type == t).count()
}

#[test]
fn locks_forward_axis_for_any_mount_and_reports_braking_as_negative() {
    for mount in [DQuat::IDENTITY, crooked_mount(), DQuat::from_rotation_x(2.5)] {
        let ride = warm_up_with(mount).accel(-3.0, 2.0);
        let o = run(&ride);
        assert_eq!(o.huds[0].calibration, CalibrationState::Uncalibrated);
        assert_eq!(o.huds.last().unwrap().calibration, CalibrationState::Locked);
        let min = o.huds.iter().map(|h| h.longitudinal_g).fold(0.0, f32::min);
        assert!((min + 3.0 / 9.80665).abs() < 0.06, "{min}");
    }
}

#[test]
fn forward_axis_survives_a_right_angle_turn() {
    // The bike's forward axis moves in the Earth frame when it turns. It must be
    // carried along, otherwise this brake would show up as lateral force.
    let o = run(&warm_up()
        .turn(0.4, std::f64::consts::FRAC_PI_2 / 0.4)
        .hold(2.0)
        .accel(-5.5, 1.2));
    assert_eq!(count(&o, EventType::HardBrake), 1, "{:?}", o.events);
}

#[test]
fn relocks_after_the_phone_is_moved_to_a_different_orientation() {
    let ride = warm_up().remount(DQuat::from_rotation_z(3.0));
    let ride = ride
        .accel(-1.5, 3.0)
        .accel(1.5, 3.0)
        .accel(-1.5, 3.0)
        .accel(1.5, 3.0)
        .accel(-1.5, 3.0)
        .accel(1.5, 3.0);
    let o = run(&ride.hold(3.0).accel(-5.5, 1.2));
    assert_eq!(count(&o, EventType::HardBrake), 1, "{:?}", o.events);
    assert_eq!(count(&o, EventType::AggressiveLaunch), 0);
}

#[test]
fn gentle_ride_has_no_events() {
    let o = run(&warm_up().accel(-2.0, 3.0).accel(2.0, 3.0).turn(0.2, 4.0));
    assert!(o.events.is_empty(), "{:?}", o.events);
}

#[test]
fn hard_brake_reports_peak_duration_speeds_and_place() {
    let o = run(&warm_up().accel(-5.4, 1.5).hold(2.0));
    assert_eq!(count(&o, EventType::HardBrake), 1);
    let e = o
        .events
        .iter()
        .find(|e| e.event_type == EventType::HardBrake)
        .unwrap();
    assert!((e.peak_g + 0.55).abs() < 0.06, "{e:?}");
    assert!((e.duration_ms as i64 - 1500).abs() < 150, "{e:?}");
    assert!(((e.start_speed_mps - e.end_speed_mps) - 8.1).abs() < 1.2, "{e:?}");
    assert!((e.lat - 12.97).abs() < 0.1 && (e.lon - 77.59).abs() < 0.1);
}

#[test]
fn emergency_brake_is_its_own_tier_not_a_duplicate() {
    let o = run(&warm_up().accel(-8.0, 1.2).hold(1.0));
    assert_eq!(count(&o, EventType::EmergencyBrake), 1);
    assert_eq!(count(&o, EventType::HardBrake), 0);
}

#[test]
fn short_dab_below_350ms_is_not_a_hard_brake() {
    let o = run(&warm_up().accel(-6.0, 0.2).hold(2.0));
    assert_eq!(count(&o, EventType::HardBrake), 0);
}

#[test]
fn potholes_are_logged_as_road_quality_and_never_as_braking() {
    let mut ride = warm_up().hold(12.0);
    let end = ride.duration_s();
    for i in 0..5 {
        ride.potholes.push(Pothole {
            at_s: end - 11.0 + 2.0 * i as f64,
            duration_s: 0.08,
            vertical_g: 3.0,
            backward_g: 2.0,
        });
    }
    let o = run(&ride);
    assert_eq!(count(&o, EventType::RoughRoad), 5, "{:?}", o.events);
    assert_eq!(o.events.len(), 5);
    assert_eq!(o.totals.rough_road, 5);
}

#[test]
fn aggressive_launch_is_detected() {
    let o = run(&warm_up().accel(4.8, 1.5).hold(1.0));
    assert_eq!(count(&o, EventType::AggressiveLaunch), 1);
}

#[test]
fn right_hand_corner_gives_positive_lean_and_a_cornering_event() {
    // 13 m/s at 0.45 rad/s is 0.6 g, a 31 degree lean.
    let o = run(&warm_up().turn(0.45, 3.0).hold(1.0));
    let lean = o.huds.iter().map(|h| h.lean_deg).fold(0.0, f32::max);
    let v = warm_up().final_speed();
    let want = (v * 0.45 / 9.80665).atan().to_degrees() as f32;
    assert!((lean - want).abs() < 2.5, "{lean} vs {want}");
    assert_eq!(count(&o, EventType::HardCorner), 1, "{:?}", o.events);
    let left = run(&warm_up().turn(-0.45, 3.0).hold(1.0));
    assert!(left.events[0].peak_g < 0.0);
}

#[test]
fn standing_start_splits_match_the_true_times() {
    let stop = warm_up().final_speed() / 2.5;
    let ride = warm_up().accel(-2.5, stop).hold(4.0).accel(3.5, 9.0).hold(2.0);
    let o = run(&ride);
    for (bench, kmh) in [
        (Benchmark::Kmh40, 40.0),
        (Benchmark::Kmh60, 60.0),
        (Benchmark::Kmh100, 100.0),
    ] {
        let want = kmh / 3.6 / 3.5 * 1000.0;
        let got = o
            .splits
            .iter()
            .find(|s| s.benchmark == bench)
            .unwrap_or_else(|| panic!("{bench:?} missing"))
            .elapsed_ms;
        assert!((got as f64 - want).abs() < 250.0, "{bench:?}: {got} vs {want}");
    }
    assert_eq!(
        o.totals.best_0_60_ms,
        o.splits
            .iter()
            .find(|s| s.benchmark == Benchmark::Kmh60)
            .map(|s| s.elapsed_ms)
    );
}

#[test]
fn rolling_acceleration_is_not_a_standing_start() {
    let o = run(&warm_up().accel(3.0, 6.0));
    assert!(o.splits.is_empty(), "{:?}", o.splits);
}

#[test]
fn distance_top_speed_and_moving_time_match_truth() {
    let ride = warm_up().hold(120.0);
    let o = run(&ride);
    let err = (o.totals.distance_m - ride.true_distance_m()) / ride.true_distance_m();
    assert!(err.abs() < 0.02, "{err}");
    assert!((o.totals.top_speed_mps as f64 - ride.true_top_speed()).abs() < 0.6);
    assert!((o.totals.elapsed_ms as f64 / 1000.0 - ride.duration_s()).abs() < 1.0);
    assert!((o.totals.moving_ms as f64 / 1000.0 - (ride.duration_s() - 3.0)).abs() < 2.0);
}

#[test]
fn auto_pauses_at_a_light_with_the_engine_running_and_resumes() {
    let stop = warm_up().final_speed() / 2.0;
    let ride = warm_up().accel(-2.0, stop).hold(20.0).accel(2.0, 5.0);
    let o = run(&ride);
    assert!(o.huds.iter().any(|h| h.motion == MotionState::AutoPaused));
    assert_eq!(o.huds.last().unwrap().motion, MotionState::Moving);
    let still_s = (o.totals.elapsed_ms - o.totals.moving_ms) as f64 / 1000.0;
    assert!((still_s - 23.0).abs() < 2.5, "{still_s}");
}

#[test]
fn tunnel_pauses_distance_and_flags_interpolated_points() {
    let mut ride = warm_up().hold(40.0);
    let t = ride.duration_s();
    ride.gps_blackouts.push((t - 30.0, t - 10.0));
    let open = run(&warm_up().hold(40.0));
    let o = run(&ride);
    assert!(o.points.iter().filter(|p| p.interpolated).count() >= 14);
    assert!(open.points.iter().all(|p| !p.interpolated));
    let missing = open.totals.distance_m - o.totals.distance_m;
    let want = 16.0 * warm_up().final_speed();
    assert!((missing - want).abs() < want * 0.15, "{missing} vs {want}");
}

#[test]
fn late_gps_fixes_do_not_break_calibration_or_speed() {
    let mut ride = warm_up().accel(4.0, 2.0).hold(5.0);
    ride.gps_latency_ms = 700;
    let o = run(&ride);
    let hud = o.huds.last().unwrap();
    assert_eq!(hud.calibration, CalibrationState::Locked);
    assert!((hud.speed_mps as f64 - ride.final_speed()).abs() < 0.5);
}

#[test]
fn works_from_gps_alone_when_the_phone_has_no_motion_sensors() {
    let ride = warm_up().hold(60.0);
    let mut s = TelemetrySession::new(TelemetryConfig::default());
    let mut last = None;
    let mut points = 0;
    for b in ride.batches(200) {
        let out = s.ingest(&[], &b.gps, &[]);
        points += out.points.len();
        last = Some(out);
    }
    let out = last.unwrap();
    let err = (out.totals.distance_m - ride.true_distance_m()) / ride.true_distance_m();
    assert!(err.abs() < 0.05, "{err}");
    assert!(points > 60);
    assert_eq!(out.hud.calibration, CalibrationState::Uncalibrated);
}

#[test]
fn points_are_emitted_once_a_second_with_windowed_peaks() {
    let o = run(&warm_up().hold(30.0).accel(-5.4, 1.0).hold(3.0));
    let secs = o.totals.elapsed_ms as i64 / 1000;
    assert!(
        (o.points.len() as i64 - secs).abs() <= 3,
        "{} in {secs}s",
        o.points.len()
    );
    assert!(o.points.windows(2).all(|w| w[1].timestamp_ms > w[0].timestamp_ms));
    assert!(o.points.iter().any(|p| p.long_g < -0.5));
}

#[test]
fn manual_pause_stops_all_totals() {
    let ride = warm_up().hold(20.0);
    let mut s = TelemetrySession::new(TelemetryConfig::default());
    let mut before = None;
    let batches = ride.batches(200);
    for (i, b) in batches.iter().enumerate() {
        if i == batches.len() / 2 {
            s.set_paused(true);
        }
        let out = s.ingest(&b.imu, &b.gps, &b.baro);
        if i == batches.len() / 2 {
            before = Some(out.totals.clone());
            assert_eq!(out.hud.motion, MotionState::Paused);
        }
        if i == batches.len() - 1 {
            let t = before.take().unwrap();
            assert_eq!(out.totals.distance_m, t.distance_m);
            assert_eq!(out.totals.elapsed_ms, t.elapsed_ms);
        }
    }
}

#[test]
fn resumed_session_continues_from_saved_totals() {
    let first = run(&warm_up().hold(20.0));
    let s = TelemetrySession::resume(TelemetryConfig::default(), first.totals.clone());
    let second = run_from(&warm_up().hold(20.0), s);
    assert!((second.totals.distance_m - 2.0 * first.totals.distance_m).abs() < 10.0);
    assert!(second.totals.top_speed_mps >= first.totals.top_speed_mps);
}

#[test]
fn garbage_input_never_panics_or_poisons_state() {
    let mut s = TelemetrySession::new(TelemetryConfig::default());
    let bad_imu = ImuSample {
        timestamp_ms: 5,
        lin_accel_x: f32::NAN,
        lin_accel_y: f32::INFINITY,
        lin_accel_z: 0.0,
        rot_w: 0.0,
        rot_x: 0.0,
        rot_y: 0.0,
        rot_z: 0.0,
    };
    let bad_gps = GpsFix {
        timestamp_ms: 0,
        lat: f64::NAN,
        lon: 500.0,
        alt_m: f64::NAN,
        speed_mps: f32::NAN,
        bearing_deg: f32::NAN,
        accuracy_m: f32::NAN,
        speed_accuracy_mps: f32::NAN,
    };
    s.ingest(
        &[bad_imu.clone(), bad_imu],
        &[bad_gps],
        &[BaroSample {
            timestamp_ms: 1,
            pressure_hpa: -4.0,
        }],
    );
    let o = run_from(&warm_up().hold(5.0), s);
    assert!(o.totals.distance_m.is_finite() && o.totals.distance_m > 50.0);
    assert_eq!(o.huds.last().unwrap().calibration, CalibrationState::Locked);
}

#[test]
fn result_does_not_depend_on_batch_size() {
    let ride = warm_up().accel(-5.4, 1.2).hold(3.0);
    let run_with = |ms| {
        let mut s = TelemetrySession::new(TelemetryConfig::default());
        let mut n = 0;
        for b in ride.batches(ms) {
            n += s.ingest(&b.imu, &b.gps, &b.baro).events.len();
        }
        let f = s.finish();
        (n + f.events.len(), f.totals.distance_m)
    };
    let (a, b) = (run_with(200), run_with(1000));
    assert_eq!(a.0, b.0);
    assert!((a.1 - b.1).abs() < 0.5, "{a:?} {b:?}");
}

#[test]
fn smoothness_score_ranks_riders() {
    let base = RideTotals {
        distance_m: 20_000.0,
        moving_ms: 1_800_000,
        elapsed_ms: 1_900_000,
        accel_sq_integral: 0.3 * 1800.0,
        ..Default::default()
    };
    let smooth = base.smoothness_score().unwrap();
    let brakes = RideTotals {
        hard_brakes: 4,
        ..base.clone()
    }
    .smoothness_score()
    .unwrap();
    let panics = RideTotals {
        emergency_brakes: 4,
        ..base.clone()
    }
    .smoothness_score()
    .unwrap();
    let potholes = RideTotals {
        rough_road: 50,
        ..base.clone()
    }
    .smoothness_score()
    .unwrap();
    let awful = RideTotals {
        emergency_brakes: 400,
        ..base.clone()
    }
    .smoothness_score()
    .unwrap();
    assert!(smooth >= 95 && brakes < smooth && panics < brakes);
    assert_eq!(potholes, smooth);
    assert_eq!(awful, 0);
    assert_eq!(
        RideTotals {
            distance_m: 100.0,
            ..base
        }
        .smoothness_score(),
        None
    );
}

#[test]
fn peak_forces_are_kept_for_the_ride_summary() {
    let o = run(&warm_up()
        .accel(3.5, 1.5)
        .hold(1.0)
        .accel(-5.0, 1.0)
        .hold(1.0)
        .turn(0.35, 3.0)
        .hold(1.0));
    let t = &o.totals;
    assert!((t.max_accel_g - 0.36).abs() < 0.05, "{t:?}");
    assert!((t.max_brake_g - 0.51).abs() < 0.05, "{t:?}");
    let corner = warm_up().accel(3.5, 1.5).accel(-5.0, 1.0).final_speed() * 0.35 / 9.80665;
    assert!(
        (f64::from(t.max_lateral_g) - corner).abs() < 0.05,
        "{t:?} vs {corner}"
    );
}

#[test]
fn a_pothole_does_not_set_the_braking_record() {
    let mut ride = warm_up().hold(5.0);
    ride.potholes.push(Pothole {
        at_s: ride.duration_s() - 3.0,
        duration_s: 0.08,
        vertical_g: 3.0,
        backward_g: 2.5,
    });
    assert!(run(&ride).totals.max_brake_g < 0.3);
}

#[test]
fn point_heights_follow_the_barometer_at_gps_level() {
    // GPS height jumps by 15 m between fixes; the barometer drifts from true by a constant.
    let ride = warm_up().hold(120.0);
    let mut s = TelemetrySession::new(TelemetryConfig::default());
    let mut heights = vec![];
    for (i, mut b) in ride.batches(200).into_iter().enumerate() {
        for f in &mut b.gps {
            f.alt_m = 500.0 + if (i / 5) % 2 == 0 { 7.5 } else { -7.5 };
        }
        for p in &mut b.baro {
            p.pressure_hpa = 950.0;
        }
        heights.extend(s.ingest(&b.imu, &b.gps, &b.baro).points.iter().map(|p| p.alt_m));
    }
    let settled = &heights[60..];
    assert!(settled.iter().all(|h| (h - 500.0).abs() < 4.0), "{settled:?}");
}

#[test]
fn time_with_the_sensors_off_during_a_pause_is_not_counted() {
    let ride = warm_up().hold(60.0);
    let batches = ride.batches(200);
    let (pause, resume) = (batches.len() - 250, batches.len() - 50);
    let mut s = TelemetrySession::new(TelemetryConfig::default());
    batches[..pause]
        .iter()
        .for_each(|b| drop(s.ingest(&b.imu, &b.gps, &b.baro)));
    s.set_paused(true);
    let before = s.ingest(&[], &[], &[]).totals;
    s.set_paused(false);
    batches[resume..]
        .iter()
        .for_each(|b| drop(s.ingest(&b.imu, &b.gps, &b.baro)));
    let after = s.finish().totals;
    assert!(
        (after.elapsed_ms - before.elapsed_ms).abs_diff(10_000) < 500,
        "{before:?} {after:?}"
    );
    let v = ride.final_speed();
    assert!(
        (after.distance_m - before.distance_m - 10.0 * v).abs() < 2.0 * v,
        "{before:?} {after:?}"
    );
}

/// A phone whose GPS speed trails its motion sensors, as on the first real rides.
fn lagging(ride: &SynthRide, lag_ms: u64, sway: f64) -> (Vec<RideEvent>, HudSnapshot, RideTotals) {
    let mut s = TelemetrySession::new(TelemetryConfig::default());
    let (mut events, mut hud) = (vec![], HudSnapshot::default());
    for mut b in ride.batches(200) {
        for i in &mut b.imu {
            let t = (i.timestamp_ms - ride.start_ms) as f64 / 1000.0;
            let wave = |a: f64, b: f64| (sway * ((a * t).sin() + (b * t + 1.0).sin())) as f32;
            i.lin_accel_x += wave(1.1, 0.53);
            i.lin_accel_y += wave(0.83, 1.7);
            i.lin_accel_z += wave(1.37, 0.71);
        }
        for g in &mut b.gps {
            g.timestamp_ms += lag_ms;
        }
        let out = s.ingest(&b.imu, &b.gps, &b.baro);
        events.extend(out.events);
        hud = out.hud;
    }
    let out = s.finish();
    events.extend(out.events);
    (events, hud, out.totals)
}

fn city_ride_with_one_hard_stop() -> SynthRide {
    let mut ride = SynthRide::new(crooked_mount()).hold(3.0).accel(2.0, 5.0);
    for _ in 0..12 {
        ride = ride.accel(1.2, 3.0).hold(3.0).accel(-1.2, 3.0).hold(2.0);
    }
    ride.accel(2.0, 3.0).hold(3.0).accel(-6.5, 2.2).hold(3.0)
}

#[test]
fn a_mounted_phone_calibrates_although_gps_lags() {
    let (_, hud, _) = lagging(&city_ride_with_one_hard_stop(), 900, 0.0);
    assert_eq!(hud.calibration, CalibrationState::Locked);
}

/// In a pocket the phone's own movement is as strong as the bike's.
#[test]
fn a_swaying_pocket_neither_hides_a_hard_stop_nor_invents_one() {
    let ride = city_ride_with_one_hard_stop();
    let (events, hud, totals) = lagging(&ride, 900, 1.3);
    assert_ne!(hud.calibration, CalibrationState::Locked);
    let brakes: Vec<_> = events
        .iter()
        .filter(|e| matches!(e.event_type, EventType::HardBrake | EventType::EmergencyBrake))
        .collect();
    assert_eq!(brakes.len(), 1, "{brakes:?}");
    assert!(
        (0.4..0.75).contains(&totals.max_brake_g),
        "{}",
        totals.max_brake_g
    );
    assert!(totals.max_accel_g < 0.3, "{}", totals.max_accel_g);
    let top = f64::from(totals.top_speed_mps);
    assert!(
        (top - ride.true_top_speed()).abs() < 0.5,
        "{top} {}",
        ride.true_top_speed()
    );
}
