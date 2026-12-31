use ride_store::{Library, Recorder, Replay, RideSource, RideStatus, StoreError};
use std::path::PathBuf;
use std::sync::Arc;
use telemetry_core::synth::SynthRide;
use telemetry_core::types::EventType;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("ride-telemetry-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn open(&self) -> Arc<Library> {
        Arc::new(Library::open(&self.0).unwrap())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const START: u64 = 1_700_000_000_000;

fn demo() -> Vec<telemetry_core::rawlog::Batch> {
    SynthRide::demo(START).batches(200)
}

fn record(lib: &Arc<Library>, batches: &[telemetry_core::rawlog::Batch]) -> Recorder {
    let rec = Recorder::start(lib.clone(), START, "Commute", RideSource::Live, false).unwrap();
    for b in batches {
        assert_eq!(rec.ingest(&b.imu, &b.gps, &b.baro).storage_error, None);
    }
    rec
}

#[test]
fn finished_ride_is_listed_with_its_points_events_and_bests() {
    let dir = TempDir::new("finished");
    let lib = dir.open();
    let id = record(&lib, &demo()).finish().unwrap();

    let rides = lib.rides().unwrap();
    assert_eq!(rides.len(), 1);
    let r = &rides[0];
    assert_eq!(
        (r.id, r.status, r.source),
        (id, RideStatus::Completed, RideSource::Live)
    );
    assert_eq!(r.bike_tag, "Commute");
    assert_eq!(r.start_ms, START);
    let end = r.end_ms.unwrap();
    assert!((end - START).abs_diff(158_000) < 2000, "{}", end - START);
    assert!(r.totals.distance_m > 2000.0 && r.totals.best_0_100_ms.is_some());
    assert!(r.smoothness.is_some());
    assert!(lib.points(id).unwrap().len() > 120);
    let brakes = lib.events(id).unwrap();
    assert_eq!(
        brakes
            .iter()
            .filter(|e| e.event_type == EventType::HardBrake)
            .count(),
        1
    );
}

#[test]
fn a_killed_ride_loses_at_most_five_seconds_and_can_be_finalized() {
    let dir = TempDir::new("killed");
    let batches = demo();
    let live = {
        let lib = dir.open();
        let rec = record(&lib, &batches[..500]);
        let live = rec.live();
        std::mem::forget(rec); // The process dies: nothing gets to clean up.
        live
    };
    let lib = dir.open();
    let ride = lib
        .unfinished()
        .unwrap()
        .expect("the ride should be offered for recovery");
    assert!(live.totals.elapsed_ms - ride.totals.elapsed_ms <= 5200);
    lib.finalize(ride.id).unwrap();
    assert!(lib.unfinished().unwrap().is_none());
    let done = lib.ride(ride.id).unwrap();
    assert_eq!(done.status, RideStatus::Completed);
    assert!(done.end_ms.unwrap() <= START + 100_500);
}

#[test]
fn a_killed_ride_can_be_resumed_as_the_same_ride() {
    let dir = TempDir::new("resume");
    let batches = demo();
    let (id, before) = {
        let lib = dir.open();
        let rec = record(&lib, &batches[..400]);
        let out = (rec.ride_id(), lib.ride(rec.ride_id()).unwrap().totals);
        std::mem::forget(rec);
        out
    };
    let lib = dir.open();
    let rec = Recorder::resume(lib.clone(), id, false).unwrap();
    for b in &batches[400..] {
        rec.ingest(&b.imu, &b.gps, &b.baro);
    }
    rec.finish().unwrap();
    assert_eq!(lib.rides().unwrap().len(), 1);
    let r = lib.ride(id).unwrap();
    assert!(r.totals.distance_m > before.distance_m + 500.0);
    let t: Vec<u64> = lib.points(id).unwrap().iter().map(|p| p.timestamp_ms).collect();
    assert!(t.is_sorted());
}

#[test]
fn a_completed_ride_cannot_be_resumed() {
    let dir = TempDir::new("noresume");
    let lib = dir.open();
    let id = record(&lib, &demo()[..100]).finish().unwrap();
    assert!(matches!(
        Recorder::resume(lib.clone(), id, false),
        Err(StoreError::NotRecording)
    ));
    assert!(matches!(
        Recorder::resume(lib, 999, false),
        Err(StoreError::NoSuchRide)
    ));
}

#[test]
fn raw_log_of_a_ride_replays_to_the_same_events() {
    let dir = TempDir::new("raw");
    let lib = dir.open();
    let rec = Recorder::start(lib.clone(), START, "", RideSource::Live, true).unwrap();
    for b in demo() {
        rec.ingest(&b.imu, &b.gps, &b.baro);
    }
    let live = rec.finish().unwrap();
    let path = lib.raw_log_path(live).unwrap().expect("a raw log was requested");

    let mut replay = Replay::open(&path).unwrap();
    let rec = Recorder::start(lib.clone(), START, "", RideSource::Replay, false).unwrap();
    while replay.step(&rec).unwrap().is_some() {}
    let again = rec.finish().unwrap();
    let kinds = |id| {
        lib.events(id)
            .unwrap()
            .iter()
            .map(|e| e.event_type)
            .collect::<Vec<_>>()
    };
    assert_eq!(kinds(live), kinds(again));
    assert_eq!(lib.raw_log_path(again).unwrap(), None);
}

#[test]
fn replaying_a_file_that_is_not_a_raw_log_is_an_error() {
    let dir = TempDir::new("badreplay");
    let p = dir.0.join("x.csv");
    std::fs::write(&p, "hello").unwrap();
    assert!(matches!(Replay::open(&p), Err(StoreError::NotARawLog)));
}

#[test]
fn deleting_a_ride_removes_everything_about_it() {
    let dir = TempDir::new("delete");
    let lib = dir.open();
    let rec = Recorder::start(lib.clone(), START, "", RideSource::Live, true).unwrap();
    for b in &demo()[..200] {
        rec.ingest(&b.imu, &b.gps, &b.baro);
    }
    let id = rec.finish().unwrap();
    let raw = lib.raw_log_path(id).unwrap().unwrap();
    lib.delete(id).unwrap();
    assert!(lib.rides().unwrap().is_empty());
    assert!(lib.points(id).unwrap().is_empty() && lib.events(id).unwrap().is_empty());
    assert!(!raw.exists());
}

#[test]
fn replays_do_not_count_towards_lifetime_stats() {
    let dir = TempDir::new("lifetime");
    let lib = dir.open();
    let id = record(&lib, &demo()).finish().unwrap();
    let rec = Recorder::start(lib.clone(), START, "", RideSource::Replay, false).unwrap();
    let mut replay = Replay::demo(START);
    while replay.step(&rec).unwrap().is_some() {}
    rec.finish().unwrap();
    let life = lib.lifetime().unwrap();
    let r = lib.ride(id).unwrap();
    assert_eq!(life.rides, 1);
    assert_eq!(life.distance_m, r.totals.distance_m);
    assert_eq!(life.best_0_60_ms, r.totals.best_0_60_ms);
}

#[test]
fn route_is_in_metres_from_the_start_with_height_and_ride_time() {
    let dir = TempDir::new("route");
    let lib = dir.open();
    let id = record(&lib, &demo()).finish().unwrap();
    let route = lib.route(id, 5.0).unwrap();
    let points = lib.points(id).unwrap();
    assert_eq!((route[0].east_m, route[0].north_m), (0.0, 0.0));
    let last = route.last().unwrap();
    let (a, b) = (&points[0], points.last().unwrap());
    let direct = telemetry_core::geo::distance_m(
        telemetry_core::geo::LatLon::new(a.lat, a.lon),
        telemetry_core::geo::LatLon::new(b.lat, b.lon),
    );
    assert!((f64::from(last.east_m.hypot(last.north_m)) - direct).abs() < 2.0);
    assert_eq!(last.time_ms, b.timestamp_ms - START);
    assert!(
        route.iter().any(|p| p.height_m == 0.0) && route.iter().all(|p| (0.0..60.0).contains(&p.height_m))
    );
    assert!(route.iter().any(|p| p.interpolated));
}

#[test]
fn a_long_straight_route_is_thinned_but_keeps_its_speed_changes() {
    let dir = TempDir::new("longroute");
    let lib = dir.open();
    let mut ride = SynthRide::new(glam::DQuat::IDENTITY);
    for _ in 0..90 {
        ride = ride.accel(1.0, 10.0).hold(10.0).accel(-0.9, 10.0).hold(10.0);
    }
    let rec = Recorder::start(lib.clone(), START, "", RideSource::Live, false).unwrap();
    for b in ride.batches(1000) {
        rec.ingest(&b.imu, &b.gps, &b.baro);
    }
    let id = rec.finish().unwrap();
    let n = lib.points(id).unwrap().len();
    let route = lib.route(id, 5.0).unwrap();
    assert!(
        n > 3500 && route.len() < 1300 && route.len() > 500,
        "{n} -> {}",
        route.len()
    );
}

#[test]
fn exports_gpx_to_a_file() {
    let dir = TempDir::new("export");
    let lib = dir.open();
    let id = record(&lib, &demo()).finish().unwrap();
    let out = dir.0.join("ride.gpx");
    lib.export_gpx(id, &out, Some(200.0)).unwrap();
    let trimmed = std::fs::read_to_string(&out).unwrap();
    lib.export_gpx(id, &out, None).unwrap();
    let full = std::fs::read_to_string(&out).unwrap();
    assert!(trimmed.matches("<trkpt").count() < full.matches("<trkpt").count());
    lib.export_csv(id, &dir.0.join("ride.csv")).unwrap();
}

#[test]
fn a_database_from_a_newer_app_is_refused_not_damaged() {
    let dir = TempDir::new("newer");
    drop(dir.open());
    rusqlite::Connection::open(dir.0.join("rides.db"))
        .unwrap()
        .pragma_update(None, "user_version", 99)
        .unwrap();
    assert!(matches!(Library::open(&dir.0), Err(StoreError::NewerDatabase)));
}

#[test]
fn a_storage_failure_keeps_the_ride_going_and_saves_once_it_clears() {
    let dir = TempDir::new("locked");
    let lib = dir.open();
    let batches = demo();
    let rec = Recorder::start(lib.clone(), START, "", RideSource::Live, false).unwrap();
    let other = rusqlite::Connection::open(dir.0.join("rides.db")).unwrap();
    other.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let mut failed = false;
    for b in &batches[..60] {
        failed |= rec.ingest(&b.imu, &b.gps, &b.baro).storage_error.is_some();
    }
    assert!(failed);
    other.execute_batch("COMMIT").unwrap();
    for b in &batches[60..200] {
        rec.ingest(&b.imu, &b.gps, &b.baro);
    }
    assert_eq!(rec.live().storage_error, None);
    let id = rec.finish().unwrap();
    assert!(lib.points(id).unwrap().len() >= 35);
}

#[test]
fn an_empty_recording_can_be_finished() {
    let dir = TempDir::new("empty");
    let lib = dir.open();
    let id = Recorder::start(lib.clone(), START, "", RideSource::Live, false)
        .unwrap()
        .finish()
        .unwrap();
    assert_eq!(lib.ride(id).unwrap().end_ms, Some(START));
    assert!(lib.route(id, 5.0).unwrap().is_empty());
}

#[test]
fn a_replay_cut_short_is_dropped_rather_than_offered_for_recovery() {
    let dir = TempDir::new("replaycut");
    {
        let lib = dir.open();
        let rec = Recorder::start(lib.clone(), START, "", RideSource::Replay, false).unwrap();
        demo()[..100]
            .iter()
            .for_each(|b| drop(rec.ingest(&b.imu, &b.gps, &b.baro)));
        std::mem::forget(rec);
    }
    let lib = dir.open();
    assert_eq!(lib.unfinished().unwrap(), None);
    assert!(lib.rides().unwrap().is_empty());
}
