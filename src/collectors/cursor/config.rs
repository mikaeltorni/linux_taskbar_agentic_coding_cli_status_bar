//! Cursor dashboard config path, session cookie, and request headers.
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

pub const CONFIG_FILE_NAME: &str = "cursor-spending.json";

pub const SOURCE: &str = "cursor_spending_page";

pub const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:148.0) Gecko/20100101 Firefox/148.0";

/// One extra included-usage field from the spending page (never on-demand).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IncludedField {
    pub label: String,
    pub text: String,
}

/// Included-usage parse result from a Cursor spending-page document.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpendingPage {
    pub plan: Option<String>,
    pub windows: Vec<Window>,
    pub usage_limit_reset: Option<i64>,
    pub included_fields: Vec<IncludedField>,
}

/// Percent-decode a cookie value copied from DevTools (often `user_…%3A%3A…`).
pub fn percent_decode_cookie(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[index + 1..index + 3]) {
                if let Ok(value) = u8::from_str_radix(hex, 16) {
                    out.push(value);
                    index += 3;
                    continue;
                }
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn cookie_header_value(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    let without_name = trimmed
        .split_once('=')
        .filter(|(name, _)| name.eq_ignore_ascii_case("WorkosCursorSessionToken"))
        .map(|(_, value)| value)
        .unwrap_or(trimmed);
    format!(
        "WorkosCursorSessionToken={}",
        percent_decode_cookie(without_name)
    )
}

pub fn is_cursor_spending_dashboard(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    (lower.contains("://cursor.com/") || lower.contains("://www.cursor.com/"))
        && (lower.contains("/dashboard/spending") || lower.contains("tab=spending"))
}

pub fn cursor_origin(url: &str) -> String {
    if url.to_ascii_lowercase().contains("://www.cursor.com") {
        "https://www.cursor.com".into()
    } else {
        "https://cursor.com".into()
    }
}

pub fn dashboard_headers(cookie: &str) -> Vec<(String, String)> {
    vec![
        ("User-Agent".into(), USER_AGENT.into()),
        ("Accept".into(), "application/json".into()),
        ("Origin".into(), "https://cursor.com".into()),
        ("Referer".into(), CURSOR_SPENDING_URL_DEFAULT.into()),
        ("Cookie".into(), cookie_header_value(cookie)),
        ("Content-Type".into(), "application/json".into()),
    ]
}

pub fn cursor_config_path(home: &Path) -> std::path::PathBuf {
    home.join(".config")
        .join("agentic-cli-status")
        .join(CONFIG_FILE_NAME)
}

pub fn cursor_cookie(home: &Path) -> Result<String, String> {
    if let Ok(cookie) = std::env::var("ACS_CRS_AUTH_COOKIE") {
        if !cookie.trim().is_empty() {
            return Ok(cookie);
        }
    }
    let path = cursor_config_path(home);
    let text = std::fs::read_to_string(&path).map_err(|_| {
        format!(
            "Cursor spending credentials unavailable ({})",
            path.display()
        )
    })?;
    let payload: Value = serde_json::from_str(&text)
        .map_err(|_| "Cursor spending credentials file is not valid JSON".to_string())?;
    payload
        .get("authCookie")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "Cursor spending authCookie is missing".into())
}

pub fn spending_url() -> String {
    std::env::var("ACS_CRS_SPENDING_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| CURSOR_SPENDING_URL_DEFAULT.to_string())
}

pub fn env_fetch_interval() -> Option<f64> {
    std::env::var("ACS_CRS_FETCH_INTERVAL_SECONDS")
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| *v > 0.0)
}
