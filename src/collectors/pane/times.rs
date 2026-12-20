//! Reset-time and period-end epoch calculations.
#![allow(unused_imports)]
use std::sync::OnceLock;
use chrono::{Datelike, Duration, Local, TimeZone, Timelike};
use regex::Regex;
use serde_json::{json, Value};
use super::super::util::{now_epoch, to_percent};
use crate::logging;
use crate::snapshot::{snapshot, Window};
use super::*;

/// Grace added to a window length before a parsed reset is called impossible.
///
/// Pane text is rendered to whole minutes and can be captured a moment after
/// the CLI drew it, so a genuine "resets in one full window" reading may land
/// slightly beyond the exact window length.
pub const RESET_HORIZON_SLACK_SECONDS: i64 = 180;

pub const FIVE_HOUR_SECONDS: Option<i64> = Some(5 * 3600);

pub const WEEK_SECONDS: Option<i64> = Some(7 * 86400);

pub const MONTH_SECONDS: Option<i64> = Some(31 * 86400);

/// Whether a Codex usage line belongs to the separate Luna reserve pool.
pub fn is_luna_reserve_line(line: &str) -> bool {
    line.to_ascii_lowercase().contains("luna reserve")
}

pub fn month_number(abbr: &str) -> Option<u32> {
    match abbr.to_ascii_lowercase().as_str() {
        "jan" => Some(1),
        "feb" => Some(2),
        "mar" => Some(3),
        "apr" => Some(4),
        "may" => Some(5),
        "jun" => Some(6),
        "jul" => Some(7),
        "aug" => Some(8),
        "sep" => Some(9),
        "oct" => Some(10),
        "nov" => Some(11),
        "dec" => Some(12),
        _ => None,
    }
}

pub fn local_from_timestamp(now: f64) -> chrono::DateTime<Local> {
    Local
        .timestamp_opt(now as i64, 0)
        .single()
        .unwrap_or_else(|| Local.timestamp_opt(0, 0).single().unwrap())
}

pub fn pane_reset_duration_epoch(line: &str, now: f64) -> Option<i64> {
    let caps = re(PANE_RESET_IN).captures(line)?;
    if caps.get(1).is_none() && caps.get(2).is_none() && caps.get(3).is_none() {
        return None;
    }
    let days: i64 = caps
        .get(1)
        .map(|m| m.as_str().parse().unwrap_or(0))
        .unwrap_or(0);
    let hours: i64 = caps
        .get(2)
        .map(|m| m.as_str().parse().unwrap_or(0))
        .unwrap_or(0);
    let minutes: i64 = caps
        .get(3)
        .map(|m| m.as_str().parse().unwrap_or(0))
        .unwrap_or(0);
    let total = days * 86400 + hours * 3600 + minutes * 60;
    if total <= 0 {
        return None;
    }
    Some(now as i64 + total)
}

pub fn pane_period_end_epoch(line: &str, now: f64) -> Option<i64> {
    let caps = re(PANE_PERIOD_END).captures(line)?;
    let mut descriptor = caps.get(1)?.as_str().trim().to_string();
    if descriptor.ends_with(')') {
        descriptor.pop();
    }
    if let Some(duration) = pane_reset_duration_epoch(&format!("resets {descriptor}"), now) {
        return Some(duration);
    }
    let (day, month_abbr) = if let Some(dm) = re(DAY_MONTH).captures(&descriptor) {
        (
            dm.get(1)?.as_str().parse::<u32>().ok()?,
            dm.get(2)?.as_str().to_string(),
        )
    } else {
        let md = re(MONTH_DAY).captures(&descriptor)?;
        (
            md.get(2)?.as_str().parse::<u32>().ok()?,
            md.get(1)?.as_str().to_string(),
        )
    };
    let month = month_number(&month_abbr)?;
    let base = local_from_timestamp(now);
    let candidate = base
        .with_month(month)?
        .with_day(day)?
        .with_hour(23)?
        .with_minute(59)?
        .with_second(59)?
        .with_nanosecond(0)?;
    let mut candidate = candidate;
    if candidate.timestamp() < now as i64 - 86400 {
        candidate = candidate.with_year(candidate.year() + 1)?;
    }
    Some(candidate.timestamp())
}

/// Whether a parsed reset moment can belong to a window of `max_seconds`.
///
/// A window resets at most one window length from now, so anything further out
/// came from a mis-read line (or an invented day rollover) and is dropped.
/// Moments already in the past stay plausible: they mean the window rolled over
/// while the pane text aged, which consumers render as replenished.
pub fn reset_within_window(epoch: i64, now: f64, max_seconds: Option<i64>) -> bool {
    match max_seconds {
        Some(max) => epoch - now as i64 <= max + RESET_HORIZON_SLACK_SECONDS,
        None => true,
    }
}

/// Parse a "resets HH:MM" clock descriptor into an epoch. Codex can emit
/// either 24-hour times or 12-hour times with AM/PM.
///
/// A bare clock time carries no date, so a time that already passed today
/// normally means tomorrow. That inference is only valid when tomorrow still
/// fits inside the window: a 5h window cannot reset 24h from now. When it does
/// not fit, the pane text is simply older than the reset it names, so the
/// already-passed moment is returned as-is and the window counts as reset.
///
/// * `line` - One pane line, expected to contain a `resets ...` descriptor.
/// * `now` - Epoch seconds the pane text was observed at.
/// * `max_seconds` - Window length bounding the rollover, when known.
pub fn pane_reset_epoch(line: &str, now: f64, max_seconds: Option<i64>) -> Option<i64> {
    let reset = re(PANE_RESET).captures(line)?;
    let descriptor = reset.get(1)?.as_str();
    let clock = re(PANE_RESET_CLOCK).captures(descriptor)?;
    let mut hour: u32 = clock.get(1)?.as_str().parse().ok()?;
    if let Some(meridiem) = clock.get(3) {
        if hour == 0 || hour > 12 {
            return None;
        }
        hour = hour % 12
            + if meridiem.as_str().eq_ignore_ascii_case("pm") {
                12
            } else {
                0
            };
    }
    let minute: u32 = clock.get(2)?.as_str().parse().ok()?;
    let base = local_from_timestamp(now);
    if let Some(day) = re(PANE_RESET_DATE).captures(descriptor) {
        let month = month_number(day.get(2)?.as_str())?;
        let day_num: u32 = day.get(1)?.as_str().parse().ok()?;
        let candidate = base
            .with_month(month)?
            .with_day(day_num)?
            .with_hour(hour)?
            .with_minute(minute)?
            .with_second(0)?
            .with_nanosecond(0)?;
        let mut candidate = candidate;
        if candidate.timestamp() < now as i64 - 86400 {
            candidate = candidate.with_year(candidate.year() + 1)?;
        }
        return Some(candidate.timestamp());
    }
    let mut candidate = base
        .with_hour(hour)?
        .with_minute(minute)?
        .with_second(0)?
        .with_nanosecond(0)?;
    if candidate.timestamp() <= now as i64 {
        let rolled = candidate + Duration::days(1);
        if reset_within_window(rolled.timestamp(), now, max_seconds) {
            candidate = rolled;
        } else {
            logging::debug(format!(
                "pane reset {} already passed and a day rollover exceeds the window; \
treating the window as reset",
                candidate.format("%H:%M")
            ));
        }
    }
    Some(candidate.timestamp())
}
