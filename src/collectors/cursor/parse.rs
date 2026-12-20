//! Parsing Cursor spending-page HTML and dashboard JSON into usage pools.
#![allow(unused_imports)]
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;
use chrono::NaiveDate;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use super::super::util::{now_epoch, parse_iso_epoch, to_percent};
use crate::config::{CURSOR_FETCH_MIN_INTERVAL_SECONDS, CURSOR_SPENDING_URL_DEFAULT};
use crate::http::{HttpOpener, HttpRequest, UreqOpener};
use crate::logging;
use crate::snapshot::{carry_last_reading, snapshot, Window};
use super::*;

pub const USAGE_SUMMARY_PATH: &str = "/api/usage-summary";

pub const SAND_USAGE_PATH: &str = "/api/dashboard/get-sand-usage-status";

pub fn json_at<'a>(root: &'a Value, path: &[&str]) -> Option<&'a Value> {
    let mut current = root;
    for key in path {
        current = current.get(*key)?;
    }
    Some(current)
}

pub fn title_plan(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub fn ingest_named_percent(
    out: &mut SpendingPage,
    id: &'static str,
    used: f64,
    resets_at: Option<i64>,
) {
    if out.windows.iter().any(|w| w.label == id) {
        return;
    }
    out.windows.push(Window {
        label: id.into(),
        used_percent: used.clamp(0.0, 100.0),
        resets_at,
    });
}

/// Parse included pools from the spending dashboard JSON endpoints.
pub fn parse_dashboard_payloads(usage_summary: &str, sand_usage: &str, now: f64) -> SpendingPage {
    let mut page = SpendingPage::default();
    if let Ok(summary) = serde_json::from_str::<Value>(usage_summary) {
        walk_json(&summary, now, &mut page);
        let auto = json_at(&summary, &["individualUsage", "plan", "autoPercentUsed"])
            .or_else(|| json_at(&summary, &["planUsage", "autoPercentUsed"]))
            .or_else(|| summary.get("autoPercentUsed"))
            .and_then(percent_from_value);
        let api = json_at(&summary, &["individualUsage", "plan", "apiPercentUsed"])
            .or_else(|| json_at(&summary, &["planUsage", "apiPercentUsed"]))
            .or_else(|| summary.get("apiPercentUsed"))
            .and_then(percent_from_value);
        let monthly_reset = page.usage_limit_reset;
        if let Some(used) = auto {
            ingest_named_percent(&mut page, POOL_CURSOR_MODELS, used, monthly_reset);
        }
        if let Some(used) = api {
            ingest_named_percent(&mut page, POOL_OTHER_MODELS, used, monthly_reset);
        }
        if let Some(kind) = summary
            .get("membershipType")
            .and_then(Value::as_str)
            .or_else(|| json_at(&summary, &["planInfo", "planName"]).and_then(Value::as_str))
        {
            page.plan = Some(title_plan(kind));
        }
    }
    if let Ok(sand) = serde_json::from_str::<Value>(sand_usage) {
        walk_json(&sand, now, &mut page);
        if let Some(used) = sand.get("usagePercent").and_then(percent_from_value) {
            let grok_reset = sand
                .get("currentPeriodEnd")
                .and_then(epoch_from_value)
                .or_else(|| {
                    sand.get("currentPeriodStart")
                        .and_then(epoch_from_value)
                        .map(|start| start + 7 * 24 * 60 * 60)
                });
            ingest_named_percent(&mut page, POOL_GROK_BOT, used, grok_reset);
        }
        if page.plan.is_none() {
            if let Some(name) = sand.get("cursorPlanName").and_then(Value::as_str) {
                page.plan = Some(name.to_string());
            }
        }
    }
    apply_monthly_reset(&mut page);
    page
}

pub fn is_on_demand_key(key: &str) -> bool {
    let n: String = key
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    n.contains("ondemand")
        || n.contains("spendlimit")
        || n.contains("payasyougo")
        || n.contains("usagebased")
}

pub fn normalize_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

pub fn pool_id(name: &str) -> Option<&'static str> {
    let n = normalize_name(name);
    if n.contains("cursormodel") {
        Some(POOL_CURSOR_MODELS)
    } else if n.contains("othermodel") {
        Some(POOL_OTHER_MODELS)
    } else if n.contains("grokbot") {
        Some(POOL_GROK_BOT)
    } else {
        None
    }
}

pub fn is_reset_key(key: &str) -> bool {
    let n = normalize_name(key);
    n.contains("usagelimitreset") || n == "billingcycleend" || n == "resetdate" || n == "resetsat"
}

pub fn epoch_from_value(value: &Value) -> Option<i64> {
    if let Some(n) = value
        .as_i64()
        .or_else(|| value.as_u64().map(|u| u as i64))
        .or_else(|| value.as_f64().map(|f| f as i64))
    {
        return Some(if n.abs() > 10_000_000_000 {
            n / 1000
        } else {
            n
        });
    }
    value.as_str().and_then(epoch_from_str)
}

pub fn epoch_from_str(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if let Ok(n) = trimmed.parse::<i64>() {
        return Some(if n.abs() > 10_000_000_000 {
            n / 1000
        } else {
            n
        });
    }
    parse_iso_epoch(trimmed).or_else(|| parse_human_date(trimmed))
}

pub fn parse_human_date(raw: &str) -> Option<i64> {
    let trimmed = raw.trim().trim_end_matches('.');
    const FMTS: &[&str] = &[
        "%Y-%m-%d",
        "%b %d, %Y",
        "%B %d, %Y",
        "%d %b %Y",
        "%d %B %Y",
        "%b %d %Y",
        "%B %d %Y",
    ];
    for fmt in FMTS {
        if let Ok(date) = NaiveDate::parse_from_str(trimmed, fmt) {
            return date
                .and_hms_opt(0, 0, 0)
                .map(|naive| naive.and_utc().timestamp());
        }
    }
    None
}

pub fn percent_from_value(value: &Value) -> Option<f64> {
    to_percent(value).or_else(|| {
        value
            .as_str()
            .and_then(parse_percent_str)
            .map(|n| n.clamp(0.0, 100.0))
    })
}

pub fn parse_percent_str(raw: &str) -> Option<f64> {
    let trimmed = raw.trim().trim_end_matches('%').trim();
    trimmed.parse::<f64>().ok()
}

pub fn percent_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(\d+(?:\.\d+)?)\s*%").unwrap())
}

pub fn script_json_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?is)<script[^>]*>(.*?)</script>"#).unwrap())
}

pub fn remaining_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(\$[\d,.]+)\s+remaining(?:\s+of\s+(\$[\d,.]+))?").unwrap())
}

pub fn included_region(html: &str) -> &str {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("included usage").unwrap_or(0);
    let rest = &html[start..];
    let rest_lower = rest.to_ascii_lowercase();
    let cut = [
        "on-demand usage",
        "on demand usage",
        "ondemand usage",
        "spend limit",
        "pay-as-you-go",
        "pay as you go",
    ]
    .iter()
    .filter_map(|marker| rest_lower.find(marker))
    .min()
    .unwrap_or(rest.len());
    &rest[..cut]
}

pub fn field_text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

pub fn push_field(out: &mut SpendingPage, label: &str, text: String) {
    if text.trim().is_empty() {
        return;
    }
    if is_on_demand_key(label) || is_on_demand_key(&text) {
        return;
    }
    if out
        .included_fields
        .iter()
        .any(|f| f.label == label && f.text == text)
    {
        return;
    }
    out.included_fields.push(IncludedField {
        label: label.to_string(),
        text,
    });
}

pub fn cents_to_dollars(cents: f64) -> String {
    format!("${:.2}", cents / 100.0)
}

pub fn ingest_pool(id: &'static str, value: &Value, now: f64, out: &mut SpendingPage) {
    let used = percent_from_value(value)
        .or_else(|| {
            value
                .get("usedPercent")
                .or_else(|| value.get("used_percent"))
                .or_else(|| value.get("percentUsed"))
                .or_else(|| value.get("percent_used"))
                .and_then(percent_from_value)
        })
        .or_else(|| {
            value
                .get("usagePercent")
                .or_else(|| value.get("usage_percent"))
                .and_then(percent_from_value)
        });
    let mut resets_at = value
        .get("resetsAt")
        .or_else(|| value.get("resets_at"))
        .or_else(|| value.get("resetAt"))
        .or_else(|| value.get("resetDate"))
        .and_then(epoch_from_value);
    if resets_at.is_none() {
        if let Some(reset_in) = value
            .get("resetInSec")
            .or_else(|| value.get("reset_in_sec"))
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
        {
            resets_at = Some(now as i64 + reset_in);
        }
    }
    if let Some(used_percent) = used {
        if !out.windows.iter().any(|w| w.label == id) {
            out.windows.push(Window {
                label: id.into(),
                used_percent,
                resets_at,
            });
        }
    }
    if let Some(obj) = value.as_object() {
        for (key, child) in obj {
            if is_on_demand_key(key) {
                continue;
            }
            let n = normalize_name(key);
            if n.contains("remainingcents") {
                if let Some(cents) = child.as_f64().or_else(|| child.as_i64().map(|i| i as f64)) {
                    push_field(out, &format!("{id} remaining"), cents_to_dollars(cents));
                }
            } else if n.contains("limitcents") {
                if let Some(cents) = child.as_f64().or_else(|| child.as_i64().map(|i| i as f64)) {
                    push_field(out, &format!("{id} limit"), cents_to_dollars(cents));
                }
            } else if n == "cadence" || n == "period" {
                if let Some(text) = field_text(child) {
                    push_field(out, &format!("{id} cadence"), text);
                }
            } else if n == "remaining" || n == "limit" {
                if let Some(text) = field_text(child) {
                    push_field(out, &format!("{id} {key}"), text);
                }
            }
        }
    }
}

pub fn walk_json(value: &Value, now: f64, out: &mut SpendingPage) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if is_on_demand_key(key) {
                    continue;
                }
                if let Some(id) = pool_id(key) {
                    ingest_pool(id, child, now, out);
                }
                if is_reset_key(key) {
                    if let Some(epoch) = epoch_from_value(child) {
                        out.usage_limit_reset = Some(epoch);
                    }
                }
                let n = normalize_name(key);
                if matches!(n.as_str(), "plan" | "planname" | "membershiptype")
                    && out.plan.is_none()
                {
                    if let Some(text) = field_text(child) {
                        out.plan = Some(text);
                    }
                }
                walk_json(child, now, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                walk_json(item, now, out);
            }
        }
        _ => {}
    }
}

pub fn parse_json_blobs(html: &str, now: f64, out: &mut SpendingPage) {
    for caps in script_json_re().captures_iter(html) {
        let body = caps.get(1).map(|m| m.as_str().trim()).unwrap_or("");
        if body.is_empty() {
            continue;
        }
        if let Ok(value) = serde_json::from_str::<Value>(body) {
            walk_json(&value, now, out);
        }
    }
}

pub fn parse_html_pools(html: &str, now: f64, out: &mut SpendingPage) {
    let region = included_region(html);
    let region_lower = region.to_ascii_lowercase();
    let headings = [
        ("cursor models", POOL_CURSOR_MODELS),
        ("other models", POOL_OTHER_MODELS),
        ("grok bot", POOL_GROK_BOT),
    ];
    for (heading, id) in headings {
        if out.windows.iter().any(|w| w.label == id) {
            continue;
        }
        let Some(pos) = region_lower.find(heading) else {
            continue;
        };
        let slice = &region[pos..region.len().min(pos + 800)];
        let Some(caps) = percent_re().captures(slice) else {
            continue;
        };
        let Some(used) = parse_percent_str(&caps[1]) else {
            continue;
        };
        out.windows.push(Window {
            label: id.into(),
            used_percent: used.clamp(0.0, 100.0),
            resets_at: None,
        });
        if let Some(remain) = remaining_re().captures(slice) {
            let mut text = remain[1].to_string();
            if let Some(limit) = remain.get(2) {
                text = format!("{} of {}", &remain[1], limit.as_str());
            }
            push_field(out, &format!("{id} remaining"), text);
        }
        let _ = now;
    }
    if out.usage_limit_reset.is_none() {
        if let Some(idx) = region_lower.find("usage limit reset") {
            let after = region[idx + "usage limit reset".len()..]
                .chars()
                .take(48)
                .collect::<String>();
            let cleaned = after
                .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | ',' | '-'))
                .collect::<String>();
            out.usage_limit_reset = epoch_from_str(cleaned.trim());
        }
    }
    if out.plan.is_none() {
        if let Some(caps) = Regex::new(r"(?i)\bplan\s+([A-Za-z][A-Za-z0-9 +]+)")
            .ok()
            .and_then(|re| re.captures(region))
        {
            let name = caps[1].trim();
            if !name.is_empty() && !normalize_name(name).contains("ondemand") {
                out.plan = Some(name.to_string());
            }
        }
    }
}

pub fn apply_monthly_reset(page: &mut SpendingPage) {
    let Some(reset) = page.usage_limit_reset else {
        return;
    };
    for window in &mut page.windows {
        if window.label == POOL_GROK_BOT {
            continue;
        }
        if window.resets_at.is_none() {
            window.resets_at = Some(reset);
        }
    }
}

/// Parse included-usage windows from a Cursor spending-page HTML/payload.
///
/// On-demand, spend-limit, and pay-as-you-go fields are ignored. This is the
/// same function the poller uses after a successful HTTP GET.
pub fn parse_spending_page(html: &str, now: f64) -> SpendingPage {
    let mut page = SpendingPage::default();
    parse_json_blobs(html, now, &mut page);
    parse_html_pools(html, now, &mut page);
    apply_monthly_reset(&mut page);
    page
}
