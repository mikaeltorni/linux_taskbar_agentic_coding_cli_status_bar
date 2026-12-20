//! Per-site response parsers (whenreset, monitor, polymarket) and HTTP fetch.
#![allow(unused_imports)]
use std::time::Duration;
use serde_json::{json, Map, Value};
use crate::collectors::util::now_epoch;
use crate::http::{HttpOpener, HttpRequest, UreqOpener};
use super::*;

/// Per-request timeout. Forecast pages are cached upstream and small, apart
/// from the monitor's full HTML page, which still lands well inside this.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// Honest, identifying User-Agent so operators can see (and contact) us.
pub const USER_AGENT: &str = concat!(
    "agentic-cli-status/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/mikaeltorni/linux_taskbar_agentic_coding_cli_status_bar)"
);

/// Read the newest announced event from WhenReset's public Codex RSS feed.
/// A bonus reset is a banked credit; it does not refill usage immediately.
pub fn parse_whenreset_feed(body: &str) -> Result<SiteForecast, String> {
    let item = body
        .split("<item>")
        .nth(1)
        .and_then(|part| part.split("</item>").next())
        .ok_or_else(|| "WhenReset feed published no Codex event".to_string())?;
    let title = item
        .split("<title>")
        .nth(1)
        .and_then(|part| part.split("</title>").next())
        .ok_or_else(|| "WhenReset event has no title".to_string())?;
    let kind = if title.contains("Bonus reset") {
        "banked reset"
    } else if title.contains("Usage reset") {
        "direct reset"
    } else {
        return Err("WhenReset event has an unknown reset type".into());
    };
    let date = item
        .split("<pubDate>")
        .nth(1)
        .and_then(|part| part.split("</pubDate>").next())
        .and_then(|date| chrono::DateTime::parse_from_rfc2822(date).ok())
        .ok_or_else(|| "WhenReset event has no valid publication time".to_string())?;
    Ok(SiteForecast {
        detail: Some(format!(
            "latest {kind} · {} UTC",
            event_time(date.timestamp())?
        )),
        observed_at: Some(date.timestamp() as f64),
        ..SiteForecast::default()
    })
}

/// Read one `data-testid`-tagged probability ring out of the monitor's HTML.
///
/// The rings carry the value twice — as `data-target-value` on the element and
/// inside the `aria-label` — so the second form is a fallback if the markup's
/// attribute order changes.
pub fn monitor_ring_percent(body: &str, horizon: &str, hours: &str) -> Option<f64> {
    let by_attribute = format!(
        r#"data-testid="probability-ring-{horizon}"[^>]*?data-target-value="([0-9]+(?:\.[0-9]+)?)""#
    );
    let by_label = format!(r#"within {hours} hours:\s*([0-9]+(?:\.[0-9]+)?)%"#);
    for pattern in [by_attribute, by_label] {
        let Ok(regex) = regex::Regex::new(&pattern) else {
            continue;
        };
        if let Some(captures) = regex.captures(body) {
            if let Some(percent) = captures
                .get(1)
                .and_then(|m| m.as_str().parse::<f64>().ok())
                .and_then(|v| clamp_percent(Some(v)))
            {
                return Some(percent);
            }
        }
    }
    None
}

/// Parse `codexreset.org`'s rendered monitor page.
pub fn parse_codex_reset_monitor(body: &str) -> Result<SiteForecast, String> {
    let mut predictions = Vec::new();
    for (horizon, hours) in [("24h", "24"), ("48h", "48")] {
        if let Some(percent) = monitor_ring_percent(body, horizon, hours) {
            predictions.push(Prediction {
                label: horizon.to_string(),
                percent,
                volume_usd: None,
                end_at: None,
            });
        }
    }
    if predictions.is_empty() {
        return Err("monitor page published no probability ring".into());
    }

    // The page states its own backtested hit rate; surface it as provenance.
    let detail = regex::Regex::new(r#"data-testid="prediction-hit-rate"[^>]*>([^<]{1,60})<"#)
        .ok()
        .and_then(|regex| regex.captures(body))
        .and_then(|captures| captures.get(1))
        .map(|m| m.as_str().trim().to_string())
        .filter(|text| !text.is_empty());

    Ok(SiteForecast {
        predictions,
        url: None,
        detail,
        observed_at: None,
        commitment: None,
    })
}

/// Fetch one site's endpoint and parse it.
pub fn fetch_site(
    endpoint: &str,
    parse: fn(&str) -> Result<SiteForecast, String>,
    opener: Option<&dyn HttpOpener>,
) -> Result<SiteForecast, String> {
    let request = HttpRequest {
        url: endpoint.to_string(),
        method: "GET".into(),
        headers: vec![
            (
                "Accept".into(),
                "application/json, text/html;q=0.9, application/rss+xml;q=0.8".into(),
            ),
            ("Accept-Encoding".into(), "gzip".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        body: None,
        timeout: REQUEST_TIMEOUT,
    };
    let default_opener = UreqOpener;
    let opener: &dyn HttpOpener = opener.unwrap_or(&default_opener);
    let response = opener.open(&request).map_err(|exc| exc.to_string())?;
    parse(&response.text())
}

/// Decode a Gamma binary-market field, which may be a JSON array or an encoded one.
/// Parameters: market - public market object; key - array field name.
/// Returns: the decoded string array, or an empty array for malformed data.
pub fn gamma_strings(market: &Value, key: &str) -> Vec<String> {
    println!("market={market:?}, key={key}");
    let value = market.get(key);
    let result = value.and_then(Value::as_str)
        .and_then(|raw| serde_json::from_str::<Vec<String>>(raw).ok())
        .or_else(|| value.cloned().and_then(|value| serde_json::from_value(value).ok()))
        .unwrap_or_default();
    println!("{result:?}");
    result
}

/// Parse a live Codex reset event returned by Polymarket public search.
/// Parameters: body - JSON search response from Gamma.
/// Returns: active dated market prices or an explicit no-open-market result.
pub fn parse_polymarket_search(body: &str) -> Result<SiteForecast, String> {
    println!("body={body}");
    let data: Value = serde_json::from_str(body).map_err(|e| format!("invalid Gamma JSON ({e})"))?;
    let events = data.get("events").and_then(Value::as_array);
    if events.is_none() && data.pointer("/pagination/totalResults").and_then(Value::as_u64) != Some(0) {
        return Err("Gamma search has no events array".into());
    }
    let event = events.into_iter().flatten().find(|event| {
        let slug = event.get("slug").and_then(Value::as_str).unwrap_or("");
        event.get("active").and_then(Value::as_bool) == Some(true)
            && event.get("closed").and_then(Value::as_bool) == Some(false)
            && (slug.starts_with("how-many-codex-resets-week-of-") || slug.starts_with("openai-resets-codex-weekly-limit-"))
            && slug.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
    });
    let mut result = SiteForecast { detail: Some("no open market".into()), ..SiteForecast::default() };
    if let Some(event) = event {
        let slug = event["slug"].as_str().unwrap_or("");
        result.url = Some(format!("https://polymarket.com/event/{slug}"));
        let weekly = slug.starts_with("how-many-codex-resets-week-of-");
        for market in event.get("markets").and_then(Value::as_array).into_iter().flatten() {
            if market.get("active").and_then(Value::as_bool) != Some(true) || market.get("closed").and_then(Value::as_bool) != Some(false) { continue; }
            let Some(label) = market.get("groupItemTitle").and_then(Value::as_str) else { continue; };
            if weekly && (label.is_empty() || !label.chars().all(|ch| ch.is_ascii_digit() || ch == '+')) { continue; }
            let Some(end_at) = market.get("endDate").and_then(Value::as_str).and_then(|date| chrono::DateTime::parse_from_rfc3339(date).ok()).map(|date| date.timestamp() as f64) else { continue; };
            let outcomes = gamma_strings(market, "outcomes");
            let prices = gamma_strings(market, "outcomePrices");
            let Some(price) = outcomes.iter().position(|value| value.eq_ignore_ascii_case("yes"))
                .and_then(|index| prices.get(index)).and_then(|price| price.parse::<f64>().ok())
                .filter(|price| price.is_finite() && (0.0..=1.0).contains(price)) else { continue; };
            result.predictions.push(Prediction { label: label.to_string(), percent: price * 100.0, volume_usd: None, end_at: Some(end_at) });
        }
        if !result.predictions.is_empty() {
            result.detail = Some(if weekly { "weekly-count markets · Yes price" } else { "daily markets · Yes price" }.into());
        }
    }
    println!("{result:?}");
    Ok(result)
}

/// Whether a dated prediction is still inside its vote window at `now`.
///
/// An optional cached validity deadline is compared with the collector clock.
/// Parameters: prediction - cached prediction; now - current epoch.
/// Returns: whether the optional validity deadline has not passed.
pub fn vote_window_open(prediction: &Prediction, now: f64) -> bool {
    println!("prediction={prediction:?}, now={now}");
    let result = match prediction.end_at {
        Some(end_at) => now < end_at,
        None => true,
    };
    println!("{result}");
    result
}

/// Predictions still valid at `now`. Dated rows keep the two
/// earliest remaining windows; undated 24h/48h rows are unchanged.
/// Parameters: predictions - cached forecast values; now - current epoch.
/// Returns: the still-valid predictions.
pub fn visible_predictions(predictions: &[Prediction], now: f64) -> Vec<Prediction> {
    println!("predictions={predictions:?}, now={now}");
    let mut open: Vec<Prediction> = predictions
        .iter()
        .filter(|prediction| vote_window_open(prediction, now))
        .cloned()
        .collect();
    if open.iter().any(|prediction| prediction.end_at.is_some())
        && !open.iter().all(|prediction| prediction.label.chars().all(|ch| ch.is_ascii_digit() || ch == '+')) {
        open.sort_by(|left, right| {
            left.end_at
                .unwrap_or(f64::INFINITY)
                .partial_cmp(&right.end_at.unwrap_or(f64::INFINITY))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        open.truncate(2);
    }
    println!("{open:?}");
    open
}
