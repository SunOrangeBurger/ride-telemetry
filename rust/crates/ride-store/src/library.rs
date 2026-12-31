use crate::{Result, StoreError, schema};
use rusqlite::{Connection, OptionalExtension, Row, named_params, params};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use telemetry_core::export;
use telemetry_core::geo::{LatLon, offset_m, simplify};
use telemetry_core::types::{EventType, RideEvent, RideTotals, TelemetryPoint};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum RideStatus {
    /// Still being recorded, or cut short by a crash.
    Recording,
    Completed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum RideSource {
    Live,
    /// Played back from a raw log or the demo; kept out of lifetime stats.
    Replay,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct RideSummary {
    pub id: i64,
    pub title: String,
    pub bike_tag: String,
    pub source: RideSource,
    pub status: RideStatus,
    pub start_ms: u64,
    pub end_ms: Option<u64>,
    pub totals: RideTotals,
    pub avg_moving_speed_mps: f64,
    pub avg_total_speed_mps: f64,
    /// 0 to 100, or `None` for a ride too short to judge.
    pub smoothness: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct Lifetime {
    pub rides: u32,
    pub distance_m: f64,
    pub moving_ms: u64,
    pub top_speed_mps: f32,
    pub best_0_60_ms: Option<u32>,
}

/// A vertex of the path trace, in metres from where the ride started.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct RoutePoint {
    /// Time since the ride started.
    pub time_ms: u64,
    pub east_m: f32,
    pub north_m: f32,
    /// Above the lowest point of the ride.
    pub height_m: f32,
    pub speed_mps: f32,
    pub long_g: f32,
    pub lat_g: f32,
    /// GPS was lost here, so the position is a guess.
    pub interpolated: bool,
}

/// About one route vertex per pixel of a phone's width.
const ROUTE_VERTICES: usize = 800;

/// All rides on this device, in one directory.
#[derive(Debug)]
pub struct Library {
    dir: PathBuf,
    db: Mutex<Connection>,
}

impl Library {
    pub fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir)?;
        let mut db = Connection::open(dir.join("rides.db"))?;
        db.busy_timeout(Duration::from_millis(250))?;
        // WAL keeps the file intact when the phone dies in the middle of a write.
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.pragma_update(None, "foreign_keys", true)?;
        schema::migrate(&mut db)?;
        // A replay can simply be played again, so half of one is not worth recovering.
        db.execute(
            "DELETE FROM rides WHERE status = 'recording' AND source = 'replay'",
            [],
        )?;
        Ok(Self {
            dir: dir.to_owned(),
            db: Mutex::new(db),
        })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        // An open transaction rolls back when dropped, so a panic elsewhere cannot have
        // left the connection in a bad state.
        self.db.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// All rides, newest first.
    pub fn rides(&self) -> Result<Vec<RideSummary>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT * FROM rides ORDER BY start_ms DESC, id DESC")?;
        Ok(q.query_map([], summary)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn ride(&self, id: i64) -> Result<RideSummary> {
        self.db()
            .query_row("SELECT * FROM rides WHERE id = ?1", [id], summary)
            .optional()?
            .ok_or(StoreError::NoSuchRide)
    }

    /// A ride that was cut short by a crash. Only meaningful while nothing is recording.
    pub fn unfinished(&self) -> Result<Option<RideSummary>> {
        Ok(self
            .db()
            .query_row(
                "SELECT * FROM rides WHERE status = 'recording' ORDER BY id DESC LIMIT 1",
                [],
                summary,
            )
            .optional()?)
    }

    /// Closes a ride that was cut short, using what had been saved.
    pub fn finalize(&self, id: i64) -> Result<()> {
        let ride = self.ride(id)?;
        let last_point: Option<u64> = self.db().query_row(
            "SELECT MAX(timestamp_ms) FROM telemetry_points WHERE ride_id = ?1",
            [id],
            |r| r.get(0),
        )?;
        self.complete(id, last_point.unwrap_or(ride.start_ms), &ride.totals)
    }

    pub fn points(&self, id: i64) -> Result<Vec<TelemetryPoint>> {
        let db = self.db();
        let mut q = db.prepare_cached(
            "SELECT timestamp_ms, lat, lon, alt_m, accuracy_m, speed_mps, long_g, lat_g, lean_deg, interpolated
             FROM telemetry_points WHERE ride_id = ?1 ORDER BY timestamp_ms",
        )?;
        let rows = q.query_map([id], |r| {
            Ok(TelemetryPoint {
                timestamp_ms: r.get(0)?,
                lat: r.get(1)?,
                lon: r.get(2)?,
                alt_m: r.get::<_, Option<f64>>(3)?.unwrap_or(f64::NAN),
                accuracy_m: r.get(4)?,
                fused_speed_mps: r.get(5)?,
                long_g: r.get(6)?,
                lat_g: r.get(7)?,
                lean_deg: r.get(8)?,
                interpolated: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn events(&self, id: i64) -> Result<Vec<RideEvent>> {
        let db = self.db();
        let mut q = db.prepare_cached(
            "SELECT type, timestamp_ms, lat, lon, peak_g, duration_ms, start_speed_mps, end_speed_mps
             FROM ride_events WHERE ride_id = ?1 ORDER BY timestamp_ms",
        )?;
        let rows = q.query_map([id], |r| {
            let name: String = r.get(0)?;
            Ok(RideEvent {
                event_type: event_from_name(&name).ok_or(rusqlite::Error::InvalidQuery)?,
                timestamp_ms: r.get(1)?,
                lat: r.get(2)?,
                lon: r.get(3)?,
                peak_g: r.get(4)?,
                duration_ms: r.get(5)?,
                start_speed_mps: r.get(6)?,
                end_speed_mps: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        if let Some(path) = self.raw_log_path(id)? {
            fs::remove_file(path)?;
        }
        self.db().execute("DELETE FROM rides WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn lifetime(&self) -> Result<Lifetime> {
        Ok(self.db().query_row(
            "SELECT COUNT(*), TOTAL(distance_m), COALESCE(SUM(moving_ms), 0), COALESCE(MAX(top_speed_mps), 0.0),
                    MIN(best_0_60_ms)
             FROM rides WHERE source = 'live' AND status = 'completed'",
            [],
            |r| {
                Ok(Lifetime {
                    rides: r.get(0)?,
                    distance_m: r.get(1)?,
                    moving_ms: r.get(2)?,
                    top_speed_mps: r.get(3)?,
                    best_0_60_ms: r.get(4)?,
                })
            },
        )?)
    }

    /// The path trace, thinned for drawing. It stays within `tolerance_m` of the ridden
    /// line, and straights keep enough vertices to show how speed changed along them.
    pub fn route(&self, id: i64, tolerance_m: f64) -> Result<Vec<RoutePoint>> {
        let start_ms = self.ride(id)?.start_ms;
        let points = self.points(id)?;
        let line: Vec<LatLon> = points.iter().map(|p| LatLon::new(p.lat, p.lon)).collect();
        let Some(&origin) = line.first() else {
            return Ok(vec![]);
        };
        let every = points.len().div_ceil(ROUTE_VERTICES);
        let mut keep = simplify(&line, tolerance_m);
        keep.extend((0..points.len()).step_by(every));
        keep.sort_unstable();
        keep.dedup();

        let heights = points.iter().map(|p| p.alt_m).filter(|h| h.is_finite());
        let lowest = heights.fold(f64::INFINITY, f64::min);
        let mut height = 0.0;
        Ok(keep
            .into_iter()
            .map(|i| {
                let p = &points[i];
                if p.alt_m.is_finite() {
                    height = p.alt_m - lowest;
                }
                let (east, north) = offset_m(origin, line[i]);
                RoutePoint {
                    time_ms: p.timestamp_ms.saturating_sub(start_ms),
                    east_m: east as f32,
                    north_m: north as f32,
                    height_m: height as f32,
                    speed_mps: p.fused_speed_mps,
                    long_g: p.long_g,
                    lat_g: p.lat_g,
                    interpolated: p.interpolated,
                }
            })
            .collect())
    }

    pub fn export_gpx(&self, id: i64, out: &Path, trim_radius_m: Option<f64>) -> Result<()> {
        let ride = self.ride(id)?;
        let name = if ride.title.is_empty() {
            "Ride"
        } else {
            &ride.title
        };
        let mut w = BufWriter::new(File::create(out)?);
        export::write_gpx(&mut w, name, &self.points(id)?, trim_radius_m)?;
        Ok(w.flush()?)
    }

    pub fn export_csv(&self, id: i64, out: &Path) -> Result<()> {
        self.ride(id)?;
        let mut w = BufWriter::new(File::create(out)?);
        export::write_csv(&mut w, &self.points(id)?)?;
        Ok(w.flush()?)
    }

    /// The raw sensor log of a ride, if one was kept.
    pub fn raw_log_path(&self, id: i64) -> Result<Option<PathBuf>> {
        let Some(start_ms) = self
            .db()
            .query_row("SELECT start_ms FROM rides WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
        else {
            return Ok(None);
        };
        let path = self.raw_log_target(id, start_ms);
        Ok(path.exists().then_some(path))
    }

    pub(crate) fn raw_log_target(&self, id: i64, start_ms: u64) -> PathBuf {
        self.dir.join("raw").join(format!("ride-{id}-{start_ms}.csv"))
    }

    pub(crate) fn begin(&self, start_ms: u64, bike_tag: &str, source: RideSource) -> Result<i64> {
        let db = self.db();
        let source = match source {
            RideSource::Live => "live",
            RideSource::Replay => "replay",
        };
        db.execute(
            "INSERT INTO rides (bike_tag, source, status, start_ms) VALUES (?1, ?2, 'recording', ?3)",
            params![bike_tag, source, start_ms],
        )?;
        Ok(db.last_insert_rowid())
    }

    /// Saves progress. Either all of it is stored or none.
    pub(crate) fn save(
        &self,
        id: i64,
        totals: &RideTotals,
        points: &[TelemetryPoint],
        events: &[RideEvent],
    ) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        write_totals(&tx, id, totals)?;
        {
            let mut q = tx.prepare_cached(
                "INSERT OR REPLACE INTO telemetry_points
                 (ride_id, timestamp_ms, lat, lon, alt_m, accuracy_m, speed_mps, long_g, lat_g, lean_deg, interpolated)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            )?;
            for p in points {
                q.execute(params![
                    id,
                    p.timestamp_ms,
                    p.lat,
                    p.lon,
                    p.alt_m.is_finite().then_some(p.alt_m),
                    p.accuracy_m,
                    p.fused_speed_mps,
                    p.long_g,
                    p.lat_g,
                    p.lean_deg,
                    p.interpolated
                ])?;
            }
            let mut q = tx.prepare_cached(
                "INSERT INTO ride_events
                 (ride_id, type, timestamp_ms, lat, lon, peak_g, duration_ms, start_speed_mps, end_speed_mps)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for e in events {
                q.execute(params![
                    id,
                    event_name(e.event_type),
                    e.timestamp_ms,
                    e.lat,
                    e.lon,
                    e.peak_g,
                    e.duration_ms,
                    e.start_speed_mps,
                    e.end_speed_mps
                ])?;
            }
        }
        Ok(tx.commit()?)
    }

    pub(crate) fn complete(&self, id: i64, end_ms: u64, totals: &RideTotals) -> Result<()> {
        let n = self.db().execute(
            "UPDATE rides SET status = 'completed', end_ms = ?2, smoothness = ?3
             WHERE id = ?1 AND status = 'recording'",
            params![id, end_ms, totals.smoothness_score()],
        )?;
        if n == 0 {
            Err(StoreError::NotRecording)
        } else {
            Ok(())
        }
    }
}

fn write_totals(db: &Connection, id: i64, t: &RideTotals) -> rusqlite::Result<usize> {
    db.prepare_cached(
        "UPDATE rides SET
            distance_m = :distance_m, elapsed_ms = :elapsed_ms, moving_ms = :moving_ms,
            top_speed_mps = :top_speed_mps, max_accel_g = :max_accel, max_brake_g = :max_brake,
            max_lateral_g = :max_lateral, elevation_gain_m = :gain, elevation_loss_m = :loss,
            hard_brakes = :hard_brakes, emergency_brakes = :emergency_brakes, launches = :launches,
            hard_corners = :hard_corners, rough_road = :rough_road, best_0_40_ms = :best_40,
            best_0_60_ms = :best_60, best_0_100_ms = :best_100, accel_sq_integral = :accel_sq
         WHERE id = :id",
    )?
    .execute(named_params! {
        ":id": id,
        ":distance_m": t.distance_m,
        ":elapsed_ms": t.elapsed_ms,
        ":moving_ms": t.moving_ms,
        ":top_speed_mps": t.top_speed_mps,
        ":max_accel": t.max_accel_g,
        ":max_brake": t.max_brake_g,
        ":max_lateral": t.max_lateral_g,
        ":gain": t.elevation_gain_m,
        ":loss": t.elevation_loss_m,
        ":hard_brakes": t.hard_brakes,
        ":emergency_brakes": t.emergency_brakes,
        ":launches": t.launches,
        ":hard_corners": t.hard_corners,
        ":rough_road": t.rough_road,
        ":best_40": t.best_0_40_ms,
        ":best_60": t.best_0_60_ms,
        ":best_100": t.best_0_100_ms,
        ":accel_sq": t.accel_sq_integral,
    })
}

fn summary(r: &Row) -> rusqlite::Result<RideSummary> {
    let totals = RideTotals {
        distance_m: r.get("distance_m")?,
        elapsed_ms: r.get("elapsed_ms")?,
        moving_ms: r.get("moving_ms")?,
        top_speed_mps: r.get("top_speed_mps")?,
        max_accel_g: r.get("max_accel_g")?,
        max_brake_g: r.get("max_brake_g")?,
        max_lateral_g: r.get("max_lateral_g")?,
        elevation_gain_m: r.get("elevation_gain_m")?,
        elevation_loss_m: r.get("elevation_loss_m")?,
        hard_brakes: r.get("hard_brakes")?,
        emergency_brakes: r.get("emergency_brakes")?,
        launches: r.get("launches")?,
        hard_corners: r.get("hard_corners")?,
        rough_road: r.get("rough_road")?,
        best_0_40_ms: r.get("best_0_40_ms")?,
        best_0_60_ms: r.get("best_0_60_ms")?,
        best_0_100_ms: r.get("best_0_100_ms")?,
        accel_sq_integral: r.get("accel_sq_integral")?,
    };
    let (source, status): (String, String) = (r.get("source")?, r.get("status")?);
    Ok(RideSummary {
        id: r.get("id")?,
        title: r.get("title")?,
        bike_tag: r.get("bike_tag")?,
        source: if source == "live" {
            RideSource::Live
        } else {
            RideSource::Replay
        },
        status: if status == "completed" {
            RideStatus::Completed
        } else {
            RideStatus::Recording
        },
        start_ms: r.get("start_ms")?,
        end_ms: r.get("end_ms")?,
        avg_moving_speed_mps: totals.avg_moving_speed_mps(),
        avg_total_speed_mps: totals.avg_total_speed_mps(),
        smoothness: r.get("smoothness")?,
        totals,
    })
}

const EVENT_NAMES: [(EventType, &str); 5] = [
    (EventType::HardBrake, "hard_brake"),
    (EventType::EmergencyBrake, "emergency_brake"),
    (EventType::AggressiveLaunch, "aggressive_launch"),
    (EventType::HardCorner, "hard_corner"),
    (EventType::RoughRoad, "rough_road"),
];

fn event_name(t: EventType) -> &'static str {
    match t {
        EventType::HardBrake => EVENT_NAMES[0].1,
        EventType::EmergencyBrake => EVENT_NAMES[1].1,
        EventType::AggressiveLaunch => EVENT_NAMES[2].1,
        EventType::HardCorner => EVENT_NAMES[3].1,
        EventType::RoughRoad => EVENT_NAMES[4].1,
    }
}

fn event_from_name(name: &str) -> Option<EventType> {
    EVENT_NAMES.iter().find(|e| e.1 == name).map(|e| e.0)
}
