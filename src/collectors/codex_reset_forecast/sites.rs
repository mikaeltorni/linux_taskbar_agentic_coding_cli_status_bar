//! Forecast site registry (URLs, horizons) and per-site enablement/throttling.
#![allow(unused_imports)]
use std::time::Duration;
use serde_json::{json, Map, Value};
use crate::collectors::util::now_epoch;
use crate::http::{HttpOpener, HttpRequest, UreqOpener};
use super::*;

/// A vetted forecast source.
///
/// `endpoint` is what the collector fetches; `url` is the human page shown as
/// provenance. `min_interval_seconds` is this source's politeness floor;
/// `display_order` places its row in the popup.
#[derive(Debug)]
pub struct ForecastSite {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub endpoint: &'static str,
    pub min_interval_seconds: f64,
    pub display_order: usize,
    pub parse: fn(&str) -> Result<SiteForecast, String>,
}

/// The vetted source registry — the single catalog of forecast sites.
///
/// Selection criteria: a public read-only endpoint, a `robots.txt` that allows
/// it, a stated methodology, and a machine-readable published probability.
///
/// - `codexreset.org` — "Codex Reset Monitor"; HTML only, so it is parsed from
///   stable `data-testid` attributes. Its page is ~1 MB and its own data
///   refreshes hourly, hence the 300 s floor.
/// - Polymarket — public search discovers live Codex reset contracts; dated
///   and count markets are displayed independently of timed consensus.
pub const FORECAST_SITES: &[ForecastSite] = &[
    ForecastSite {
        id: "codex_reset_monitor", name: "codexreset.org", url: "https://codexreset.org/",
        endpoint: "https://codexreset.org/", min_interval_seconds: 300.0,
        display_order: 3, parse: parse_codex_reset_monitor,
    },
    ForecastSite {
        id: "polymarket", name: "Polymarket", url: "https://polymarket.com/",
        endpoint: "https://gamma-api.polymarket.com/public-search?q=OpenAI%20resets%20Codex%20weekly%20limit&events_status=active&limit_per_type=20",
        min_interval_seconds: 30.0, display_order: 0, parse: parse_polymarket_search,
    },
];

/// A vetted public supplemental source whose data is not an independent
/// numeric forecast for the consensus.
pub struct ResetReferenceSite {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub endpoint: &'static str,
    pub parse: fn(&str) -> Result<SiteForecast, String>,
    pub min_interval_seconds: f64,
    pub display_order: usize,
}

/// Supplemental sources with live summaries, excluded from the consensus.
pub const RESET_REFERENCE_SITES: &[ResetReferenceSite] = &[ResetReferenceSite {
    id: "whenreset",
    name: "WhenReset",
    url: "https://whenreset.dev/codex",
    endpoint: "https://whenreset.dev/api/reset-feed?provider=codex",
    parse: parse_whenreset_feed,
    min_interval_seconds: 300.0,
    display_order: 4,
}];

/// Look up a registry entry by id.
pub fn forecast_site(id: &str) -> Option<&'static ForecastSite> {
    FORECAST_SITES.iter().find(|site| site.id == id)
}

/// Whether a site is enabled in `codex_reset_forecast.sites.<id>.enabled`.
pub fn site_enabled(site_config: Option<&Value>, id: &str) -> bool {
    site_config
        .and_then(|sites| sites.get(id))
        .and_then(|site| site.get("enabled"))
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// Return the last check time while this source remains inside its fetch floor.
pub fn checked_within_interval(previous: Option<&Value>, now: f64, interval: f64) -> Option<f64> {
    previous
        .and_then(|row| row.get("checked_at"))
        .and_then(Value::as_f64)
        .filter(|checked| now - checked < interval)
}
