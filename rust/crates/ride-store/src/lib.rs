//! Ride storage and recording: a SQLite library of rides, a recorder that saves as it
//! goes, and replay of raw sensor logs.

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();

mod library;
mod recorder;
mod replay;
mod schema;

pub use library::{Library, Lifetime, RideSource, RideStatus, RideSummary, RoutePoint};
pub use recorder::{LiveState, Recorder};
pub use replay::Replay;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("there is no such ride")]
    NoSuchRide,
    #[error("the ride is not being recorded any more")]
    NotRecording,
    #[error("the ride library was written by a newer version of ApexRide")]
    NewerDatabase,
    #[error("the file is not an ApexRide raw log")]
    NotARawLog,
    #[error("ride library: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("ride files: {0}")]
    Io(#[from] std::io::Error),
}

impl From<telemetry_core::rawlog::RawLogError> for StoreError {
    fn from(e: telemetry_core::rawlog::RawLogError) -> Self {
        match e {
            telemetry_core::rawlog::RawLogError::NotARawLog => Self::NotARawLog,
            telemetry_core::rawlog::RawLogError::Io(e) => Self::Io(e),
        }
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;
