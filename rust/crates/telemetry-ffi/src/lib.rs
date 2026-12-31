//! The Kotlin-facing surface. It only converts types and errors; behaviour lives in
//! `ride-store` and `telemetry-core`.

use ride_store::{
    Library, Lifetime, LiveState, Recorder, Replay, RideSource, RideSummary, RoutePoint, StoreError,
};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use telemetry_core::types::{BaroSample, GpsFix, ImuSample, RideEvent};

uniffi::setup_scaffolding!();

/// Enough detail for a phone screen, and fine enough to look smooth.
const ROUTE_TOLERANCE_M: f64 = 4.0;

#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum TelemetryError {
    #[error("{0}")]
    NoSuchRide(StoreError),
    #[error("{0}")]
    NotRecording(StoreError),
    #[error("{0}")]
    NewerDatabase(StoreError),
    #[error("{0}")]
    NotARawLog(StoreError),
    #[error("{0}")]
    Storage(StoreError),
}

impl From<StoreError> for TelemetryError {
    fn from(e: StoreError) -> Self {
        match e {
            StoreError::NoSuchRide => Self::NoSuchRide(e),
            StoreError::NotRecording => Self::NotRecording(e),
            StoreError::NewerDatabase => Self::NewerDatabase(e),
            StoreError::NotARawLog => Self::NotARawLog(e),
            StoreError::Database(_) | StoreError::Io(_) => Self::Storage(e),
        }
    }
}

type Result<T> = std::result::Result<T, TelemetryError>;

/// All rides on this device.
#[derive(uniffi::Object)]
pub struct RideLibrary(Arc<Library>);

#[uniffi::export]
impl RideLibrary {
    #[uniffi::constructor]
    pub fn open(dir: String) -> Result<Self> {
        Ok(Self(Arc::new(Library::open(Path::new(&dir))?)))
    }

    /// Starts recording a new ride.
    pub fn start_ride(&self, start_ms: u64, bike_tag: String, keep_raw_log: bool) -> Result<RideRecorder> {
        Ok(RideRecorder(Recorder::start(
            self.0.clone(),
            start_ms,
            &bike_tag,
            RideSource::Live,
            keep_raw_log,
        )?))
    }

    /// Carries on with a ride that was cut short.
    pub fn resume_ride(&self, id: i64, keep_raw_log: bool) -> Result<RideRecorder> {
        Ok(RideRecorder(Recorder::resume(self.0.clone(), id, keep_raw_log)?))
    }

    /// Starts recording a replayed ride, which is kept out of lifetime stats.
    pub fn start_replay(&self, replay: &RideReplay) -> Result<RideRecorder> {
        let start_ms = replay.0.lock().unwrap_or_else(PoisonError::into_inner).start_ms();
        Ok(RideRecorder(Recorder::start(
            self.0.clone(),
            start_ms,
            "",
            RideSource::Replay,
            false,
        )?))
    }

    pub fn rides(&self) -> Result<Vec<RideSummary>> {
        Ok(self.0.rides()?)
    }

    pub fn ride(&self, id: i64) -> Result<RideSummary> {
        Ok(self.0.ride(id)?)
    }

    pub fn unfinished(&self) -> Result<Option<RideSummary>> {
        Ok(self.0.unfinished()?)
    }

    pub fn finalize_ride(&self, id: i64) -> Result<()> {
        Ok(self.0.finalize(id)?)
    }

    pub fn delete_ride(&self, id: i64) -> Result<()> {
        Ok(self.0.delete(id)?)
    }

    pub fn events(&self, id: i64) -> Result<Vec<RideEvent>> {
        Ok(self.0.events(id)?)
    }

    pub fn route(&self, id: i64) -> Result<Vec<RoutePoint>> {
        Ok(self.0.route(id, ROUTE_TOLERANCE_M)?)
    }

    pub fn lifetime(&self) -> Result<Lifetime> {
        Ok(self.0.lifetime()?)
    }

    pub fn export_gpx(&self, id: i64, path: String, trim_radius_m: Option<f64>) -> Result<()> {
        Ok(self.0.export_gpx(id, Path::new(&path), trim_radius_m)?)
    }

    pub fn export_csv(&self, id: i64, path: String) -> Result<()> {
        Ok(self.0.export_csv(id, Path::new(&path))?)
    }

    pub fn raw_log_path(&self, id: i64) -> Result<Option<String>> {
        Ok(self.0.raw_log_path(id)?.map(|p| p.to_string_lossy().into_owned()))
    }
}

/// One ride being recorded.
#[derive(uniffi::Object)]
pub struct RideRecorder(Recorder);

#[uniffi::export]
impl RideRecorder {
    /// Hands over everything the sensors delivered since the last call.
    pub fn ingest(&self, imu: Vec<ImuSample>, gps: Vec<GpsFix>, baro: Vec<BaroSample>) -> LiveState {
        self.0.ingest(&imu, &gps, &baro)
    }

    pub fn live(&self) -> LiveState {
        self.0.live()
    }

    pub fn set_paused(&self, paused: bool) -> LiveState {
        self.0.set_paused(paused)
    }

    /// Ends the ride and returns its id.
    pub fn finish(&self) -> Result<i64> {
        Ok(self.0.finish()?)
    }
}

/// A raw log or demo ride to play into a recorder.
#[derive(uniffi::Object)]
pub struct RideReplay(Mutex<Replay>);

#[uniffi::export]
impl RideReplay {
    #[uniffi::constructor]
    pub fn open(path: String) -> Result<Self> {
        Ok(Self(Mutex::new(Replay::open(Path::new(&path))?)))
    }

    #[uniffi::constructor]
    pub fn demo(start_ms: u64) -> Self {
        Self(Mutex::new(Replay::demo(start_ms)))
    }

    /// Plays the next 200 ms. `None` once the ride is over.
    pub fn step(&self, recorder: &RideRecorder) -> Result<Option<LiveState>> {
        Ok(self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .step(&recorder.0)?)
    }
}
