//! Codex weekly-limit reset forecasts from public community trackers.
//!
//! OpenAI grants discretionary ("goodwill") Codex weekly-limit resets on no
//! published schedule. This collector reads Codex Reset Monitor probabilities,
//! Polymarket market prices, and WhenReset history. Only published 24h/48h
//! probabilities contribute to the percentage next to the Codex segments.
//!
//! Major components:
//! - [`FORECAST_SITES`] — the vetted source registry (id, display name, page,
//!   endpoint, politeness floor, parser). Adding a source is a registry entry
//!   plus a parser, never a new fetch/throttle path.
//! - [`RESET_REFERENCE_SITES`] — public reset-history sources
//!   summarized in linked rows without adding a consensus vote.
//! - [`collect_codex_reset_forecast`] — per-site throttled fetch and parse,
//!   merged into one snapshot carrying 24h and 48h consensus percentages
//!   (plus `consensus_percent` for the configured horizon).
//!
//! Data safety: every endpoint is a public, unauthenticated, read-only URL
//! that the site's own `robots.txt` allows for generic agents. Nothing here
//! touches an OpenAI account, consumes plan limits, or sends local data
//! upstream — it only reads third-party published forecasts.
//!
//! Politeness: each site carries its own `min_interval_seconds` floor and the
//! effective interval is `max(configured, floor)`, so raising the shared fetch
//! cadence can never poll a source faster than that source tolerates.
#![allow(unused_imports)]

mod collect;
mod consensus;
mod parsers;
mod models;
mod sites;
#[cfg(test)]
mod tests;

pub use collect::{FORECAST_FETCH_MIN_INTERVAL_SECONDS, collect_codex_reset_forecast};
pub use consensus::{CONSENSUS_HORIZONS, DEFAULT_HORIZON};
pub use models::{Prediction, SiteForecast};
pub use sites::{FORECAST_SITES, ForecastSite, RESET_REFERENCE_SITES, ResetReferenceSite, forecast_site};
use consensus::{carried_forecast, consensus_for, previous_sites, reference_site_value, site_value};
use parsers::{REQUEST_TIMEOUT, USER_AGENT, fetch_site, gamma_strings, monitor_ring_percent, parse_codex_reset_monitor, parse_polymarket_search, parse_whenreset_feed, visible_predictions, vote_window_open};
use models::{DatedCommitment, clamp_percent, event_time, median};
use sites::{checked_within_interval, site_enabled};

use std::time::Duration;
use serde_json::{json, Map, Value};
use crate::collectors::util::now_epoch;
use crate::http::{HttpOpener, HttpRequest, UreqOpener};
