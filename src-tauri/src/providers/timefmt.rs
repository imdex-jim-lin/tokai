//! Small time helpers shared by provider adapters.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn format_resets_in(iso: &str) -> String {
    let Some(target) = parse_iso_to_unix(iso) else {
        return iso.to_string();
    };
    format_resets_in_unix(target)
}

/// `target_ms` is a unix timestamp in milliseconds, the shape Cursor's billing cycle uses.
pub fn format_resets_in_unix_ms(target_ms: i64) -> String {
    format_resets_in_unix(target_ms / 1000)
}

pub fn format_resets_in_unix(target_secs: i64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let delta = target_secs - now;
    if delta <= 0 {
        return "now".into();
    }
    let days = delta / 86_400;
    let hours = (delta % 86_400) / 3_600;
    let mins = (delta % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

pub fn parse_iso_to_unix(iso: &str) -> Option<i64> {
    let trimmed = iso.trim().trim_end_matches('Z');
    let (date, rest) = trimmed.split_once('T')?;
    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: i64 = date_parts.next()?.parse().ok()?;
    let day: i64 = date_parts.next()?.parse().ok()?;

    let time = rest.split(['+', '-']).next().unwrap_or(rest);
    let mut time_parts = time.split(':');
    let hour: i64 = time_parts.next()?.parse().ok()?;
    let minute: i64 = time_parts.next()?.parse().ok()?;
    let second_str = time_parts.next().unwrap_or("0");
    let second: i64 = second_str
        .split('.')
        .next()
        .unwrap_or("0")
        .parse()
        .ok()?;

    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn format_system_now() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| format!("{}Z", d.as_secs()))
        .unwrap_or_else(|_| "0Z".into())
}
