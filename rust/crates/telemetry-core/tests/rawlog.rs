use telemetry_core::rawlog::{RawLogReader, Record, header, write_baro, write_gps, write_imu};
use telemetry_core::types::*;

fn sample() -> (ImuSample, GpsFix, BaroSample) {
    (
        ImuSample {
            timestamp_ms: 1_700_000_000_020,
            lin_accel_x: 0.1234567,
            lin_accel_y: -9.5,
            lin_accel_z: 0.0,
            rot_w: 0.70703125,
            rot_x: 0.0,
            rot_y: -0.70703125,
            rot_z: 0.0,
        },
        GpsFix {
            timestamp_ms: 1_700_000_000_500,
            lat: 12.971_598_7,
            lon: 77.594_562_7,
            alt_m: 920.25,
            speed_mps: 13.5,
            bearing_deg: f32::NAN,
            accuracy_m: 4.2,
            speed_accuracy_mps: 0.3,
        },
        BaroSample {
            timestamp_ms: 1_700_000_000_600,
            pressure_hpa: 907.33,
        },
    )
}

#[test]
fn round_trips_every_record_type_exactly() {
    let (i, g, b) = sample();
    let mut s = header();
    write_imu(&mut s, &i);
    write_gps(&mut s, &g);
    write_baro(&mut s, &b);
    let mut r = RawLogReader::new(s.as_bytes());
    let got: Vec<Record> = r.by_ref().map(Result::unwrap).collect();
    assert_eq!(got[0], Record::Imu(i));
    let Record::Gps(g2) = &got[1] else { panic!() };
    assert!(g2.bearing_deg.is_nan());
    assert_eq!((g2.lat, g2.lon, g2.speed_mps), (g.lat, g.lon, g.speed_mps));
    assert_eq!(got[2], Record::Baro(b));
    assert_eq!(r.skipped_lines(), 0);
}

#[test]
fn a_line_cut_off_by_a_crash_is_skipped_not_fatal() {
    let (i, _, b) = sample();
    let mut s = header();
    write_imu(&mut s, &i);
    write_baro(&mut s, &b);
    s.push_str("I,17000000");
    let mut r = RawLogReader::new(s.as_bytes());
    assert_eq!(r.by_ref().filter(|x| x.is_ok()).count(), 2);
    assert_eq!(r.skipped_lines(), 1);
}

#[test]
fn a_file_that_is_not_a_raw_log_is_an_error() {
    let mut r = RawLogReader::new("lat,lon\n1,2\n".as_bytes());
    assert!(r.next().unwrap().is_err());
    assert!(r.next().is_none());
}

#[test]
fn a_logged_ride_replays_to_the_same_result() {
    use telemetry_core::rawlog::batches;
    use telemetry_core::session::TelemetrySession;
    use telemetry_core::synth::SynthRide;

    let live = SynthRide::demo(1_700_000_000_000).batches(200);
    let mut log = header();
    let mut a = TelemetrySession::new(TelemetryConfig::default());
    for b in &live {
        b.imu.iter().for_each(|s| write_imu(&mut log, s));
        b.gps.iter().for_each(|s| write_gps(&mut log, s));
        b.baro.iter().for_each(|s| write_baro(&mut log, s));
        a.ingest(&b.imu, &b.gps, &b.baro);
    }
    let mut c = TelemetrySession::new(TelemetryConfig::default());
    let records = RawLogReader::new(log.as_bytes()).map(Result::unwrap);
    let mut n = 0;
    for b in batches(records, 200) {
        c.ingest(&b.imu, &b.gps, &b.baro);
        n += 1;
    }
    assert!(
        (live.len() as i64 - n).abs() <= 2,
        "{n} batches from {}",
        live.len()
    );
    let (a, c) = (a.finish().totals, c.finish().totals);
    assert!((a.distance_m - c.distance_m).abs() < 1.0);
    assert_eq!(
        (a.hard_brakes, a.emergency_brakes, a.launches, a.rough_road),
        (c.hard_brakes, c.emergency_brakes, c.launches, c.rough_road)
    );
    assert_eq!(
        (c.hard_brakes, c.emergency_brakes, c.launches, c.rough_road),
        (1, 1, 1, 3)
    );
}
