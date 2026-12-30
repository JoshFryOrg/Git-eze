//! Relative times for the graph ("3 days ago"), without a date library.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// How long ago, in the largest whole unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ago {
    Now,
    Minutes(i64),
    Hours(i64),
    Days(i64),
    Months(i64),
    Years(i64),
}

pub fn ago(then: i64, now: i64) -> Ago {
    let secs = (now - then).max(0);
    match secs {
        0..60 => Ago::Now,
        60..3_600 => Ago::Minutes(secs / 60),
        3_600..86_400 => Ago::Hours(secs / 3_600),
        86_400..2_592_000 => Ago::Days(secs / 86_400),
        2_592_000..31_536_000 => Ago::Months(secs / 2_592_000),
        _ => Ago::Years(secs / 31_536_000),
    }
}

/// The date and time on this computer's clock, `2026-12-24 11:15`: the same in every language.
/// Empty for a time no calendar has.
pub fn exact(then: i64) -> String {
    exact_in(then, jiff::tz::TimeZone::system())
}

fn exact_in(then: i64, zone: jiff::tz::TimeZone) -> String {
    jiff::Timestamp::from_second(then)
        .map(|t| {
            t.to_zoned_datetime(zone)
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// In English, for the command line; the windows say it with `ui::strings::ago`.
pub fn relative(then: i64, now: i64) -> String {
    let (n, unit) = match ago(then, now) {
        Ago::Now => return "just now".to_string(),
        Ago::Minutes(n) => (n, "minute"),
        Ago::Hours(n) => (n, "hour"),
        Ago::Days(n) => (n, "day"),
        Ago::Months(n) => (n, "month"),
        Ago::Years(n) => (n, "year"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// Seconds since 1970 of an RFC 3339 time (`2026-12-10T10:00:00Z`, `...+02:00`, fractions
/// ignored), as providers write them; `None` when it is not one.
pub fn parse_rfc3339(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b't' | b' ') {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> {
        let t = s.get(r)?;
        t.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| t.parse().ok())
            .flatten()
    };
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (hh, mm, ss) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || ss > 60 {
        return None;
    }
    let mut rest = &s[19..];
    if let Some(r) = rest.strip_prefix('.') {
        rest = r.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    let offset = match rest {
        "Z" | "z" | "" => 0,
        o if o.len() == 6 && (o.starts_with('+') || o.starts_with('-')) && &o[3..4] == ":" => {
            let h: i64 = o[1..3].parse().ok()?;
            let mi: i64 = o[4..6].parse().ok()?;
            let v = h * 3600 + mi * 60;
            if o.starts_with('-') { -v } else { v }
        }
        _ => return None,
    };
    // Days from civil (Howard Hinnant's algorithm).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss - offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_times_follow_the_zone() {
        let zone = |h| jiff::tz::TimeZone::fixed(jiff::tz::offset(h));
        assert_eq!(exact_in(1_600_000_000, zone(0)), "2020-09-13 12:26");
        assert_eq!(exact_in(1_600_000_000, zone(12)), "2020-09-14 00:26");
        assert_eq!(exact_in(i64::MAX, zone(0)), "");
    }

    #[test]
    fn reads_provider_times() {
        assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_rfc3339("2026-12-10T10:00:00Z"), Some(1_796_896_800));
        assert_eq!(
            parse_rfc3339("2026-12-10T12:00:00.123+02:00"),
            Some(1_796_896_800)
        );
        assert_eq!(parse_rfc3339("2000-03-01T00:00:00Z"), Some(951_868_800));
        assert_eq!(parse_rfc3339("yesterday"), None);
        assert_eq!(parse_rfc3339("2026-13-10T10:00:00Z"), None);
    }

    #[test]
    fn formats_each_unit() {
        assert_eq!(relative(100, 130), "just now");
        assert_eq!(relative(0, 60), "1 minute ago");
        assert_eq!(relative(0, 7_200), "2 hours ago");
        assert_eq!(relative(0, 86_400 * 3), "3 days ago");
        assert_eq!(relative(0, 2_592_000 * 2), "2 months ago");
        assert_eq!(relative(0, 31_536_000), "1 year ago");
        assert_eq!(
            relative(200, 100),
            "just now",
            "clock skew never goes negative"
        );
    }
}
