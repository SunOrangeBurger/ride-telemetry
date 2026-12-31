/// Detects a value staying above a threshold for a minimum time.
#[derive(Debug, Clone)]
pub struct SustainedDetector {
    enter: f64,
    severe: f64,
    min_ms: u64,
    run: Option<Run>,
}

#[derive(Debug, Clone)]
struct Run {
    start_ms: u64,
    last_ms: u64,
    start_speed: f64,
    max_speed: f64,
    peak: f64,
    above_since: Option<u64>,
    severe_since: Option<u64>,
    qualified: bool,
    severe: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sustained {
    pub start_ms: u64,
    pub duration_ms: u64,
    pub peak: f64,
    pub start_speed: f64,
    pub end_speed: f64,
    pub severe: bool,
}

/// Below this speed the phone is more likely being handled than ridden with.
const MIN_EVENT_SPEED: f64 = 2.0;
/// An event ends when the value falls below this share of the threshold, so that a brief
/// dip does not split one stop into two.
const EXIT_RATIO: f64 = 0.8;

impl SustainedDetector {
    pub fn new(enter: f64, severe: f64, min_ms: u64) -> Self {
        Self {
            enter,
            severe,
            min_ms,
            run: None,
        }
    }

    pub fn push(&mut self, t_ms: u64, value: f64, speed: f64) -> Option<Sustained> {
        if value < self.enter * EXIT_RATIO {
            return self.finish(speed);
        }
        if self.run.is_none() && value < self.enter {
            return None;
        }
        let min_ms = self.min_ms;
        let run = self.run.get_or_insert(Run {
            start_ms: t_ms,
            last_ms: t_ms,
            start_speed: speed,
            max_speed: speed,
            peak: 0.0,
            above_since: None,
            severe_since: None,
            qualified: false,
            severe: false,
        });
        run.last_ms = t_ms;
        run.peak = run.peak.max(value);
        run.max_speed = run.max_speed.max(speed);
        let held = |since: &mut Option<u64>, above: bool| {
            if !above {
                *since = None;
                return false;
            }
            t_ms - *since.get_or_insert(t_ms) >= min_ms
        };
        run.qualified |= held(&mut run.above_since, value >= self.enter);
        run.severe |= held(&mut run.severe_since, value >= self.severe);
        None
    }

    /// Ends the current run, for instance when the ride stops in the middle of it.
    pub fn finish(&mut self, speed: f64) -> Option<Sustained> {
        let r = self.run.take()?;
        (r.qualified && r.max_speed >= MIN_EVENT_SPEED).then_some(Sustained {
            start_ms: r.start_ms,
            duration_ms: r.last_ms - r.start_ms,
            peak: r.peak,
            start_speed: r.start_speed,
            end_speed: speed,
            severe: r.severe,
        })
    }

    pub fn reset(&mut self) {
        self.run = None;
    }
}

/// Detects a short vertical jolt. A longer one is not a pothole and is ignored.
#[derive(Debug, Clone)]
pub struct ImpulseDetector {
    threshold: f64,
    max_ms: u64,
    run: Option<(u64, u64, f64)>,
}

/// A wheel bounces after a hit; jolts closer together than this are the same hit.
const SAME_HIT_MS: u64 = 100;

impl ImpulseDetector {
    pub fn new(threshold: f64, max_ms: u64) -> Self {
        Self {
            threshold,
            max_ms,
            run: None,
        }
    }

    /// Returns the start, duration and peak of a completed jolt.
    pub fn push(&mut self, t_ms: u64, value: f64) -> Option<(u64, u64, f64)> {
        if value >= self.threshold {
            let run = self.run.get_or_insert((t_ms, t_ms, 0.0));
            run.1 = t_ms;
            run.2 = run.2.max(value);
            return None;
        }
        let (start, last, peak) = self.run?;
        if t_ms - last <= SAME_HIT_MS {
            return None;
        }
        self.run = None;
        let duration = last - start;
        (duration < self.max_ms).then_some((start, duration, peak))
    }

    pub fn reset(&mut self) {
        self.run = None;
    }
}
