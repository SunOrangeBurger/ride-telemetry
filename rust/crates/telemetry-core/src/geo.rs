use std::ops::Range;

const EARTH_RADIUS_M: f64 = 6_371_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

impl LatLon {
    pub fn new(lat: f64, lon: f64) -> Self {
        Self { lat, lon }
    }

    pub fn is_valid(&self) -> bool {
        self.lat.abs() <= 90.0 && self.lon.abs() <= 180.0
    }
}

/// Great-circle distance.
pub fn distance_m(a: LatLon, b: LatLon) -> f64 {
    let (la, lb) = (a.lat.to_radians(), b.lat.to_radians());
    let dlat = (lb - la) / 2.0;
    let dlon = (b.lon - a.lon).to_radians() / 2.0;
    let h = dlat.sin().powi(2) + la.cos() * lb.cos() * dlon.sin().powi(2);
    2.0 * EARTH_RADIUS_M * h.sqrt().min(1.0).asin()
}

/// Metres east and north of `origin`, on a flat projection that is accurate at ride scale.
pub fn offset_m(origin: LatLon, p: LatLon) -> (f64, f64) {
    let scale = EARTH_RADIUS_M.to_radians();
    let east = (p.lon - origin.lon) * scale * origin.lat.to_radians().cos();
    (east, (p.lat - origin.lat) * scale)
}

/// Douglas-Peucker: indices of the points that keep the line within `tolerance_m`.
pub fn simplify(line: &[LatLon], tolerance_m: f64) -> Vec<usize> {
    if line.len() < 3 {
        return (0..line.len()).collect();
    }
    let mut keep = vec![false; line.len()];
    keep[0] = true;
    keep[line.len() - 1] = true;
    // An explicit stack: recursion depth can reach the number of points.
    let mut spans = vec![(0, line.len() - 1)];
    while let Some((a, b)) = spans.pop() {
        let mut worst = (tolerance_m, None);
        for i in a + 1..b {
            let d = distance_to_segment(line[i], line[a], line[b]);
            if d > worst.0 {
                worst = (d, Some(i));
            }
        }
        if let (_, Some(i)) = worst {
            keep[i] = true;
            spans.push((a, i));
            spans.push((i, b));
        }
    }
    (0..line.len()).filter(|&i| keep[i]).collect()
}

fn distance_to_segment(p: LatLon, a: LatLon, b: LatLon) -> f64 {
    let ((px, py), (bx, by)) = (offset_m(a, p), offset_m(a, b));
    let len2 = bx * bx + by * by;
    let t = if len2 > 0.0 {
        ((px * bx + py * by) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (px - t * bx).hypot(py - t * by)
}

/// The part of a ride that can be shared without showing where it started or ended: no
/// point in the range is within `radius_m` of the first or the last point.
///
/// This cuts by distance from home, not by distance ridden, because a ride that loops
/// back past the house would otherwise still give it away. When a ride passes home in the
/// middle, the longest stretch that stays clear is returned.
pub fn privacy_trim(line: &[LatLon], radius_m: f64) -> Range<usize> {
    let (Some(&first), Some(&last)) = (line.first(), line.last()) else {
        return 0..0;
    };
    let mut best = 0..0;
    let mut start = None;
    for i in 0..=line.len() {
        let clear = line
            .get(i)
            .is_some_and(|&p| distance_m(p, first) >= radius_m && distance_m(p, last) >= radius_m);
        match (clear, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if i - s > best.len() {
                    best = s..i;
                }
                start = None;
            }
            _ => {}
        }
    }
    best
}
