//! The raw sensor log: one CSV line per sample, in the order the phone delivered them.
//!
//! ```text
//! #ride-telemetry-raw,1
//! I,timestamp_ms,ax,ay,az,qw,qx,qy,qz
//! G,timestamp_ms,lat,lon,alt_m,speed_mps,bearing_deg,accuracy_m,speed_accuracy_mps
//! B,timestamp_ms,pressure_hpa
//! ```

use crate::types::{BaroSample, GpsFix, ImuSample};
use std::fmt::Write;
use std::io::{self, BufRead};
use std::str::{FromStr, Split};

const MAGIC: &str = "#ride-telemetry-raw,1";

#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    Imu(ImuSample),
    Gps(GpsFix),
    Baro(BaroSample),
}

impl Record {
    pub fn timestamp_ms(&self) -> u64 {
        match self {
            Record::Imu(s) => s.timestamp_ms,
            Record::Gps(s) => s.timestamp_ms,
            Record::Baro(s) => s.timestamp_ms,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RawLogError {
    #[error("this is not a raw ride log: the first line should be `{MAGIC}`")]
    NotARawLog,
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub fn header() -> String {
    format!("{MAGIC}\n")
}

pub fn write_imu(out: &mut String, s: &ImuSample) {
    let _ = writeln!(
        out,
        "I,{},{},{},{},{},{},{},{}",
        s.timestamp_ms, s.lin_accel_x, s.lin_accel_y, s.lin_accel_z, s.rot_w, s.rot_x, s.rot_y, s.rot_z
    );
}

pub fn write_gps(out: &mut String, s: &GpsFix) {
    let _ = writeln!(
        out,
        "G,{},{},{},{},{},{},{},{}",
        s.timestamp_ms, s.lat, s.lon, s.alt_m, s.speed_mps, s.bearing_deg, s.accuracy_m, s.speed_accuracy_mps
    );
}

pub fn write_baro(out: &mut String, s: &BaroSample) {
    let _ = writeln!(out, "B,{},{}", s.timestamp_ms, s.pressure_hpa);
}

/// Reads a raw log. Unreadable lines are skipped and counted, since a log cut off by a
/// crash or a flat battery is still worth analysing.
pub struct RawLogReader<R> {
    input: R,
    line: Vec<u8>,
    state: State,
    skipped: u64,
}

#[derive(PartialEq)]
enum State {
    Header,
    Records,
    Done,
}

impl<R: BufRead> RawLogReader<R> {
    pub fn new(input: R) -> Self {
        Self {
            input,
            line: Vec::new(),
            state: State::Header,
            skipped: 0,
        }
    }

    pub fn skipped_lines(&self) -> u64 {
        self.skipped
    }

    fn read_line(&mut self) -> io::Result<Option<String>> {
        self.line.clear();
        let n = self.input.read_until(b'\n', &mut self.line)?;
        Ok((n > 0).then(|| String::from_utf8_lossy(&self.line).trim_end().to_owned()))
    }
}

impl<R: BufRead> Iterator for RawLogReader<R> {
    type Item = Result<Record, RawLogError>;

    fn next(&mut self) -> Option<Self::Item> {
        while self.state != State::Done {
            let line = match self.read_line() {
                Ok(line) => line,
                Err(e) => {
                    self.state = State::Done;
                    return Some(Err(e.into()));
                }
            };
            if self.state == State::Header {
                if line.as_deref() != Some(MAGIC) {
                    self.state = State::Done;
                    return Some(Err(RawLogError::NotARawLog));
                }
                self.state = State::Records;
                continue;
            }
            let Some(line) = line else {
                self.state = State::Done;
                break;
            };
            match parse(&line) {
                Some(r) => return Some(Ok(r)),
                None if line.is_empty() || line.starts_with('#') => {}
                None => self.skipped += 1,
            }
        }
        None
    }
}

fn parse(line: &str) -> Option<Record> {
    fn next<T: FromStr>(f: &mut Split<char>) -> Option<T> {
        f.next()?.parse().ok()
    }
    let f = &mut line.split(',');
    let kind = f.next()?;
    let timestamp_ms = next(f)?;
    let record = match kind {
        "I" => Record::Imu(ImuSample {
            timestamp_ms,
            lin_accel_x: next(f)?,
            lin_accel_y: next(f)?,
            lin_accel_z: next(f)?,
            rot_w: next(f)?,
            rot_x: next(f)?,
            rot_y: next(f)?,
            rot_z: next(f)?,
        }),
        "G" => Record::Gps(GpsFix {
            timestamp_ms,
            lat: next(f)?,
            lon: next(f)?,
            alt_m: next(f)?,
            speed_mps: next(f)?,
            bearing_deg: next(f)?,
            accuracy_m: next(f)?,
            speed_accuracy_mps: next(f)?,
        }),
        "B" => Record::Baro(BaroSample {
            timestamp_ms,
            pressure_hpa: next(f)?,
        }),
        _ => return None,
    };
    f.next().is_none().then_some(record)
}

/// One delivery from the phone's sensors.
#[derive(Debug, Clone, Default)]
pub struct Batch {
    pub imu: Vec<ImuSample>,
    pub gps: Vec<GpsFix>,
    pub baro: Vec<BaroSample>,
}

impl Batch {
    fn push(&mut self, r: Record) {
        match r {
            Record::Imu(s) => self.imu.push(s),
            Record::Gps(s) => self.gps.push(s),
            Record::Baro(s) => self.baro.push(s),
        }
    }
}

/// Groups records into batches covering `batch_ms` each, keeping their order, so that a
/// replay reaches the session the way the live ride did.
pub fn batches(records: impl Iterator<Item = Record>, batch_ms: u64) -> impl Iterator<Item = Batch> {
    let mut records = records.peekable();
    std::iter::from_fn(move || {
        let first = records.next()?;
        let end = first.timestamp_ms() + batch_ms;
        let mut batch = Batch::default();
        batch.push(first);
        while let Some(r) = records.next_if(|r| r.timestamp_ms() < end) {
            batch.push(r);
        }
        Some(batch)
    })
}
