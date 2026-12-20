//! Public collect entrypoint and HTML/dashboard fetching.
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

pub fn attach_extras(mut snap: Value, page: &SpendingPage) -> Value {
    snap["usage_limit_reset"] = match page.usage_limit_reset {
        Some(epoch) => json!(epoch),
        None => Value::Null,
    };
    snap["included_fields"] = json!(page.included_fields);
    snap
}

pub fn copy_cursor_extras(mut snap: Value, last: Option<&Value>) -> Value {
    let empty_fields = snap
        .get("included_fields")
        .and_then(Value::as_array)
        .map(|a| a.is_empty())
        .unwrap_or(true);
    if empty_fields {
        if let Some(fields) = last.and_then(|v| v.get("included_fields")) {
            if fields.as_array().map(|a| !a.is_empty()).unwrap_or(false) {
                snap["included_fields"] = fields.clone();
            }
        }
    }
    if snap
        .get("usage_limit_reset")
        .map(|v| v.is_null())
        .unwrap_or(true)
    {
        if let Some(reset) = last.and_then(|v| v.get("usage_limit_reset")) {
            if !reset.is_null() {
                snap["usage_limit_reset"] = reset.clone();
            }
        }
    }
    snap
}

/// Collect Cursor included usage from the spending page.
pub fn collect_cursor(
    home: &Path,
    last_result: Option<&Value>,
    now: Option<f64>,
    min_interval: Option<f64>,
    opener: Option<&dyn HttpOpener>,
) -> Value {
    let now = now.unwrap_or_else(now_epoch);
    let min_interval = env_fetch_interval()
        .or(min_interval)
        .unwrap_or(CURSOR_FETCH_MIN_INTERVAL_SECONDS as f64);
    if let Some(last) = last_result {
        if let Some(checked) = last.get("checked_at").and_then(Value::as_f64) {
            if now - checked < min_interval {
                logging::debug(format!(
                    "cursor spending scrape throttled ({min_interval}s floor)"
                ));
                return last.clone();
            }
        }
    }
    let cookie = match cursor_cookie(home) {
        Ok(cookie) => cookie,
        Err(error) => {
            logging::warn(error.clone());
            return cursor_error_snapshot(error, now, last_result);
        }
    };
    let url = spending_url();
    let default_opener = UreqOpener;
    let opener: &dyn HttpOpener = opener.unwrap_or(&default_opener);
    let page = match fetch_page(opener, &cookie, &url, now) {
        Ok(page) => page,
        Err(error) => return cursor_error_snapshot(error, now, last_result),
    };
    if page.windows.is_empty() {
        logging::warn("cursor spending page had no included-usage windows");
        let mut snap = snapshot(
            SOURCE,
            None,
            page.plan.clone().map(Value::from),
            Vec::new(),
            Some("no included-usage windows in page response".into()),
        );
        snap["checked_at"] = json!(now);
        let snap = attach_extras(snap, &page);
        copy_cursor_extras(carry_last_reading(snap, last_result), last_result)
    } else {
        logging::info(format!(
            "cursor spending scrape parsed {} included windows",
            page.windows.len()
        ));
        let mut snap = snapshot(
            SOURCE,
            Some(now),
            page.plan.clone().map(Value::from),
            page.windows.clone(),
            None,
        );
        snap["checked_at"] = json!(now);
        attach_extras(snap, &page)
    }
}

/// Build an error snapshot carried over the last reading.
///
/// Parameters: error - error message; now - current time; last_result - previous
///   snapshot.
/// Returns: the published snapshot with extras copied.
fn cursor_error_snapshot(error: String, now: f64, last_result: Option<&Value>) -> Value {
    let mut snap = snapshot(SOURCE, None, None, Vec::new(), Some(error));
    snap["checked_at"] = json!(now);
    copy_cursor_extras(carry_last_reading(snap, last_result), last_result)
}

/// Fetch the spending page via dashboard endpoints or HTML scraping.
///
/// Parameters: opener - HTTP opener; cookie - session cookie; url - spending
///   URL; now - current time.
/// Returns: the parsed page, or the error message.
fn fetch_page(
    opener: &dyn HttpOpener,
    cookie: &str,
    url: &str,
    now: f64,
) -> Result<SpendingPage, String> {
    if is_cursor_spending_dashboard(url) {
        logging::info(format!(
            "cursor spending scrape via dashboard usage endpoints (skipping {url} bootstrap redirect loop)"
        ));
        match fetch_dashboard_included(opener, cookie, url, now) {
            Ok(page) => Ok(page),
            Err(error) => {
                logging::error(format!("cursor spending dashboard failed: {error}"));
                Err(error)
            }
        }
    } else {
        logging::info(format!("cursor spending scrape {url}"));
        match fetch_html_included(opener, cookie, url, now) {
            Ok(page) => Ok(page),
            Err(error) => {
                logging::error(format!("cursor spending page failed: {error}"));
                Err(error)
            }
        }
    }
}


pub fn fetch_html_included(
    opener: &dyn HttpOpener,
    cookie: &str,
    url: &str,
    now: f64,
) -> Result<SpendingPage, String> {
    let request = HttpRequest {
        url: url.into(),
        method: "GET".into(),
        headers: vec![
            ("User-Agent".into(), USER_AGENT.into()),
            (
                "Accept".into(),
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8".into(),
            ),
            ("Cookie".into(), cookie_header_value(cookie)),
        ],
        body: None,
        timeout: Duration::from_secs(20),
    };
    match opener.open(&request) {
        Ok(response) => Ok(parse_spending_page(&response.text(), now)),
        Err(exc) => Err(if let Some(status) = exc.status {
            format!("HTTP {status}")
        } else {
            exc.to_string()
        }),
    }
}

pub fn fetch_dashboard_included(
    opener: &dyn HttpOpener,
    cookie: &str,
    spending_url: &str,
    now: f64,
) -> Result<SpendingPage, String> {
    let origin = cursor_origin(spending_url);
    let headers = dashboard_headers(cookie);
    let summary_req = HttpRequest {
        url: format!("{origin}{USAGE_SUMMARY_PATH}"),
        method: "GET".into(),
        headers: headers.clone(),
        body: None,
        timeout: Duration::from_secs(20),
    };
    let sand_req = HttpRequest {
        url: format!("{origin}{SAND_USAGE_PATH}"),
        method: "POST".into(),
        headers,
        body: Some(b"{}".to_vec()),
        timeout: Duration::from_secs(20),
    };
    let summary = opener.open(&summary_req).map_err(|exc| {
        if let Some(status) = exc.status {
            format!("usage-summary HTTP {status}")
        } else {
            format!("usage-summary: {exc}")
        }
    })?;
    let sand = opener.open(&sand_req).map_err(|exc| {
        if let Some(status) = exc.status {
            format!("sand-usage HTTP {status}")
        } else {
            format!("sand-usage: {exc}")
        }
    })?;
    Ok(parse_dashboard_payloads(&summary.text(), &sand.text(), now))
}
