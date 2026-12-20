//! Forecast data models and small numeric helpers.
#![allow(unused_imports)]
use std::time::Duration;
use serde_json::{json, Map, Value};
use crate::collectors::util::now_epoch;
use crate::http::{HttpOpener, HttpRequest, UreqOpener};
use super::*;

/// One published probability from a site, e.g. `24h` → `22%`.
#[derive(Debug, Clone, PartialEq)]
pub struct Prediction {
    /// Horizon label. `24h`/`48h` feed the consensus; anything else (e.g. a
    /// a dated forecast) is menu-only.
    pub label: String,
    pub percent: f64,
    /// Optional published volume metadata from older snapshots.
    pub volume_usd: Option<f64>,
    /// Optional validity deadline as a UTC epoch; 24h/48h horizons leave it unset.
    pub end_at: Option<f64>,
}

/// Everything one site published on this fetch.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SiteForecast {
    pub predictions: Vec<Prediction>,
    /// A result-specific public page, when the endpoint identifies one.
    pub url: Option<String>,
    /// Short provenance line shown under the site name in the bar menu.
    pub detail: Option<String>,
    /// Upstream publication time, when the site states one.
    pub observed_at: Option<f64>,
    /// A dated official commitment can raise the probability for horizons
    /// containing its deadline. The model predictions remain available after it expires.
    pub commitment: Option<DatedCommitment>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DatedCommitment {
    pub percent: f64,
    pub deadline_at: f64,
}

/// Clamp a raw percentage into `0..=100`, rejecting non-finite values.
pub fn clamp_percent(value: Option<f64>) -> Option<f64> {
    let value = value?;
    if !value.is_finite() {
        return None;
    }
    Some(value.clamp(0.0, 100.0))
}

/// Median of a percentage sample; `None` when the sample is empty.
pub fn median(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let middle = values.len() / 2;
    if values.len() % 2 == 1 {
        Some(values[middle])
    } else {
        Some((values[middle - 1] + values[middle]) / 2.0)
    }
}

/// Format a published UTC event timestamp for a compact source row.
pub fn event_time(epoch: i64) -> Result<String, String> {
    chrono::DateTime::from_timestamp(epoch, 0)
        .map(|date| date.format("%b %-d %H:%M").to_string())
        .ok_or_else(|| "source published an invalid event timestamp".to_string())
}
