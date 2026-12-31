use crate::{LiveState, Recorder, Result, StoreError};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use telemetry_core::rawlog::{Batch, RawLogError, RawLogReader, Record, batches};
use telemetry_core::synth::SynthRide;

/// How much ride time one step covers.
pub const STEP_MS: u64 = 200;

/// Plays a raw log, or a built-in demo ride, into a recorder.
pub struct Replay {
    start_ms: u64,
    batches: Box<dyn Iterator<Item = Batch> + Send>,
}

impl Replay {
    pub fn open(path: &Path) -> Result<Self> {
        let mut reader = RawLogReader::new(BufReader::new(File::open(path)?));
        let first: Record = reader.next().ok_or(StoreError::NotARawLog)??;
        let start_ms = first.timestamp_ms();
        // A read error part-way ends the replay there, like a log that was cut off.
        let rest = reader.map_while(|r: std::result::Result<Record, RawLogError>| r.ok());
        Ok(Self {
            start_ms,
            batches: Box::new(batches(std::iter::once(first).chain(rest), STEP_MS)),
        })
    }

    pub fn demo(start_ms: u64) -> Self {
        Self {
            start_ms,
            batches: Box::new(SynthRide::demo(start_ms).batches(STEP_MS).into_iter()),
        }
    }

    /// When the replayed ride began.
    pub fn start_ms(&self) -> u64 {
        self.start_ms
    }

    /// Feeds the next 200 ms to the recorder. `None` once the ride is over.
    pub fn step(&mut self, recorder: &Recorder) -> Result<Option<LiveState>> {
        Ok(self
            .batches
            .next()
            .map(|b| recorder.ingest(&b.imu, &b.gps, &b.baro)))
    }
}
