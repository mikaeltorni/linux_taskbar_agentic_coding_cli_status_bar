//! Public pane parser entrypoints.
#![allow(unused_imports)]
use std::sync::OnceLock;
use chrono::{Datelike, Duration, Local, TimeZone, Timelike};
use regex::Regex;
use serde_json::{json, Value};
use super::super::util::{now_epoch, to_percent};
use crate::logging;
use crate::snapshot::{snapshot, Window};
use super::*;

/// Parse captured tmux pane text into the shared snapshot shape.
/// Parameters: cli_id - provider; text - captured pane; now - observation time.
/// Returns: the parsed snapshot.
pub fn parse_pane(cli_id: &str, text: &str, now: Option<f64>) -> Value {
    print!("cli_id={cli_id}, text={text}, now={now:?}");
    let lines: Vec<&str> = text.lines().collect();
    let now = now.unwrap_or_else(now_epoch);
    let keywords = pane_window_keywords(cli_id);
    let compiled: Vec<&Regex> = keywords
        .iter()
        .map(|k| compiled_keyword(k.pattern))
        .collect();
    let text_polarity = pane_text_polarity(text);
    let last_match = cli_id == "codex";
    let mut windows = Vec::new();
    for (idx, spec) in keywords.iter().enumerate() {
        let keyword = compiled[idx];
        let others: Vec<&Regex> = compiled
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != idx)
            .map(|(_, r)| *r)
            .collect();
        let Some(percent) = pane_window_percent(
            &lines,
            keyword,
            &others,
            text_polarity,
            last_match,
            spec.label == "luna_reserve",
        ) else {
            continue;
        };
        windows.push(Window {
            label: spec.label.into(),
            used_percent: percent,
            resets_at: pane_window_reset(
                &lines,
                keyword,
                &others,
                now,
                spec.max_seconds,
                last_match,
                spec.label == "luna_reserve",
            ),
        });
    }
    let error = if windows.is_empty() {
        Some("no usage percentages found in pane".into())
    } else {
        None
    };
    let observed = if windows.is_empty() { None } else { Some(now) };
    let mut snap = snapshot("tmux_pane", observed, None, windows, error);
    if cli_id == "codex" {
        if let Some(plan) = codex_pane_plan(text) {
            snap["plan"] = json!(plan);
        }
        if let Some(caps) = re(CODEX_RESETS_AVAILABLE).captures_iter(text).last() {
            // The disabled redeem entry spells zero as "No ... available".
            let raw = caps.get(1).unwrap().as_str();
            if let Ok(count) = if raw.eq_ignore_ascii_case("no") {
                Ok(0)
            } else {
                raw.parse::<i64>()
            } {
                snap["resets_available"] = json!(count);
            }
        }
    }
    print!("{snap}");
    snap
}

/// Return whether a Codex pane capture failed to run `/status`.
///
/// Pasting `/usage` can leave the composer on `/usage`, so the follow-up
/// `/status` becomes `/usagestatus`. Leftover `/status` boxes in that capture
/// must not replace a newer headless reading (for example after a usage-limit
/// reset).
pub fn codex_status_send_failed(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let prompt = ["› /", "> /", "❯ /"]
        .iter()
        .filter_map(|marker| lower.rfind(marker))
        .max();
    let Some(at) = prompt else {
        return lower.contains("unrecognized command '/usagestatus'");
    };
    let line = lower[at..].lines().next().unwrap_or("");
    line.contains("/usagestatus")
}
