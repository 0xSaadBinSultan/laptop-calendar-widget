use crate::ffi::Rect;
use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::Path,
};

pub fn read(path: &Path) -> Value {
    fs::read(path)
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or(json!({}))
}
pub fn write(path: &Path, data: &Value) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing data directory"))?;
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(
        ".native-{}-{}",
        std::process::id(),
        Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    let result = (|| {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        f.write_all(serde_json::to_vec_pretty(data)?.as_slice())?;
        f.write_all(b"\n")?;
        f.sync_all()?;
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if temporary.exists() {
        let _ = fs::remove_file(temporary);
    }
    result
}
pub fn timezone(config: &Value) -> Tz {
    config
        .get("timezone")
        .and_then(Value::as_str)
        .unwrap_or("America/New_York")
        .parse()
        .unwrap_or(chrono_tz::America::New_York)
}
pub fn today(zone: Tz) -> NaiveDate {
    Utc::now().with_timezone(&zone).date_naive()
}
pub fn instant(text: &str, zone: Tz) -> Option<DateTime<Tz>> {
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|v| v.with_timezone(&zone))
        .or_else(|| {
            NaiveDate::parse_from_str(text, "%Y-%m-%d")
                .ok()
                .and_then(|d| {
                    zone.from_local_datetime(&d.and_hms_opt(0, 0, 0)?)
                        .earliest()
                })
        })
}
pub fn on_day(event: &Value, day: NaiveDate, zone: Tz) -> bool {
    let Some(start) = event
        .get("start")
        .and_then(Value::as_str)
        .and_then(|s| instant(s, zone))
    else {
        return false;
    };
    let end = event
        .get("end")
        .and_then(Value::as_str)
        .and_then(|s| instant(s, zone))
        .unwrap_or(start);
    let Some(lo) = zone
        .from_local_datetime(&day.and_hms_opt(0, 0, 0).unwrap())
        .earliest()
    else {
        return false;
    };
    let Some(hi) = zone
        .from_local_datetime(&(day + Duration::days(1)).and_hms_opt(0, 0, 0).unwrap())
        .earliest()
    else {
        return false;
    };
    if start == end {
        start >= lo && start < hi
    } else {
        start < hi && end > lo
    }
}
pub fn month_days(year: i32, month: u32) -> Vec<NaiveDate> {
    let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return vec![];
    };
    let start = first - Duration::days(first.weekday().num_days_from_sunday() as i64);
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    }
    .unwrap();
    let weeks = ((next - start).num_days() + 6) / 7;
    (0..weeks * 7).map(|i| start + Duration::days(i)).collect()
}
pub fn shifted(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let n = year * 12 + month as i32 - 1 + delta;
    (n.div_euclid(12), (n.rem_euclid(12) + 1) as u32)
}
pub fn resized(r: Rect, edge: &str, dx: i32, dy: i32, minimum: (i32, i32), shift: bool) -> Rect {
    let (mut x, mut y, mut w, mut h) = (r.x, r.y, r.width, r.height);
    let right = x + w;
    let bottom = y + h;
    if shift && edge.len() == 2 {
        let tw = w + if edge.contains('w') { -dx } else { dx };
        let th = h + if edge.contains('n') { -dy } else { dy };
        let scale = ((w as f64 * tw as f64 + h as f64 * th as f64)
            / (w as f64 * w as f64 + h as f64 * h as f64))
            .max(minimum.0 as f64 / w as f64)
            .max(minimum.1 as f64 / h as f64);
        w = (w as f64 * scale).round() as i32;
        h = (h as f64 * scale).round() as i32;
        if edge.contains('w') {
            x = right - w;
        }
        if edge.contains('n') {
            y = bottom - h;
        }
    } else {
        if edge.contains('w') {
            x = (x + dx).min(right - minimum.0);
            w = right - x;
        } else if edge.contains('e') {
            w = (w + dx).max(minimum.0);
        }
        if edge.contains('n') {
            y = (y + dy).min(bottom - minimum.1);
            h = bottom - y;
        } else if edge.contains('s') {
            h = (h + dy).max(minimum.1);
        }
    }
    Rect {
        x,
        y,
        width: w,
        height: h,
    }
}
pub fn encode(text: &str) -> String {
    text.as_bytes()
        .iter()
        .map(|&b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
pub fn private_mode(path: &Path) -> bool {
    fs::metadata(path)
        .map(|m| m.permissions().mode() & 0o077 == 0)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sunday_first_month_crosses_year() {
        let d = month_days(2026, 1);
        assert_eq!(d[0].to_string(), "2025-12-28");
        assert_eq!(d.len() % 7, 0);
    }
    #[test]
    fn midnight_all_day_end_is_exclusive() {
        let e = json!({"start":"2026-12-03","end":"2026-12-04","all_day":true});
        let z = chrono_tz::America::New_York;
        assert!(on_day(&e, NaiveDate::from_ymd_opt(2026, 12, 3).unwrap(), z));
        assert!(!on_day(
            &e,
            NaiveDate::from_ymd_opt(2026, 12, 4).unwrap(),
            z
        ));
    }
    #[test]
    fn dst_boundary_uses_local_calendar_day() {
        let z = chrono_tz::America::New_York;
        let e = json!({"start":"2026-03-08T01:30:00-05:00","end":"2026-03-08T03:30:00-04:00"});
        assert!(on_day(&e, NaiveDate::from_ymd_opt(2026, 3, 8).unwrap(), z));
    }
    #[test]
    fn point_events_only_appear_once() {
        let z = chrono_tz::America::New_York;
        let e = json!({"start":"2026-12-03T00:00:00-05:00","end":"2026-12-03T00:00:00-05:00"});
        assert!(on_day(&e, NaiveDate::from_ymd_opt(2026, 12, 3).unwrap(), z));
        assert!(!on_day(
            &e,
            NaiveDate::from_ymd_opt(2026, 12, 2).unwrap(),
            z
        ));
    }
    #[test]
    fn shift_month_handles_negative_values() {
        assert_eq!(shifted(2026, 1, -1), (2025, 12));
        assert_eq!(shifted(2026, 12, 1), (2027, 1));
    }
    #[test]
    fn north_west_resize_preserves_far_corner() {
        let r = Rect {
            x: 10,
            y: 20,
            width: 400,
            height: 300,
        };
        let n = resized(r, "nw", 200, 200, (300, 150), false);
        assert_eq!((n.x + n.width, n.y + n.height), (410, 320));
        assert_eq!((n.width, n.height), (300, 150));
    }
    #[test]
    fn shift_corner_preserves_aspect() {
        let r = Rect {
            x: 0,
            y: 0,
            width: 400,
            height: 200,
        };
        let n = resized(r, "se", 100, 100, (200, 100), true);
        assert!((n.width as f64 / n.height as f64 - 2.).abs() < 0.02);
    }
    #[test]
    fn url_encoding_does_not_insert_paths() {
        assert_eq!(encode("name/with spaces@x"), "name%2Fwith%20spaces%40x");
    }
}
