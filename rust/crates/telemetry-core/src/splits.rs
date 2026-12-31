use crate::types::{Benchmark, BenchmarkSplit};

const ROLLING: f64 = 1.0 / 3.6;
const STANDING: f64 = 3.0 / 3.6;
const MAX_CREEP_MS: u64 = 1000;
const MAX_RUN_MS: u64 = 60_000;
const LIFT: f64 = 5.0 / 3.6;

const TARGETS: [(Benchmark, f64); 3] = [
    (Benchmark::Kmh40, 40.0 / 3.6),
    (Benchmark::Kmh60, 60.0 / 3.6),
    (Benchmark::Kmh100, 100.0 / 3.6),
];

/// Times standing starts. The clock starts when the bike leaves walking pace, and a run
/// ends when the rider backs off.
#[derive(Debug, Clone, Default)]
pub struct SplitTimer {
    last_still: Option<u64>,
    prev: Option<(u64, f64)>,
    run: Option<Run>,
}

#[derive(Debug, Clone)]
struct Run {
    start_ms: u64,
    peak: f64,
    next: usize,
}

impl SplitTimer {
    pub fn push(&mut self, t_ms: u64, speed: f64, out: &mut Vec<BenchmarkSplit>) {
        let prev = self.prev.replace((t_ms, speed));
        if speed <= ROLLING {
            self.last_still = Some(t_ms);
        }
        let Some((t0, v0)) = prev else { return };
        if v0 < STANDING && speed >= STANDING {
            // Creeping forward before pulling away must not count as part of the run.
            let start_ms = self
                .last_still
                .unwrap_or(t0)
                .max(t_ms.saturating_sub(MAX_CREEP_MS));
            self.run = Some(Run {
                start_ms,
                peak: speed,
                next: 0,
            });
        }
        let Some(run) = &mut self.run else { return };
        run.peak = run.peak.max(speed);
        if speed < STANDING || speed < run.peak - LIFT || t_ms - run.start_ms > MAX_RUN_MS {
            self.run = None;
            return;
        }
        while let Some(&(benchmark, target)) = TARGETS.get(run.next)
            && speed >= target
        {
            let frac = ((target - v0) / (speed - v0).max(1e-9)).clamp(0.0, 1.0);
            let at = t0 + ((t_ms - t0) as f64 * frac) as u64;
            out.push(BenchmarkSplit {
                benchmark,
                timestamp_ms: at,
                elapsed_ms: at.saturating_sub(run.start_ms) as u32,
            });
            run.next += 1;
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
