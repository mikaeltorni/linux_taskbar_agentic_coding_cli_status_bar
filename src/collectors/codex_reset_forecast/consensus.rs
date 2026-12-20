//! Merging site predictions into one consensus forecast.
#![allow(unused_imports)]
use std::time::Duration;
use serde_json::{json, Map, Value};
use crate::collectors::util::now_epoch;
use crate::http::{HttpOpener, HttpRequest, UreqOpener};
use super::*;

/// Horizon used for the bar percentage when the config does not override it.
pub const DEFAULT_HORIZON: &str = "24h";

/// Horizons a site may publish that the bar can aggregate into a consensus.
pub const CONSENSUS_HORIZONS: &[&str] = &["24h", "48h"];

/// Serialize a site's state for `status.json`.
/// Parameters: site - source metadata; forecast - parsed data; checked_at - fetch epoch; error - optional failure; now - current epoch.
/// Returns: the serialized forecast source row.
pub fn site_value(
    site: &ForecastSite,
    forecast: &SiteForecast,
    checked_at: f64,
    error: Option<String>,
    now: f64,
) -> Value {
    println!(
        "site={site:?}, forecast={forecast:?}, checked_at={checked_at}, error={error:?}, now={now}"
    );
    let visible = visible_predictions(&forecast.predictions, now);
    let baseline_predictions: Vec<Value> = visible
        .iter()
        .map(|prediction| {
            let mut row = json!({"label": prediction.label, "percent": prediction.percent});
            if let Some(volume) = prediction.volume_usd {
                row["volume_usd"] = json!(volume);
            }
            if let Some(end_at) = prediction.end_at {
                row["end_at"] = json!(end_at);
            }
            row
        })
        .collect();
    let mut predictions = baseline_predictions.clone();
    let mut commitment_applied = false;
    if let Some(commitment) = &forecast.commitment {
        for prediction in &mut predictions {
            let horizon_seconds = match prediction.get("label").and_then(Value::as_str) {
                Some("24h") => 24.0 * 3600.0,
                Some("48h") => 48.0 * 3600.0,
                _ => continue,
            };
            if commitment.deadline_at > now && commitment.deadline_at <= now + horizon_seconds {
                let model_percent = prediction["percent"].as_f64().unwrap_or(0.0);
                if commitment.percent > model_percent {
                    prediction["percent"] = json!(commitment.percent);
                    commitment_applied = true;
                }
            }
        }
    }
    let mut row = json!({
        "id": site.id,
        "name": if commitment_applied {
            format!("{} (official commitment)", site.name)
        } else {
            site.name.to_string()
        },
        "url": forecast.url.as_deref().unwrap_or(site.url),
        "predictions": predictions,
        "detail": forecast.detail,
        "observed_at": forecast.observed_at,
        "checked_at": checked_at,
        "error": error,
    });
    if let Some(commitment) = &forecast.commitment {
        row["baseline_predictions"] = json!(baseline_predictions);
        row["commitment"] = json!({
            "percent": commitment.percent,
            "deadline_at": commitment.deadline_at,
        });
        row["commitment_applied"] = json!(commitment_applied);
    }
    println!("{row}");
    row
}

/// Serialize a supplemental source in the same shape as a forecast row.
pub fn reference_site_value(
    site: &ResetReferenceSite,
    forecast: &SiteForecast,
    checked_at: f64,
    error: Option<String>,
) -> Value {
    let detail = forecast.detail.as_deref().map(|detail| {
        if site.id == "will_codex_reset" {
            detail.replace(" · mirrored outlook", "")
        } else {
            detail.to_string()
        }
    });
    json!({
        "id": site.id,
        "name": site.name,
        "url": site.url,
        "reference": true,
        "predictions": [],
        "detail": match (detail.as_deref(), error.as_deref()) {
            (Some(detail), Some(_)) => {
                format!("{} · last known", detail.trim_end_matches(" · last known"))
            },
            (Some(detail), None) => detail.to_string(),
            (None, _) => "live data unavailable".to_string(),
        },
        "observed_at": forecast.observed_at,
        "checked_at": checked_at,
        "error": error,
    })
}

/// Read a previously stored site entry back into a [`SiteForecast`].
pub fn carried_forecast(previous: Option<&Value>) -> SiteForecast {
    let Some(previous) = previous else {
        return SiteForecast::default();
    };
    let predictions = previous
        .get("baseline_predictions")
        .or_else(|| previous.get("predictions"))
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    Some(Prediction {
                        label: row.get("label").and_then(Value::as_str)?.to_string(),
                        percent: clamp_percent(row.get("percent").and_then(Value::as_f64))?,
                        volume_usd: row
                            .get("volume_usd")
                            .and_then(Value::as_f64)
                            .filter(|volume| volume.is_finite() && *volume >= 0.0),
                        end_at: row.get("end_at").and_then(Value::as_f64),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    SiteForecast {
        predictions,
        url: previous
            .get("url")
            .and_then(Value::as_str)
            .map(str::to_string),
        detail: previous
            .get("detail")
            .and_then(Value::as_str)
            .map(str::to_string),
        observed_at: previous.get("observed_at").and_then(Value::as_f64),
        commitment: previous.get("commitment").and_then(|value| {
            Some(DatedCommitment {
                percent: clamp_percent(value.get("percent").and_then(Value::as_f64))?,
                deadline_at: value.get("deadline_at").and_then(Value::as_f64)?,
            })
        }),
    }
}

/// Index the previous snapshot's site rows by id.
pub fn previous_sites(last_result: Option<&Value>) -> Map<String, Value> {
    let mut indexed = Map::new();
    if let Some(rows) = last_result
        .and_then(|last| last.get("sites"))
        .and_then(Value::as_array)
    {
        for row in rows {
            if let Some(id) = row.get("id").and_then(Value::as_str) {
                indexed.insert(id.to_string(), row.clone());
            }
        }
    }
    indexed
}

/// Median consensus and contributor count for one published horizon label.
///
/// Sources without that horizon (history rows or a missing 48h ring)
/// are omitted rather than filled in, so a missing side
/// stays missing.
/// Parameters: rows - public source rows; horizon - requested forecast horizon.
/// Returns: median estimate and contributor count.
pub fn consensus_for(rows: &[Value], horizon: &str) -> (Option<f64>, usize) {
    println!("rows={rows:?}, horizon={horizon}");
    let sample: Vec<f64> = rows
        .iter()
        .filter_map(|row| row.get("predictions").and_then(Value::as_array))
        .flatten()
        .filter(|prediction| prediction.get("label").and_then(Value::as_str) == Some(horizon))
        .filter_map(|prediction| prediction.get("percent").and_then(Value::as_f64))
        .collect();
    let contributors = sample.len();
    let result = (median(sample), contributors);
    println!("{result:?}");
    result
}
