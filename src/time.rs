// VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.

//! Just enough calendar arithmetic for release dates: seconds since 1970 from ISO 8601 text.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn num(s: &str) -> Option<i64> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}

/// "2026-12-11", "2026-12-11T10:20:30Z", "2026-12-11T10:20:30.5+03:00" -> seconds since 1970 (UTC).
/// A time without a zone is read as UTC.
pub fn parse(text: &str) -> Option<i64> {
    let text = text.trim();
    let date = text.get(..10)?;
    let (y, m, d) = (num(date.get(..4)?)?, num(date.get(5..7)?)?, num(date.get(8..10)?)?);
    if date.as_bytes()[4] != b'-' || date.as_bytes()[7] != b'-' || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let mut secs = days_from_civil(y, m, d) * 86400;
    let rest = &text[10..];
    if rest.is_empty() {
        return Some(secs);
    }
    let rest = rest.strip_prefix('T').or_else(|| rest.strip_prefix(' '))?;
    let clock = rest.get(..8)?;
    let (h, mi, s) = (num(clock.get(..2)?)?, num(clock.get(3..5)?)?, num(clock.get(6..8)?)?);
    secs += h * 3600 + mi * 60 + s;
    let mut zone = &rest[8..];
    if let Some(frac) = zone.strip_prefix('.') {
        zone = frac.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    match zone {
        "" | "Z" | "z" => Some(secs),
        _ => {
            let sign = match zone.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let z = zone[1..].replace(':', "");
            let (zh, zm) = (num(z.get(..2)?)?, num(z.get(2..4).unwrap_or("00"))?);
            Some(secs - sign * (zh * 3600 + zm * 60))
        }
    }
}

/// Whole days from `then` to `now`, rounded down.
pub fn days_between(then: i64, now: i64) -> i64 {
    (now - then).div_euclid(86400)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_iso_dates() {
        assert_eq!(parse("1970-01-02"), Some(86400));
        assert_eq!(parse("2024-06-13T08:24:03+00:00"), Some(1718267043));
        assert_eq!(parse("2024-06-13T08:24:03Z"), Some(1718267043));
        assert_eq!(parse("2024-06-13T11:24:03+03:00"), Some(1718267043));
        assert_eq!(parse("2024-06-13T08:24:03.123Z"), Some(1718267043));
        assert_eq!(parse("junk"), None);
        assert_eq!(days_between(0, 86399), 0);
        assert_eq!(days_between(0, 86400 * 3), 3);
    }
}
