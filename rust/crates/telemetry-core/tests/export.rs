use telemetry_core::export::{write_csv, write_gpx};
use telemetry_core::types::TelemetryPoint;

fn point(i: u64, lat: f64, interpolated: bool) -> TelemetryPoint {
    TelemetryPoint {
        timestamp_ms: 1_709_210_096_000 + i * 1000, // 2024-02-29T12:34:56Z
        lat,
        lon: 77.59,
        alt_m: 920.0,
        accuracy_m: 4.0,
        fused_speed_mps: 12.5,
        long_g: -0.5,
        lat_g: 0.1,
        lean_deg: 5.7,
        interpolated,
    }
}

fn gpx(points: &[TelemetryPoint], name: &str, trim: Option<f64>) -> String {
    let mut out = vec![];
    write_gpx(&mut out, name, points, trim).unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn gpx_has_position_height_and_utc_time() {
    let s = gpx(&[point(0, 12.97, false)], "Ride", None);
    assert!(s.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(s.contains("<trkpt lat=\"12.9700000\" lon=\"77.5900000\"><ele>920.0</ele><time>2024-02-29T12:34:56.000Z</time></trkpt>"), "{s}");
}

#[test]
fn gpx_escapes_the_ride_name() {
    assert!(gpx(&[], "Me & <you>", None).contains("<name>Me &amp; &lt;you&gt;</name>"));
}

#[test]
fn gpx_leaves_out_guessed_positions_and_splits_the_track_there() {
    let s = gpx(
        &[point(0, 12.0, false), point(1, 12.0, true), point(2, 12.1, false)],
        "Ride",
        None,
    );
    assert_eq!(s.matches("<trkpt").count(), 2);
    assert_eq!(s.matches("<trkseg>").count(), 2);
    assert_eq!(s.matches("</trkseg>").count(), 2);
}

#[test]
fn trimmed_gpx_never_mentions_the_start_or_end_position() {
    let points: Vec<_> = (0..100)
        .map(|i| point(i, 12.0 + i as f64 * 1e-4, false))
        .collect();
    let s = gpx(&points, "Ride", Some(200.0));
    assert!(!s.contains("lat=\"12.0000000\"") && !s.contains("lat=\"12.0099000\""));
    assert!(s.contains("lat=\"12.0050000\""));
}

#[test]
fn csv_has_one_row_per_point() {
    let mut out = vec![];
    write_csv(&mut out, &[point(0, 12.97, false), point(1, 12.98, true)]).unwrap();
    let s = String::from_utf8(out).unwrap();
    assert_eq!(s.lines().count(), 3);
    assert_eq!(
        s.lines().next().unwrap().split(',').count(),
        s.lines().nth(1).unwrap().split(',').count()
    );
    assert!(s.lines().nth(2).unwrap().ends_with(",true"));
}
