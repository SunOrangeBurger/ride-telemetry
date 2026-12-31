use crate::{Result, StoreError};
use rusqlite::Connection;

/// Each entry upgrades the database by one version. Never edit one that has shipped;
/// add another.
const MIGRATIONS: &[&str] = &["
CREATE TABLE rides (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL DEFAULT '',
    bike_tag TEXT NOT NULL,
    source TEXT NOT NULL,
    status TEXT NOT NULL,
    start_ms INTEGER NOT NULL,
    end_ms INTEGER,
    distance_m REAL NOT NULL DEFAULT 0,
    elapsed_ms INTEGER NOT NULL DEFAULT 0,
    moving_ms INTEGER NOT NULL DEFAULT 0,
    top_speed_mps REAL NOT NULL DEFAULT 0,
    max_accel_g REAL NOT NULL DEFAULT 0,
    max_brake_g REAL NOT NULL DEFAULT 0,
    max_lateral_g REAL NOT NULL DEFAULT 0,
    elevation_gain_m REAL NOT NULL DEFAULT 0,
    elevation_loss_m REAL NOT NULL DEFAULT 0,
    hard_brakes INTEGER NOT NULL DEFAULT 0,
    emergency_brakes INTEGER NOT NULL DEFAULT 0,
    launches INTEGER NOT NULL DEFAULT 0,
    hard_corners INTEGER NOT NULL DEFAULT 0,
    rough_road INTEGER NOT NULL DEFAULT 0,
    best_0_40_ms INTEGER,
    best_0_60_ms INTEGER,
    best_0_100_ms INTEGER,
    accel_sq_integral REAL NOT NULL DEFAULT 0,
    smoothness INTEGER
);
CREATE TABLE telemetry_points (
    ride_id INTEGER NOT NULL REFERENCES rides(id) ON DELETE CASCADE,
    timestamp_ms INTEGER NOT NULL,
    lat REAL NOT NULL,
    lon REAL NOT NULL,
    alt_m REAL,
    accuracy_m REAL NOT NULL,
    speed_mps REAL NOT NULL,
    long_g REAL NOT NULL,
    lat_g REAL NOT NULL,
    lean_deg REAL NOT NULL,
    interpolated INTEGER NOT NULL,
    PRIMARY KEY (ride_id, timestamp_ms)
) WITHOUT ROWID;
CREATE TABLE ride_events (
    id INTEGER PRIMARY KEY,
    ride_id INTEGER NOT NULL REFERENCES rides(id) ON DELETE CASCADE,
    type TEXT NOT NULL,
    timestamp_ms INTEGER NOT NULL,
    lat REAL NOT NULL,
    lon REAL NOT NULL,
    peak_g REAL NOT NULL,
    duration_ms INTEGER NOT NULL,
    start_speed_mps REAL NOT NULL,
    end_speed_mps REAL NOT NULL
);
CREATE INDEX ride_events_by_ride ON ride_events(ride_id, timestamp_ms);
"];

pub fn migrate(db: &mut Connection) -> Result<()> {
    let version: usize = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if version > MIGRATIONS.len() {
        return Err(StoreError::NewerDatabase);
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(version) {
        let tx = db.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", i + 1)?;
        tx.commit()?;
    }
    Ok(())
}
