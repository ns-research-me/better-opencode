//! Minimal UTC time helpers (std only).
//!
//! Replaces the `chrono` dependency (flagged unmaintained,
//! RUSTSEC-2026-0543, in the round-17 audit): the app only ever
//! needed "now in epoch millis" and formatting a millis timestamp
//! as a UTC date/datetime. Civil-date conversion is the standard
//! days-from-civil inverse algorithm (Howard Hinnant), tested
//! against known timestamps including leap days and pre-epoch
//! values. Years outside 0000..=9999 format as `None` rather than
//! producing a misleading string.

use std::time::{SystemTime, UNIX_EPOCH};

/// Current time as Unix epoch milliseconds (0 if the system clock
/// is set before the epoch, which no real install should be).
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Days since the epoch for a civil date (Hinnant
/// days-from-civil, inverse of `civil_from_days`).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64; // [0, 11]
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Epoch millis at 00:00 UTC on 1 January of `year`
/// (round 288, behind `boc stats --year`). The caller
/// bounds the year; the arithmetic itself is exact
/// for any year the civil algorithm covers.
pub fn year_start_ms_utc(year: i64) -> i64 {
    days_from_civil(year, 1, 1).saturating_mul(86_400_000)
}

fn parts(ms: i64) -> Option<(i64, u32, u32, u32, u32, u32)> {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    if !(0..=9999).contains(&year) {
        return None;
    }
    Some((
        year,
        month,
        day,
        (tod / 3600) as u32,
        ((tod % 3600) / 60) as u32,
        (tod % 60) as u32,
    ))
}

/// `YYYY-MM-DD` in UTC.
pub fn format_date_utc(ms: i64) -> Option<String> {
    let (y, mo, d, ..) = parts(ms)?;
    Some(format!("{y:04}-{mo:02}-{d:02}"))
}

/// `YYYY-MM-DDTHH:MM:SSZ` in UTC.
pub fn format_datetime_utc(ms: i64) -> Option<String> {
    let (y, mo, d, h, mi, s) = parts(ms)?;
    Some(format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z"))
}

/// `YYYY-MM-DD HH:MM UTC`.
pub fn format_datetime_utc_human(ms: i64) -> Option<String> {
    let (y, mo, d, h, mi, _) = parts(ms)?;
    Some(format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02} UTC"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_timestamps() {
        assert_eq!(format_datetime_utc(0).unwrap(), "1970-01-01T00:00:00Z");
        assert_eq!(format_date_utc(0).unwrap(), "1970-01-01");
        // 2026-12-17T04:21:40Z
        assert_eq!(
            format_datetime_utc(1_797_481_300_000).unwrap(),
            "2026-12-17T04:21:40Z"
        );
        // Leap day: 2024-02-29T12:00:00Z
        assert_eq!(
            format_datetime_utc(1_709_208_000_000).unwrap(),
            "2024-02-29T12:00:00Z"
        );
        // Day after a non-leap February: 2023-03-01T00:00:00Z
        assert_eq!(
            format_datetime_utc(1_677_628_800_000).unwrap(),
            "2023-03-01T00:00:00Z"
        );
        // Pre-epoch: 1969-12-31T23:59:59Z, and negative millis floor correctly.
        assert_eq!(format_datetime_utc(-1000).unwrap(), "1969-12-31T23:59:59Z");
        assert_eq!(format_datetime_utc(-1).unwrap(), "1969-12-31T23:59:59Z");
        assert_eq!(
            format_datetime_utc_human(0).unwrap(),
            "1970-01-01 00:00 UTC"
        );
    }

    #[test]
    fn year_start_round_trips() {
        // Round 288: Jan 1 UTC starts, leap and
        // non-leap years, pre-epoch year.
        assert_eq!(year_start_ms_utc(1970), 0);
        assert_eq!(
            format_datetime_utc(year_start_ms_utc(2026)).unwrap(),
            "2026-01-01T00:00:00Z"
        );
        assert_eq!(
            format_datetime_utc(year_start_ms_utc(2027) - 1).unwrap(),
            "2026-12-31T23:59:59Z"
        );
        // 2024 is a leap year: 366 days to 2025.
        assert_eq!(
            year_start_ms_utc(2025) - year_start_ms_utc(2024),
            366 * 86_400_000
        );
        assert_eq!(
            year_start_ms_utc(2026) - year_start_ms_utc(2025),
            365 * 86_400_000
        );
        assert_eq!(
            format_date_utc(year_start_ms_utc(1969)).unwrap(),
            "1969-01-01"
        );
    }

    #[test]
    fn out_of_range_is_none() {
        assert!(format_date_utc(i64::MAX).is_none());
        assert!(format_date_utc(i64::MIN).is_none());
    }

    #[test]
    fn now_ms_is_plausible() {
        // After 2026-01-01, before 2100-01-01.
        let now = now_ms();
        assert!(now > 1_767_225_600_000 && now < 4_102_444_800_000, "{now}");
    }
}
