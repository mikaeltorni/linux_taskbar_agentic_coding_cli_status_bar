//! Model-pool name tables.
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

pub const POOL_CURSOR_MODELS: &str = "cursor_models";

pub const POOL_OTHER_MODELS: &str = "other_models";

pub const POOL_GROK_BOT: &str = "grok_bot";
