//! Keyword tables and compiled regexes for window/limit detection.
#![allow(unused_imports)]
use std::sync::OnceLock;
use chrono::{Datelike, Duration, Local, TimeZone, Timelike};
use regex::Regex;
use serde_json::{json, Value};
use super::super::util::{now_epoch, to_percent};
use crate::logging;
use crate::snapshot::{snapshot, Window};
use super::*;

pub struct WindowKeyword {
    pub label: &'static str,
    pub pattern: &'static str,
    /// How long the window itself lasts, in seconds, when that is known.
    ///
    /// A reset can never be further away than one full window, so this bounds
    /// what a parsed reset moment is allowed to claim. `None` means the window
    /// length is unknown and no bound is applied.
    pub max_seconds: Option<i64>,
}

pub fn pane_window_keywords(cli_id: &str) -> &'static [WindowKeyword] {
    match cli_id {
        "codex" => &[
            WindowKeyword {
                label: "5h",
                pattern: r"(?i)5h(?:our)?\s+limit",
                max_seconds: FIVE_HOUR_SECONDS,
            },
            WindowKeyword {
                label: "week",
                pattern: r"(?i)week(?:ly)?\s+limit",
                max_seconds: WEEK_SECONDS,
            },
            WindowKeyword {
                label: "luna_reserve",
                pattern: r"(?i)luna\s+reserve\s+weekly\s+limit",
                max_seconds: WEEK_SECONDS,
            },
            WindowKeyword {
                label: "month",
                pattern: r"(?i)month(?:ly)?\s+limit",
                max_seconds: MONTH_SECONDS,
            },
        ],
        "claude_code" => &[
            WindowKeyword {
                label: "5h",
                pattern: r"(?i)current\s+session|5-?h(?:our)?\s+limit",
                max_seconds: FIVE_HOUR_SECONDS,
            },
            WindowKeyword {
                label: "week",
                pattern: r"(?i)current\s+week|week(?:ly)?\s+limit",
                max_seconds: WEEK_SECONDS,
            },
            WindowKeyword {
                label: "fable",
                pattern: r"(?i)(?:current\s+week[^\n]*\b)?fable(?:\s+only)?",
                max_seconds: WEEK_SECONDS,
            },
        ],
        "grok" => &[WindowKeyword {
            label: "week",
            pattern: r"(?i)week(?:ly)?\s+limit|credits?|usage",
            max_seconds: WEEK_SECONDS,
        }],
        "opencode_go" => &[
            WindowKeyword {
                label: "rolling",
                pattern: r"(?i)\brolling\b",
                max_seconds: None,
            },
            WindowKeyword {
                label: "week",
                pattern: r"(?i)\bweekly\b",
                max_seconds: WEEK_SECONDS,
            },
            WindowKeyword {
                label: "month",
                pattern: r"(?i)\bmonthly\b",
                max_seconds: MONTH_SECONDS,
            },
        ],
        _ => &[],
    }
}

pub fn re(pattern: &'static str) -> &'static Regex {
    compiled_regex(pattern)
}

pub fn compiled_regex(pattern: &'static str) -> &'static Regex {
    static MAP: OnceLock<
        std::sync::Mutex<std::collections::HashMap<&'static str, &'static Regex>>,
    > = OnceLock::new();
    let map = MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.get(pattern) {
        return existing;
    }
    let compiled = Box::leak(Box::new(Regex::new(pattern).expect("static regex")));
    guard.insert(pattern, compiled);
    compiled
}

pub fn compiled_keyword(pattern: &'static str) -> &'static Regex {
    compiled_regex(pattern)
}

/// How many lines after a window's keyword line may still carry its qualifier.
///
/// The Codex TUI wraps `NN% left (resets …)` onto following lines in a narrow
/// pane, so the `used`/`left` word that decides the reading's polarity is not
/// always on the line holding the number.
pub const PANE_QUALIFIER_LOOKAHEAD: usize = 3;
