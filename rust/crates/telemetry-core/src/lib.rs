//! ApexRide's signal processing: turns phone motion and GPS samples into speed, braking,
//! lean, ride events and splits. Pure computation, with no Android or file dependencies.
//!
//! Units are SI throughout: metres, seconds, m/s, m/s². Accelerations reported to riders
//! are in G. Timestamps are Unix milliseconds.

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();

mod calibration;
pub mod elevation;
mod events;
pub mod export;
pub mod filter;
pub mod geo;
pub mod kalman;
pub mod orientation;
pub mod rawlog;
mod score;
pub mod session;
mod splits;
pub mod synth;
pub mod types;

pub const G: f64 = 9.80665;
