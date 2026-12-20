//! Per-window reset/percent extraction and polarity rules.
#![allow(unused_imports)]
use std::sync::OnceLock;
use chrono::{Datelike, Duration, Local, TimeZone, Timelike};
use regex::Regex;
use serde_json::{json, Value};
use super::super::util::{now_epoch, to_percent};
use crate::logging;
use crate::snapshot::{snapshot, Window};
use super::*;

pub const PANE_PERCENT: &str = r"(\d+(?:\.\d+)?)\s*%";

pub const CODEX_RESETS_AVAILABLE: &str = r"(?i)\b(\d+|no)\s+(?:usage\s+limit\s+)?resets?\s+available\b";

pub const PANE_RESET: &str = r"(?i)\bresets?\b\s*(?:at\s+)?(.+)$";

pub const PANE_RESET_CLOCK: &str = r"(?i)\b([01]?\d|2[0-3]):([0-5]\d)(?:\s*([ap]m))?\b";

pub const PANE_RESET_DATE: &str = r"(?i)\b(\d{1,2})\s+([A-Za-z]{3})";

pub const PANE_RESET_IN: &str = r"(?i)\bresets?\s+in\s+(?:(\d+)d\s*)?(?:(\d+)h\s*)?(?:(\d+)m)?";

pub const PANE_PERIOD_END: &str = r"(?i)\bperiod\s+ends?\b\s*(.+)$";

pub const LEFT_WORD: &str = r"(?i)\bleft\b";

pub const USED_WORD: &str = r"(?i)\bused\b";

/// A percentage that is explicitly qualified as remaining budget.
pub const LEFT_QUALIFIED_PERCENT: &str = r"(?i)\d\s*%\s*left\b";

/// A percentage that is explicitly qualified as consumed budget.
pub const USED_QUALIFIED_PERCENT: &str = r"(?i)\d\s*%\s*used\b";

pub const DAY_MONTH: &str = r"(?i)\b(\d{1,2})\s+([A-Za-z]{3})\b";

pub const MONTH_DAY: &str = r"(?i)\b([A-Za-z]{3})\s+(\d{1,2})\b";

/// Find the reset moment printed near a window's usage line.
///
/// * `lines` - Pane text split into lines.
/// * `keyword` - Regex identifying the window's own line.
/// * `stop_keywords` - Other windows' regexes; scanning stops at them so one
///   window never adopts another's reset.
/// * `now` - Epoch seconds the pane text was observed at.
/// * `max_seconds` - Window length, used to bound the bare-clock rollover
///   inference. Explicit dated descriptors ("period ends Jul 12") are trusted
///   as printed, since they carry their own date and can legitimately sit
///   further out than the nominal window length.
pub fn pane_window_reset(
    lines: &[&str],
    keyword: &Regex,
    stop_keywords: &[&Regex],
    now: f64,
    max_seconds: Option<i64>,
    last_match: bool,
    luna_reserve: bool,
) -> Option<i64> {
    let mut found = None;
    for (index, line) in lines.iter().enumerate() {
        if !keyword.is_match(line) {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.contains("gpt-reserve") || is_luna_reserve_line(line) != luna_reserve {
            continue;
        }
        let mut epoch = None;
        for offset in 0..3 {
            let probe = index + offset;
            if probe >= lines.len() {
                break;
            }
            if offset > 0 && stop_keywords.iter().any(|k| k.is_match(lines[probe])) {
                break;
            }
            epoch = pane_period_end_epoch(lines[probe], now)
                .or_else(|| pane_reset_duration_epoch(lines[probe], now))
                .or_else(|| pane_reset_epoch(lines[probe], now, max_seconds));
            if epoch.is_some() {
                break;
            }
        }
        found = epoch.or(found);
        if found.is_some() && !last_match {
            return found;
        }
    }
    found
}

/// Which direction a rendered percentage counts in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PanePolarity {
    /// `NN% used` — the number is consumed budget.
    Used,
    /// `NN% left` — the number is remaining budget and must be inverted.
    Left,
}

/// Read the polarity qualifier out of a stop-bounded region of pane lines.
///
/// Scans from `index` across at most [`PANE_QUALIFIER_LOOKAHEAD`] lines,
/// stopping early at another window's keyword so one window can never adopt
/// the qualifier printed for the next one.
///
/// Parameters: `lines` - the captured pane; `index` - the window's keyword
/// line; `stop_keywords` - the other windows' keywords.
///
/// Returns: the qualifier when the region states one, otherwise `None`.
pub fn pane_region_polarity(
    lines: &[&str],
    index: usize,
    stop_keywords: &[&Regex],
) -> Option<PanePolarity> {
    for offset in 0..PANE_QUALIFIER_LOOKAHEAD {
        let probe = index + offset;
        if probe >= lines.len() {
            break;
        }
        if offset > 0 && stop_keywords.iter().any(|k| k.is_match(lines[probe])) {
            break;
        }
        if re(LEFT_WORD).is_match(lines[probe]) {
            return Some(PanePolarity::Left);
        }
        if re(USED_WORD).is_match(lines[probe]) {
            return Some(PanePolarity::Used);
        }
    }
    None
}

/// Infer the polarity dialect the whole render uses.
///
/// A single Codex render is internally consistent: every window is printed
/// either as `used` or as `left`. When one window's own qualifier wrapped out
/// of reach, the dialect its siblings used is a far safer answer than assuming
/// `used`, which silently inverts a just-reset `100% left` into `100% used`.
///
/// Parameters: `text` - the full captured pane.
///
/// Returns: the dialect when the render is unambiguous, otherwise `None`.
pub fn pane_text_polarity(text: &str) -> Option<PanePolarity> {
    let has_left = re(LEFT_QUALIFIED_PERCENT).is_match(text);
    let has_used = re(USED_QUALIFIED_PERCENT).is_match(text);
    match (has_left, has_used) {
        (true, false) => Some(PanePolarity::Left),
        (false, true) => Some(PanePolarity::Used),
        _ => None,
    }
}

/// Extract one window's used-percentage from the captured pane.
///
/// Parameters: `lines` - the captured pane; `keyword` - the window's keyword;
/// `stop_keywords` - the other windows' keywords; `text_polarity` - the
/// dialect inferred from the whole render, used when this window's own
/// qualifier is out of reach.
///
/// Returns: the percentage as consumed budget, or `None` when the window is
/// absent or its polarity cannot be established.
pub fn pane_window_percent(
    lines: &[&str],
    keyword: &Regex,
    stop_keywords: &[&Regex],
    text_polarity: Option<PanePolarity>,
    last_match: bool,
    luna_reserve: bool,
) -> Option<f64> {
    let mut found = None;
    for (index, line) in lines.iter().enumerate() {
        if !keyword.is_match(line) {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.contains("gpt-reserve") || is_luna_reserve_line(line) != luna_reserve {
            continue;
        }
        let mut matched = re(PANE_PERCENT).captures(line);
        if matched.is_none() && index + 1 < lines.len() {
            matched = re(PANE_PERCENT).captures(lines[index + 1]);
        }
        let Some(caps) = matched else {
            continue;
        };
        let Ok(percent_val) = caps.get(1).unwrap().as_str().parse::<f64>() else {
            continue;
        };
        let Some(percent) = to_percent(&json!(percent_val)) else {
            continue;
        };
        let polarity = pane_region_polarity(lines, index, stop_keywords).or(text_polarity);
        found = Some(match polarity {
            Some(PanePolarity::Left) => 100.0 - percent,
            // No qualifier anywhere: the historical readings are bare `NN%`
            // percentages that have always meant consumed budget.
            Some(PanePolarity::Used) | None => percent,
        });
        if !last_match {
            return found;
        }
    }
    found
}

/// Extract a recognized plan from the latest Codex account line.
/// Parameters: text - captured status text.
/// Returns: the normalized plan when present, with Business shown as team.
pub fn codex_pane_plan(text: &str) -> Option<String> {
    print!("text={text}");
    let pattern = re(
        r"(?i)\baccount:\s*(?:[^\n()]*\()?\b(free|plus|pro|team|business|enterprise|edu)\b\)?\s*(?:│|$)",
    );
    let result = text
        .lines()
        .filter_map(|line| pattern.captures(line))
        .last()
        .map(|caps| match caps[1].to_ascii_lowercase().as_str() {
            "business" => "team".to_owned(),
            plan => plan.to_owned(),
        });
    print!("{result:?}");
    result
}
