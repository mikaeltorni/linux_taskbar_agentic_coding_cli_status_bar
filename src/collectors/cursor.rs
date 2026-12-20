//! Cursor spending page: headless scrape of cursor.com/dashboard/spending.
//!
//! Cursor is not a coding CLI. The spending HTML URL 307-loops through
//! `/api/auth/bootstrap-cursor-web-target`, so this collector reads the
//! dashboard's own usage endpoints (`/api/usage-summary` and
//! `/api/dashboard/get-sand-usage-status`) with the session cookie and never
//! a prompt. It parses **included** Pro usage: Cursor Models, Other Models,
//! Grok Bot, the usage-limit reset, and other included-usage fields.
//! On-demand / spend-limit / pay-as-you-go subtrees are dropped at parse time.
#![allow(unused_imports)]

mod config;
mod pools;
mod parse;
mod collect;
#[cfg(test)]
mod tests;

pub use config::{IncludedField, SpendingPage};
pub use parse::{parse_dashboard_payloads, parse_spending_page};
pub use collect::{collect_cursor};
use config::{CONFIG_FILE_NAME, SOURCE, USER_AGENT, cookie_header_value, cursor_config_path, cursor_cookie, cursor_origin, dashboard_headers, env_fetch_interval, is_cursor_spending_dashboard, percent_decode_cookie, spending_url};
use pools::{POOL_CURSOR_MODELS, POOL_GROK_BOT, POOL_OTHER_MODELS};
use parse::{SAND_USAGE_PATH, USAGE_SUMMARY_PATH, apply_monthly_reset, cents_to_dollars, epoch_from_str, epoch_from_value, field_text, included_region, ingest_named_percent, ingest_pool, is_on_demand_key, is_reset_key, json_at, normalize_name, parse_html_pools, parse_human_date, parse_json_blobs, parse_percent_str, percent_from_value, percent_re, pool_id, push_field, remaining_re, script_json_re, title_plan, walk_json};
use collect::{attach_extras, copy_cursor_extras, fetch_dashboard_included, fetch_html_included};

use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;
use chrono::NaiveDate;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use super::util::{now_epoch, parse_iso_epoch, to_percent};
use crate::config::{CURSOR_FETCH_MIN_INTERVAL_SECONDS, CURSOR_SPENDING_URL_DEFAULT};
use crate::http::{HttpOpener, HttpRequest, UreqOpener};
use crate::logging;
use crate::snapshot::{carry_last_reading, snapshot, Window};
