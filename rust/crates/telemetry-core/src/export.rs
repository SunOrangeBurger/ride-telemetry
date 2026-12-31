use crate::geo::{LatLon, privacy_trim};
use crate::types::TelemetryPoint;
use std::io::{self, Write};

/// Writes a ride as GPX. With `trim_radius_m`, every position near the start and the end
/// is left out, so that sharing a ride does not show where the rider lives.
pub fn write_gpx(
    out: &mut impl Write,
    name: &str,
    points: &[TelemetryPoint],
    trim_radius_m: Option<f64>,
) -> io::Result<()> {
    let points = match trim_radius_m {
        Some(r) => {
            let line: Vec<LatLon> = points.iter().map(|p| LatLon::new(p.lat, p.lon)).collect();
            &points[privacy_trim(&line, r)]
        }
        None => points,
    };
    writeln!(out, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>")?;
    writeln!(
        out,
        "<gpx version=\"1.1\" creator=\"ride-telemetry\" xmlns=\"http://www.topografix.com/GPX/1/1\">"
    )?;
    writeln!(out, "<trk><name>{}</name>", escape(name))?;
    // Positions without GPS are guesses, so the track is broken there instead.
    for seg in points.split(|p| p.interpolated).filter(|s| !s.is_empty()) {
        writeln!(out, "<trkseg>")?;
        for p in seg {
            write!(out, "<trkpt lat=\"{:.7}\" lon=\"{:.7}\">", p.lat, p.lon)?;
            if p.alt_m.is_finite() {
                write!(out, "<ele>{:.1}</ele>", p.alt_m)?;
            }
            writeln!(out, "<time>{}</time></trkpt>", iso8601(p.timestamp_ms))?;
        }
        writeln!(out, "</trkseg>")?;
    }
    writeln!(out, "</trk>\n</gpx>")
}

/// Writes every stored point as CSV, untrimmed.
pub fn write_csv(out: &mut impl Write, points: &[TelemetryPoint]) -> io::Result<()> {
    writeln!(
        out,
        "timestamp_ms,lat,lon,alt_m,accuracy_m,speed_mps,longitudinal_g,lateral_g,lean_deg,interpolated"
    )?;
    for p in points {
        writeln!(
            out,
            "{},{:.7},{:.7},{:.1},{:.1},{:.2},{:.3},{:.3},{:.1},{}",
            p.timestamp_ms,
            p.lat,
            p.lon,
            p.alt_m,
            p.accuracy_m,
            p.fused_speed_mps,
            p.long_g,
            p.lat_g,
            p.lean_deg,
            p.interpolated
        )?;
    }
    Ok(())
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Unix milliseconds as UTC, using Howard Hinnant's `civil_from_days`.
fn iso8601(ms: u64) -> String {
    let secs = ms / 1000;
    let (days, sod) = (secs / 86_400, secs % 86_400);
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    let (h, m, s) = (sod / 3600, sod / 60 % 60, sod % 60);
    format!(
        "{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}.{:03}Z",
        ms % 1000
    )
}
