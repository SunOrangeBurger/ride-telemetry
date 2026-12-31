//! Replays raw ride logs on a laptop, to tune detection thresholds without a phone.

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::PathBuf;
use telemetry_core::export::{write_csv, write_gpx};
use telemetry_core::rawlog::{self, RawLogReader};
use telemetry_core::session::TelemetrySession;
use telemetry_core::synth::SynthRide;
use telemetry_core::types::*;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Replay a raw log and print its summary, events and splits
    Analyze {
        ride: PathBuf,
        #[command(flatten)]
        thresholds: Thresholds,
        /// Also write the track as GPX
        #[arg(long)]
        gpx: Option<PathBuf>,
        /// Also write the computed points as CSV, for plotting
        #[arg(long)]
        points: Option<PathBuf>,
    },
    /// Write a synthetic demo ride as a raw log
    Synth { out: PathBuf },
}

#[derive(Args)]
struct Thresholds {
    /// Low-pass cutoff in Hz
    #[arg(long, default_value_t = TelemetryConfig::default().lowpass_hz)]
    lowpass_hz: f64,
    #[arg(long, default_value_t = TelemetryConfig::default().hard_brake_g)]
    hard_brake_g: f64,
    #[arg(long, default_value_t = TelemetryConfig::default().emergency_brake_g)]
    emergency_brake_g: f64,
    #[arg(long, default_value_t = TelemetryConfig::default().brake_min_ms)]
    brake_min_ms: u64,
    #[arg(long, default_value_t = TelemetryConfig::default().launch_g)]
    launch_g: f64,
    #[arg(long, default_value_t = TelemetryConfig::default().launch_min_ms)]
    launch_min_ms: u64,
    #[arg(long, default_value_t = TelemetryConfig::default().corner_g)]
    corner_g: f64,
    #[arg(long, default_value_t = TelemetryConfig::default().corner_min_ms)]
    corner_min_ms: u64,
    #[arg(long, default_value_t = TelemetryConfig::default().pothole_g)]
    pothole_g: f64,
    #[arg(long, default_value_t = TelemetryConfig::default().pothole_max_ms)]
    pothole_max_ms: u64,
}

impl Thresholds {
    fn config(self) -> TelemetryConfig {
        TelemetryConfig {
            lowpass_hz: self.lowpass_hz,
            hard_brake_g: self.hard_brake_g,
            emergency_brake_g: self.emergency_brake_g,
            brake_min_ms: self.brake_min_ms,
            launch_g: self.launch_g,
            launch_min_ms: self.launch_min_ms,
            corner_g: self.corner_g,
            corner_min_ms: self.corner_min_ms,
            pothole_g: self.pothole_g,
            pothole_max_ms: self.pothole_max_ms,
            ..TelemetryConfig::default()
        }
    }
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Analyze {
            ride,
            thresholds,
            gpx,
            points,
        } => {
            let file = File::open(&ride).with_context(|| format!("cannot open {}", ride.display()))?;
            let analysis = analyze(BufReader::new(file), thresholds.config())?;
            analysis.print();
            if let Some(path) = gpx {
                let name = ride.file_stem().unwrap_or_default().to_string_lossy();
                write_gpx(&mut create(&path)?, &name, &analysis.points, None)?;
            }
            if let Some(path) = points {
                write_csv(&mut create(&path)?, &analysis.points)?;
            }
        }
        Command::Synth { out } => {
            let mut log = rawlog::header();
            for b in SynthRide::demo(1_700_000_000_000).batches(200) {
                b.imu.iter().for_each(|s| rawlog::write_imu(&mut log, s));
                b.gps.iter().for_each(|s| rawlog::write_gps(&mut log, s));
                b.baro.iter().for_each(|s| rawlog::write_baro(&mut log, s));
            }
            create(&out)?.write_all(log.as_bytes())?;
        }
    }
    Ok(())
}

fn create(path: &PathBuf) -> Result<BufWriter<File>> {
    Ok(BufWriter::new(
        File::create(path).with_context(|| format!("cannot write {}", path.display()))?,
    ))
}

struct Analysis {
    start_ms: u64,
    locked_at_ms: Option<u64>,
    skipped: u64,
    totals: RideTotals,
    points: Vec<TelemetryPoint>,
    events: Vec<RideEvent>,
    splits: Vec<BenchmarkSplit>,
}

fn analyze(input: BufReader<File>, config: TelemetryConfig) -> Result<Analysis> {
    let mut reader = RawLogReader::new(input);
    let mut failure = None;
    let mut session = TelemetrySession::new(config);
    let mut a = Analysis {
        start_ms: 0,
        locked_at_ms: None,
        skipped: 0,
        totals: RideTotals::default(),
        points: vec![],
        events: vec![],
        splits: vec![],
    };
    let records = reader
        .by_ref()
        .map_while(|r| r.map_err(|e| failure = Some(e)).ok());
    for b in rawlog::batches(records, 200) {
        let t = b
            .imu
            .first()
            .map(|s| s.timestamp_ms)
            .or(b.gps.first().map(|f| f.timestamp_ms));
        let out = session.ingest(&b.imu, &b.gps, &b.baro);
        if a.start_ms == 0 {
            a.start_ms = t.unwrap_or(0);
        }
        if out.hud.calibration == CalibrationState::Locked && a.locked_at_ms.is_none() {
            a.locked_at_ms = t;
        }
        a.take(out);
    }
    a.take(session.finish());
    if let Some(e) = failure {
        return Err(e.into());
    }
    a.skipped = reader.skipped_lines();
    Ok(a)
}

impl Analysis {
    fn take(&mut self, out: TickOutput) {
        self.points.extend(out.points);
        self.events.extend(out.events);
        self.splits.extend(out.splits);
        self.totals = out.totals;
    }

    fn at(&self, t_ms: u64) -> String {
        let s = t_ms.saturating_sub(self.start_ms) / 1000;
        format!("{:>3}:{:02}", s / 60, s % 60)
    }

    fn print(&self) {
        let t = &self.totals;
        let kmh = |mps: f64| mps * 3.6;
        let clock = |ms: u64| format!("{}:{:02}", ms / 60_000, ms / 1000 % 60);
        let split = |ms: Option<u32>| ms.map_or("-".into(), |ms| format!("{:.2} s", f64::from(ms) / 1000.0));
        println!("Distance           {:.2} km", t.distance_m / 1000.0);
        println!(
            "Time               {} total, {} moving",
            clock(t.elapsed_ms),
            clock(t.moving_ms)
        );
        println!("Top speed          {:.1} km/h", kmh(t.top_speed_mps.into()));
        println!(
            "Average speed      {:.1} km/h moving, {:.1} km/h overall",
            kmh(t.avg_moving_speed_mps()),
            kmh(t.avg_total_speed_mps())
        );
        println!(
            "Climb / descent    {:.0} m / {:.0} m",
            t.elevation_gain_m, t.elevation_loss_m
        );
        println!("Best 0-40          {}", split(t.best_0_40_ms));
        println!("Best 0-60          {}", split(t.best_0_60_ms));
        println!("Best 0-100         {}", split(t.best_0_100_ms));
        println!(
            "Smoothness         {}",
            t.smoothness_score().map_or("too short".into(), |s| s.to_string())
        );
        println!("Hard brakes        {}", t.hard_brakes);
        println!("Emergency brakes   {}", t.emergency_brakes);
        println!("Launches           {}", t.launches);
        println!("Hard corners       {}", t.hard_corners);
        println!("Rough road         {}", t.rough_road);
        match self.locked_at_ms {
            Some(ms) => println!("Forward axis       locked at{}", self.at(ms)),
            None => {
                println!("Forward axis       never locked: braking, launches and splits were not measured")
            }
        }
        if self.skipped > 0 {
            println!("Unreadable lines   {}", self.skipped);
        }
        if !self.events.is_empty() {
            println!("\n  time  event             peak G  duration      speed km/h");
        }
        for e in &self.events {
            println!(
                "{}  {:<16} {:>+7.2}  {:>5} ms  {:>5.0} -> {:.0}",
                self.at(e.timestamp_ms),
                format!("{:?}", e.event_type),
                e.peak_g,
                e.duration_ms,
                kmh(e.start_speed_mps.into()),
                kmh(e.end_speed_mps.into())
            );
        }
    }
}
