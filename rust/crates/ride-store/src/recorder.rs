use crate::{Library, Result, RideSource, RideStatus, StoreError};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use telemetry_core::rawlog;
use telemetry_core::session::TelemetrySession;
use telemetry_core::types::*;

const SAVE_INTERVAL_MS: u64 = 5000;

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct LiveState {
    pub ride_id: i64,
    pub hud: HudSnapshot,
    pub totals: RideTotals,
    /// Set while the ride cannot be saved, for example because storage is full. Recording
    /// carries on and saving is retried.
    pub storage_error: Option<String>,
}

/// Records one ride: processes sensor data and saves progress every five seconds.
pub struct Recorder {
    library: Arc<Library>,
    ride_id: i64,
    inner: Mutex<Inner>,
}

struct Inner {
    session: TelemetrySession,
    live: LiveState,
    start_ms: u64,
    last_data_ms: Option<u64>,
    last_save_ms: Option<u64>,
    points: Vec<TelemetryPoint>,
    events: Vec<RideEvent>,
    raw: Option<RawLog>,
    finished: bool,
}

impl Recorder {
    pub fn start(
        library: Arc<Library>,
        start_ms: u64,
        bike_tag: &str,
        source: RideSource,
        keep_raw_log: bool,
    ) -> Result<Self> {
        let id = library.begin(start_ms, bike_tag, source)?;
        Self::open(library, id, start_ms, RideTotals::default(), keep_raw_log)
    }

    /// Carries on with a ride that was cut short.
    pub fn resume(library: Arc<Library>, ride_id: i64, keep_raw_log: bool) -> Result<Self> {
        let ride = library.ride(ride_id)?;
        if ride.status != RideStatus::Recording {
            return Err(StoreError::NotRecording);
        }
        Self::open(library, ride_id, ride.start_ms, ride.totals, keep_raw_log)
    }

    fn open(
        library: Arc<Library>,
        ride_id: i64,
        start_ms: u64,
        totals: RideTotals,
        raw: bool,
    ) -> Result<Self> {
        let raw = if raw {
            Some(RawLog::open(&library.raw_log_target(ride_id, start_ms))?)
        } else {
            None
        };
        let live = LiveState {
            ride_id,
            hud: HudSnapshot::default(),
            totals: totals.clone(),
            storage_error: None,
        };
        let inner = Inner {
            session: TelemetrySession::resume(TelemetryConfig::default(), totals),
            live,
            start_ms,
            last_data_ms: None,
            last_save_ms: None,
            points: vec![],
            events: vec![],
            raw,
            finished: false,
        };
        Ok(Self {
            library,
            ride_id,
            inner: Mutex::new(inner),
        })
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn ride_id(&self) -> i64 {
        self.ride_id
    }

    pub fn live(&self) -> LiveState {
        self.inner().live.clone()
    }

    pub fn ingest(&self, imu: &[ImuSample], gps: &[GpsFix], baro: &[BaroSample]) -> LiveState {
        let mut s = self.inner();
        if s.finished {
            return s.live.clone();
        }
        if let Some(raw) = &mut s.raw {
            raw.append(imu, gps, baro);
        }
        let out = s.session.ingest(imu, gps, baro);
        s.take(out);
        let newest = imu
            .iter()
            .map(|x| x.timestamp_ms)
            .chain(gps.iter().map(|x| x.timestamp_ms))
            .max();
        if let Some(t) = newest.max(s.last_data_ms) {
            s.last_data_ms = Some(t);
            if t - *s.last_save_ms.get_or_insert(t) >= SAVE_INTERVAL_MS {
                s.last_save_ms = Some(t);
                let saved = self.save(&mut s);
                s.live.storage_error = saved.err().map(|e| e.to_string());
            }
        }
        s.live.clone()
    }

    pub fn set_paused(&self, paused: bool) -> LiveState {
        let mut s = self.inner();
        s.session.set_paused(paused);
        let out = s.session.ingest(&[], &[], &[]);
        s.take(out);
        let saved = self.save(&mut s);
        s.live.storage_error = saved.err().map(|e| e.to_string());
        s.live.clone()
    }

    /// Ends the ride and returns its id. After an error it can be called again.
    pub fn finish(&self) -> Result<i64> {
        let mut s = self.inner();
        if s.finished {
            return Ok(self.ride_id);
        }
        let out = s.session.finish();
        s.take(out);
        self.save(&mut s)?;
        let end_ms = s.last_data_ms.unwrap_or(s.start_ms);
        self.library.complete(self.ride_id, end_ms, &s.live.totals)?;
        s.finished = true;
        Ok(self.ride_id)
    }

    fn save(&self, s: &mut Inner) -> Result<()> {
        // The raw log is only an aid for tuning, so the ride itself is saved first.
        self.library
            .save(self.ride_id, &s.live.totals, &s.points, &s.events)?;
        s.points.clear();
        s.events.clear();
        match &mut s.raw {
            Some(raw) => raw.flush(),
            None => Ok(()),
        }
    }
}

impl Inner {
    fn take(&mut self, out: TickOutput) {
        self.points.extend(out.points);
        self.events.extend(out.events);
        self.live.hud = out.hud;
        self.live.totals = out.totals;
    }
}

struct RawLog {
    file: File,
    buffer: String,
}

impl RawLog {
    fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        // After a crash the last line may be cut off; a new line keeps the damage to it.
        let buffer = if file.metadata()?.len() == 0 {
            rawlog::header()
        } else {
            "\n".into()
        };
        Ok(Self { file, buffer })
    }

    fn append(&mut self, imu: &[ImuSample], gps: &[GpsFix], baro: &[BaroSample]) {
        imu.iter().for_each(|s| rawlog::write_imu(&mut self.buffer, s));
        gps.iter().for_each(|s| rawlog::write_gps(&mut self.buffer, s));
        baro.iter().for_each(|s| rawlog::write_baro(&mut self.buffer, s));
    }

    fn flush(&mut self) -> Result<()> {
        // Dropped even on failure: with storage full, keeping it would eat the memory.
        let buffer = std::mem::take(&mut self.buffer);
        Ok(self.file.write_all(buffer.as_bytes())?)
    }
}
