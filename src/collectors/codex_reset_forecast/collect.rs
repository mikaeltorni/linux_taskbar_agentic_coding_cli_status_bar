//! Public collect entrypoint for Codex reset forecasts.
#![allow(unused_imports)]
use std::time::Duration;
use serde_json::{json, Map, Value};
use crate::collectors::util::now_epoch;
use crate::http::{HttpOpener, HttpRequest, UreqOpener};
use super::*;

/// Shared fetch cadence floor when the config does not override it.
pub const FORECAST_FETCH_MIN_INTERVAL_SECONDS: f64 = 30.0;

/// Collect Codex reset forecasts from every enabled site.
///
/// Each site self-throttles against its own `checked_at` in `last_result`, so
/// this is safe to call on every poll tick: between fetches it republishes the
/// carried values unchanged, which is what keeps the bar updating at the bar's
/// tick rate rather than at the fetch cadence.
///
/// Parameters: last_result - previous forecast snapshot; now - optional epoch;
/// min_interval - fetch cadence; horizon - selected forecast horizon;
/// site_config - source toggles; opener - optional HTTP transport.
/// Returns: the retained-source forecast snapshot.
///
/// - `last_result` — the previous `codex_reset_forecast` snapshot, if any.
/// - `now` — epoch seconds override (tests pass a fixed clock).
/// - `min_interval` — configured fetch cadence; raised per site to that site's
///   own `min_interval_seconds` floor.
/// - `horizon` — which published horizon `consensus_percent` uses. Both 24h
///   and 48h medians are always published alongside it.
/// - `site_config` — the `sites` object of per-site enable toggles.
/// - `opener` — HTTP seam; production passes `None` for [`UreqOpener`].
pub fn collect_codex_reset_forecast(
    last_result: Option<&Value>,
    now: Option<f64>,
    min_interval: Option<f64>,
    horizon: Option<&str>,
    site_config: Option<&Value>,
    opener: Option<&dyn HttpOpener>,
) -> Value {
    println!("last_result={last_result:?}, now={now:?}, min_interval={min_interval:?}, horizon={horizon:?}, site_config={site_config:?}, opener={:?}", opener.map(|value| value as *const dyn HttpOpener));
    let now = now.unwrap_or_else(now_epoch);
    let min_interval = min_interval.unwrap_or(FORECAST_FETCH_MIN_INTERVAL_SECONDS);
    let horizon = horizon.unwrap_or(DEFAULT_HORIZON);
    let previous = previous_sites(last_result);

    let mut rows = collect_forecast_site_rows(&previous, min_interval, now, site_config, opener);
    let forecast_rows = rows.len();
    rows.extend(collect_reference_site_rows(&previous, min_interval, now, site_config, opener));
    sort_rows_by_display_order(&mut rows);
    log_commitment_change(&rows, &previous);

    let (consensus_24h, contrib_24h) = consensus_for(&rows, "24h");
    let (consensus_48h, contrib_48h) = consensus_for(&rows, "48h");
    let (consensus, contributors) = if horizon == "48h" {
        (consensus_48h, contrib_48h)
    } else {
        (consensus_24h, contrib_24h)
    };
    println!(
        "codex reset forecast consensus horizon={horizon} 24h={consensus_24h:?} 48h={consensus_48h:?}"
    );

    let observed_at = rows
        .iter()
        .filter_map(|row| {
            row.get("observed_at")
                .and_then(Value::as_f64)
                .or_else(|| row.get("checked_at").and_then(Value::as_f64))
        })
        .fold(None::<f64>, |acc, value| {
            Some(acc.map_or(value, |current: f64| current.max(value)))
        });

    let error = if forecast_rows == 0 {
        Some("no forecast site enabled".to_string())
    } else if consensus.is_none() {
        Some(format!("no site published a {horizon} probability"))
    } else {
        None
    };

    let result = json!({
        "source": "codex_reset_forecast",
        "horizon": horizon,
        "consensus_percent": consensus,
        "consensus_percent_24h": consensus_24h,
        "consensus_percent_48h": consensus_48h,
        "contributing_sites": contributors,
        "observed_at": observed_at,
        "checked_at": now,
        "sites": rows,
        "error": error,
    });
    println!("{result}");
    result
}

/// Refresh one forecast site row: throttle-carry or fetch.
///
/// Parameters: site - forecast site; last_site - previous row; min_interval -
///   base fetch interval; now - current time; site_config - per-site config;
///   opener - HTTP opener.
/// Returns: the row to publish for the site.
fn refresh_forecast_site(
    site: &ForecastSite,
    last_site: Option<&Value>,
    min_interval: f64,
    now: f64,
    site_config: Option<&Value>,
    opener: Option<&dyn HttpOpener>,
) -> Value {
    if !site_enabled(site_config, site.id) {
        return Value::Null;
    }
    let interval = min_interval.max(site.min_interval_seconds);
    if let Some(checked) = checked_within_interval(last_site, now, interval) {
        // Re-serialize any dated commitment that can expire before refetch.
        if last_site.and_then(|row| row.get("commitment")).is_some() || site.id == "polymarket" {
            let carried = carried_forecast(last_site);
            let error = last_site
                .and_then(|row| row.get("error"))
                .and_then(Value::as_str)
                .map(str::to_string);
            return site_value(site, &carried, checked, error, now);
        }
        return last_site.cloned().unwrap_or(Value::Null);
    }
    match fetch_site(site.endpoint, site.parse, opener) {
        Ok(forecast) => site_value(site, &forecast, now, None, now),
        Err(exc) => {
            let carried = carried_forecast(last_site);
            let previous_error = last_site
                .and_then(|row| row.get("error"))
                .and_then(Value::as_str);
            if previous_error != Some(exc.as_str()) {
                println!("codex reset forecast {}: {exc}", site.id);
            }
            site_value(site, &carried, now, Some(exc), now)
        }
    }
}

/// Refresh one reference site row: throttle-carry or fetch.
///
/// Parameters: site - reference site; last_site - previous row; min_interval -
///   base fetch interval; now - current time; site_config - per-site config;
///   opener - HTTP opener.
/// Returns: the row to publish for the site.
fn refresh_reference_site(
    site: &ResetReferenceSite,
    last_site: Option<&Value>,
    min_interval: f64,
    now: f64,
    site_config: Option<&Value>,
    opener: Option<&dyn HttpOpener>,
) -> Value {
    if !site_enabled(site_config, site.id) {
        return Value::Null;
    }
    let interval = min_interval.max(site.min_interval_seconds);
    if let Some(checked) = checked_within_interval(last_site, now, interval) {
        if site.id == "will_codex_reset" {
            // Re-serialize the cached row so the retired caption
            // disappears immediately after upgrading, without losing data.
            let carried = carried_forecast(last_site);
            let error = last_site
                .and_then(|row| row.get("error"))
                .and_then(Value::as_str)
                .map(str::to_string);
            return reference_site_value(site, &carried, checked, error);
        }
        return last_site.cloned().unwrap_or(Value::Null);
    }
    match fetch_site(site.endpoint, site.parse, opener) {
        Ok(forecast) => reference_site_value(site, &forecast, now, None),
        Err(exc) => {
            let carried = carried_forecast(last_site);
            let previous_error = last_site
                .and_then(|row| row.get("error"))
                .and_then(Value::as_str);
            if previous_error != Some(exc.as_str()) {
                println!("codex reset reference {}: {exc}", site.id);
            }
            reference_site_value(site, &carried, now, Some(exc))
        }
    }
}

/// Collect the rows of every enabled forecast site.
///
/// Parameters: previous - previous site rows; min_interval - base fetch
///   interval; now - current time; site_config - per-site config; opener - HTTP
///   opener.
/// Returns: the forecast site rows.
fn collect_forecast_site_rows(
    previous: &Map<String, Value>,
    min_interval: f64,
    now: f64,
    site_config: Option<&Value>,
    opener: Option<&dyn HttpOpener>,
) -> Vec<Value> {
    let mut rows: Vec<Value> = Vec::new();
    for site in FORECAST_SITES {
        let last_site = previous.get(site.id);
        let row = refresh_forecast_site(site, last_site, min_interval, now, site_config, opener);
        if !row.is_null() {
            rows.push(row);
        }
    }
    rows
}

/// Collect the rows of every enabled reference site.
///
/// Parameters: previous - previous site rows; min_interval - base fetch
///   interval; now - current time; site_config - per-site config; opener -
///   HTTP opener.
/// Returns: the reference site rows.
fn collect_reference_site_rows(
    previous: &Map<String, Value>,
    min_interval: f64,
    now: f64,
    site_config: Option<&Value>,
    opener: Option<&dyn HttpOpener>,
) -> Vec<Value> {
    let mut rows: Vec<Value> = Vec::new();
    for site in RESET_REFERENCE_SITES {
        let last_site = previous.get(site.id);
        let row = refresh_reference_site(site, last_site, min_interval, now, site_config, opener);
        if !row.is_null() {
            rows.push(row);
        }
    }
    rows
}

/// Sort rows by their registry-owned popup positions.
///
/// Parameters: rows - combined rows sorted in place.
/// Returns: none.
fn sort_rows_by_display_order(rows: &mut Vec<Value>) {
    // Sort the combined forecast and reference rows by their registry-owned
    // popup positions. Fetch order remains independent of presentation.
    rows.sort_by_key(|row| {
        let id = row.get("id").and_then(Value::as_str).unwrap_or_default();
        FORECAST_SITES
            .iter()
            .find(|site| site.id == id)
            .map(|site| site.display_order)
            .or_else(|| {
                RESET_REFERENCE_SITES
                    .iter()
                    .find(|site| site.id == id)
                    .map(|site| site.display_order)
            })
            .unwrap_or(usize::MAX)
    });
}

/// Log when the official commitment's active state changed.
///
/// Parameters: rows - current rows; previous - previous site rows.
/// Returns: none.
fn log_commitment_change(rows: &[Value], previous: &Map<String, Value>) {
    if let Some(current) = rows.iter().find(|row| row["id"] == "codex_reset") {
        let active = current["commitment_applied"].as_bool().unwrap_or(false);
        let was_active = previous
            .get("codex_reset")
            .and_then(|row| row.get("commitment_applied"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if active != was_active {
            println!(
                "{}",
                format!(
                    "codex reset forecast official commitment {}",
                    if active {
                        "active"
                    } else {
                        "expired or withdrawn"
                    }
                )
            );
        }
    }
}

