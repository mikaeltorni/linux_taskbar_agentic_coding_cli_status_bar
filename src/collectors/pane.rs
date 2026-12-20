//! tmux pane fallback: parse rendered `/status` / `/usage` TUI text.
#![allow(unused_imports)]

mod keywords;
mod times;
mod windows;
mod parse;
#[cfg(test)]
mod tests;

pub use parse::{codex_status_send_failed, parse_pane};
use keywords::{PANE_QUALIFIER_LOOKAHEAD, WindowKeyword, compiled_keyword, compiled_regex, pane_window_keywords, re};
use times::{FIVE_HOUR_SECONDS, MONTH_SECONDS, RESET_HORIZON_SLACK_SECONDS, WEEK_SECONDS, is_luna_reserve_line, local_from_timestamp, month_number, pane_period_end_epoch, pane_reset_duration_epoch, pane_reset_epoch, reset_within_window};
use windows::{CODEX_RESETS_AVAILABLE, DAY_MONTH, LEFT_QUALIFIED_PERCENT, LEFT_WORD, MONTH_DAY, PANE_PERCENT, PANE_PERIOD_END, PANE_RESET, PANE_RESET_CLOCK, PANE_RESET_DATE, PANE_RESET_IN, PanePolarity, USED_QUALIFIED_PERCENT, USED_WORD, codex_pane_plan, pane_region_polarity, pane_text_polarity, pane_window_percent, pane_window_reset};

use std::sync::OnceLock;
use chrono::{Datelike, Duration, Local, TimeZone, Timelike};
use regex::Regex;
use serde_json::{json, Value};
use super::util::{now_epoch, to_percent};
use crate::logging;
use crate::snapshot::{snapshot, Window};
