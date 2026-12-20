//! Configuration for the agentic CLI status poller.
//!
//! The single JSON config file lives at
//! `${XDG_CONFIG_HOME:-~/.config}/agentic-cli-status/config.json` and is owned
//! by the installer components. The poller re-reads it on every tick so
//! reconfiguration never requires a restart.
#![allow(unused_imports)]

#[cfg(test)]
mod tests;


use std::fs;
use std::path::{Path, PathBuf};
use serde_json::{json, Map, Value};
use crate::collectors::codex_reset_forecast::{
    CONSENSUS_HORIZONS, FORECAST_SITES, RESET_REFERENCE_SITES,
};
use crate::logging;

pub const CONFIG_DIR_NAME: &str = "agentic-cli-status";

pub const CONFIG_FILE_NAME: &str = "config.json";

/// CLI ids in display order. Cline is intentionally absent. `cursor` is the
/// spending-page scrape (not a coding CLI).
pub const CLI_IDS: &[&str] = &[
    "codex",
    "claude_code",
    "grok",
    "opencode_go",
    "opencode_free",
    "openrouter",
    "cursor",
    "vibe",
    "antigravity",
];

pub const DEFAULT_POLL_INTERVAL_SECONDS: i64 = 5;

pub const MIN_POLL_INTERVAL_SECONDS: i64 = 5;

pub const MAX_POLL_INTERVAL_SECONDS: i64 = 3600;

pub const MIN_STALE_AFTER_SECONDS: i64 = 60;

pub const CLAUDE_ENDPOINT_MIN_INTERVAL_SECONDS: i64 = 180;

pub const MIN_CLAUDE_ENDPOINT_INTERVAL_SECONDS: i64 = 60;

pub const OPENCODE_GO_FETCH_MIN_INTERVAL_SECONDS: i64 = 300;

pub const MIN_OPENCODE_GO_FETCH_INTERVAL_SECONDS: i64 = 300;

/// The free-tier reading is a local file Agent Command Center rewrites, so a
/// short throttle is enough to avoid re-reading it on every 5 s poll tick.
pub const OPENCODE_FREE_READ_MIN_INTERVAL_SECONDS: i64 = 5;

pub const OPENROUTER_FETCH_MIN_INTERVAL_SECONDS: i64 = 60;

pub const MIN_OPENROUTER_FETCH_INTERVAL_SECONDS: i64 = 60;

pub const OPENROUTER_DAILY_LIMIT_DEFAULT: i64 = 1000;

pub const MIN_OPENROUTER_DAILY_LIMIT: i64 = 1;

pub const MAX_OPENROUTER_DAILY_LIMIT: i64 = 100_000;

pub const OPENROUTER_MODEL_SLUG_DEFAULT: &str = "stealth/ox-alpha";

pub const CURSOR_FETCH_MIN_INTERVAL_SECONDS: i64 = 30;

pub const MIN_CURSOR_FETCH_INTERVAL_SECONDS: i64 = 5;

pub const CURSOR_SPENDING_URL_DEFAULT: &str = "https://cursor.com/dashboard/spending";

/// Codex reset-forecast cadence. The configured value is still raised per site
/// to that site's own politeness floor in the collector's registry.
pub const CODEX_RESET_FORECAST_FETCH_INTERVAL_DEFAULT: i64 = 30;

pub const MIN_CODEX_RESET_FORECAST_FETCH_INTERVAL_SECONDS: i64 = 30;

/// Forecast sources refresh roughly hourly, so a reading stays useful far
/// longer than a CLI's live rate-limit window.
pub const CODEX_RESET_FORECAST_STALE_AFTER_SECONDS: i64 = 10_800;

pub const CODEX_RESET_FORECAST_HORIZON_DEFAULT: &str = "24h";

const VALID_SOURCES: &[&str] = &["auto", "headless", "tmux"];

/// Slash command each CLI's TUI uses to display rate limits/usage.
pub fn slash_command(cli_id: &str) -> Option<&'static str> {
    match cli_id {
        "codex" | "claude_code" | "grok" => Some("/usage"),
        "opencode_go" => Some("/ogc-usage"),
        "cursor" => None,
        _ => None,
    }
}

/// Default per-site toggles, derived from the collector's site registry so the
/// catalog of forecast and reference sources lives in the collector.
fn default_forecast_sites() -> Value {
    let mut sites = Map::new();
    for id in FORECAST_SITES
        .iter()
        .map(|site| site.id)
        .chain(RESET_REFERENCE_SITES.iter().map(|site| site.id))
    {
        sites.insert(id.to_string(), json!({"enabled": true}));
    }
    Value::Object(sites)
}

/// Build the default per-CLI configuration object.
///
/// Parameters: none.
/// Returns: the `clis` object mapping each CLI id to its defaults.
fn default_clis_config() -> Value {
    json!({
        "codex": {
            "enabled": true,
            "source": "auto",
            "stale_after_seconds": 1800,
        },
        // Opt-in: Claude Code usage monitoring is enabled by the installer
        // component only when the user explicitly selects it.
        "claude_code": {
            "enabled": false,
            "source": "auto",
            "stale_after_seconds": 1800,
            "endpoint_min_interval_seconds": CLAUDE_ENDPOINT_MIN_INTERVAL_SECONDS,
        },
        // Opt-in: keep Grok usage off the default bar for now.
        "grok": {
            "enabled": false,
            "source": "auto",
            "stale_after_seconds": 1800,
        },
        "opencode_go": {
            "enabled": false,
            "source": "auto",
            "stale_after_seconds": 1800,
            "fetch_min_interval_seconds": OPENCODE_GO_FETCH_MIN_INTERVAL_SECONDS,
        },
        // Default-on: the free-tier reading is a local file published by
        // Agent Command Center, so it costs no quota and no network. When
        // free tier is detected, the opencode_go segment yields to this one.
        "opencode_free": {
            "enabled": true,
            "source": "auto",
            "stale_after_seconds": 300,
        },
        // Opt-in: OpenRouter needs a management API key and a chosen
        // model slug, so the OR segment stays off (and hidden) until the
        // user enables it through the installer or config.
        "openrouter": {
            "enabled": false,
            "source": "headless",
            "stale_after_seconds": 1800,
            "fetch_min_interval_seconds": OPENROUTER_FETCH_MIN_INTERVAL_SECONDS,
            "model_slug": OPENROUTER_MODEL_SLUG_DEFAULT,
            "daily_limit": OPENROUTER_DAILY_LIMIT_DEFAULT,
        },
        "antigravity": {"enabled": true, "source": "headless", "stale_after_seconds": 300},
        "vibe": {
            "enabled": false,
            "source": "headless",
            "stale_after_seconds": 1800,
        },
        // Opt-in: Cursor is not a CLI. The CRS segment scrapes the
        // spending page and stays off until credentials are set up.
        "cursor": {
            "enabled": false,
            "source": "headless",
            "stale_after_seconds": 1800,
            "fetch_min_interval_seconds": CURSOR_FETCH_MIN_INTERVAL_SECONDS,
        },
    })
}

/// Build the default configuration object.
///
/// Parameters: none.
/// Returns: the complete default configuration object.
pub fn default_config() -> Value {
    eprintln!("parameters=none");
    let result = json!({
        "poll_interval_seconds": DEFAULT_POLL_INTERVAL_SECONDS,
        "tmux": {
            "enabled": true,
            "session": "agentic-cli-status",
        },
        "clis": default_clis_config(),
        // Third-party predictions of the next discretionary Codex weekly-limit
        // reset, rendered left of the Codex segments. This follows the
        // default-on Codex monitor and is skipped whenever Codex is disabled.
        "codex_reset_forecast": {
            "enabled": true,
            "stale_after_seconds": CODEX_RESET_FORECAST_STALE_AFTER_SECONDS,
            "fetch_min_interval_seconds": CODEX_RESET_FORECAST_FETCH_INTERVAL_DEFAULT,
            "horizon": CODEX_RESET_FORECAST_HORIZON_DEFAULT,
            "sites": default_forecast_sites(),
        },
    });
    eprintln!("{result}");
    result
}

/// Return the config file path, honoring `XDG_CONFIG_HOME`.
///
/// `home` is used when `XDG_CONFIG_HOME` is unset (tests pass an override).
pub fn config_path(home: Option<&Path>) -> PathBuf {
    if let Ok(base) = std::env::var("XDG_CONFIG_HOME") {
        if !base.is_empty() {
            return PathBuf::from(base)
                .join(CONFIG_DIR_NAME)
                .join(CONFIG_FILE_NAME);
        }
    }
    let root = home
        .map(Path::to_path_buf)
        .unwrap_or_else(home_dir)
        .join(".config");
    root.join(CONFIG_DIR_NAME).join(CONFIG_FILE_NAME)
}

/// Return the state directory, honoring `XDG_STATE_HOME`.
pub fn state_dir(home: Option<&Path>) -> PathBuf {
    if let Ok(base) = std::env::var("XDG_STATE_HOME") {
        if !base.is_empty() {
            return PathBuf::from(base).join(CONFIG_DIR_NAME);
        }
    }
    let root = home
        .map(Path::to_path_buf)
        .unwrap_or_else(home_dir)
        .join(".local")
        .join("state");
    root.join(CONFIG_DIR_NAME)
}

fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/"))
}

fn merge_defaults(base: &Value, override_val: &Value) -> Value {
    match (base, override_val) {
        (Value::Object(base_map), Value::Object(over_map)) => {
            let mut merged = base_map.clone();
            for (key, value) in over_map {
                if let Some(existing) = merged.get(key) {
                    if existing.is_object() && value.is_object() {
                        merged.insert(key.clone(), merge_defaults(existing, value));
                        continue;
                    }
                }
                merged.insert(key.clone(), value.clone());
            }
            Value::Object(merged)
        }
        (_, over) => over.clone(),
    }
}

fn as_i64(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) => n.as_i64().or_else(|| n.as_u64().map(|u| u as i64)),
        _ => None,
    }
}

fn cli_object<'a>(config: &'a mut Value, cli_id: &str) -> &'a mut Map<String, Value> {
    config
        .get_mut("clis")
        .and_then(Value::as_object_mut)
        .expect("defaults always have clis")
        .entry(cli_id)
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .expect("cli entry is an object")
}

/// Load the config file merged over defaults, validating key ranges.
pub fn load_config(path: Option<&Path>) -> Value {
    let target = path
        .map(Path::to_path_buf)
        .unwrap_or_else(|| config_path(None));
    let raw = read_config_file(&target);
    let mut config = merge_defaults(&default_config(), &raw);
    validate_poll_interval(&mut config);
    let defaults = default_config();
    validate_cli_entries(&mut config, &defaults);
    validate_claude_endpoint_interval(&mut config);
    validate_opencode_go_fetch_interval(&mut config);
    validate_openrouter_fields(&mut config);
    validate_cursor_fetch_interval(&mut config);
    validate_codex_reset_forecast(&mut config);
    config
}

/// Read and parse the config file, falling back to an empty object on any error.
///
/// Parameters: target - config file path to read.
/// Returns: the parsed config object, or an empty object when unreadable.
fn read_config_file(target: &Path) -> Value {
    match fs::read_to_string(target) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => Value::Object(map),
            Ok(_) => {
                logging::error(format!(
                    "unreadable config {} (config root is not an object); using defaults",
                    target.display()
                ));
                json!({})
            }
            Err(exc) => {
                logging::error(format!(
                    "unreadable config {} ({exc}); using defaults",
                    target.display()
                ));
                json!({})
            }
        },
        Err(exc) if exc.kind() == std::io::ErrorKind::NotFound => {
            logging::info(format!(
                "config not found at {}; using defaults",
                target.display()
            ));
            json!({})
        }
        Err(exc) => {
            logging::error(format!(
                "unreadable config {} ({exc}); using defaults",
                target.display()
            ));
            json!({})
        }
    }
}

/// Clamp `poll_interval_seconds` back into the supported range.
///
/// Parameters: config - merged config object mutated in place.
/// Returns: none.
fn validate_poll_interval(config: &mut Value) {
    let interval = config
        .get("poll_interval_seconds")
        .cloned()
        .unwrap_or(Value::Null);
    if as_i64(&interval)
        .map(|v| !(MIN_POLL_INTERVAL_SECONDS..=MAX_POLL_INTERVAL_SECONDS).contains(&v))
        .unwrap_or(true)
    {
        logging::warn(format!(
            "poll_interval_seconds {interval:?} out of range [{MIN_POLL_INTERVAL_SECONDS}, {MAX_POLL_INTERVAL_SECONDS}]; using default {DEFAULT_POLL_INTERVAL_SECONDS}"
        ));
        config["poll_interval_seconds"] = json!(DEFAULT_POLL_INTERVAL_SECONDS);
    }
}

/// Insert a ranged numeric field back into range, warning with owner context.
///
/// Parameters: obj - object owning the field; owner - label used in the warning;
///   key - field name; min - inclusive minimum; max - inclusive maximum;
///   default - replacement value when out of range.
/// Returns: none.
fn clamp_interval_field(obj: &mut Map<String, Value>, owner: &str, key: &str, min: i64, max: i64, default: i64) {
    let value = obj.get(key).cloned().unwrap_or(Value::Null);
    if as_i64(&value)
        .map(|v| !(min..=max).contains(&v))
        .unwrap_or(true)
    {
        logging::warn(format!(
            "{owner} {key} {value:?} out of range [{min}, {max}]; using default {default}"
        ));
        obj.insert(key.into(), json!(default));
    }
}

/// Clamp a numeric field to an inclusive minimum without warning.
///
/// Parameters: obj - object owning the field; key - field name; min - inclusive
///   minimum; default - replacement value when below the minimum.
/// Returns: none.
fn clamp_min_field(obj: &mut Map<String, Value>, key: &str, min: i64, default: Value) {
    let value = obj.get(key).cloned().unwrap_or(Value::Null);
    if as_i64(&value).map(|v| v < min).unwrap_or(true) {
        obj.insert(key.into(), default);
    }
}

/// Validate the `source` field of one CLI entry against the valid source list.
///
/// Parameters: cli - CLI entry object; cli_id - CLI identifier; default_cli -
///   that CLI's defaults used as fallback.
/// Returns: none.
fn validate_cli_source(cli: &mut Map<String, Value>, cli_id: &str, default_cli: &Value) {
    if matches!(cli_id, "openrouter" | "cursor" | "vibe" | "antigravity") {
        if cli.get("source").and_then(Value::as_str) != Some("headless") {
            logging::warn(format!(
                "cli {cli_id} only supports headless collection; forcing headless"
            ));
            cli.insert("source".into(), json!("headless"));
        }
    } else if !cli
        .get("source")
        .and_then(Value::as_str)
        .map(|s| VALID_SOURCES.contains(&s))
        .unwrap_or(false)
    {
        let fallback = default_cli["source"].clone();
        logging::warn(format!(
            "cli {cli_id} has invalid source {:?}; using {fallback}",
            cli.get("source")
        ));
        cli.insert("source".into(), fallback);
    }
}

/// Validate source, staleness, and enabled flag for every CLI entry.
///
/// Parameters: config - merged config object; defaults - default config used as fallback.
/// Returns: none.
fn validate_cli_entries(config: &mut Value, defaults: &Value) {
    for cli_id in CLI_IDS {
        let default_cli = defaults["clis"][cli_id].clone();
        let cli = cli_object(config, cli_id);
        validate_cli_source(cli, cli_id, &default_cli);
        clamp_min_field(
            cli,
            "stale_after_seconds",
            MIN_STALE_AFTER_SECONDS,
            default_cli["stale_after_seconds"].clone(),
        );
        let enabled = cli
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| default_cli["enabled"].as_bool().unwrap_or(true));
        cli.insert("enabled".into(), json!(enabled));
    }
}

/// Clamp the Claude Code endpoint minimum interval into range.
///
/// Parameters: config - merged config object mutated in place.
/// Returns: none.
fn validate_claude_endpoint_interval(config: &mut Value) {
    let claude = cli_object(config, "claude_code");
    clamp_interval_field(
        claude,
        "claude",
        "endpoint_min_interval_seconds",
        MIN_CLAUDE_ENDPOINT_INTERVAL_SECONDS,
        MAX_POLL_INTERVAL_SECONDS,
        CLAUDE_ENDPOINT_MIN_INTERVAL_SECONDS,
    );
}

/// Clamp the OpenCode Go fetch interval into range.
///
/// Parameters: config - merged config object mutated in place.
/// Returns: none.
fn validate_opencode_go_fetch_interval(config: &mut Value) {
    let opencode = cli_object(config, "opencode_go");
    clamp_interval_field(
        opencode,
        "opencode_go",
        "fetch_min_interval_seconds",
        MIN_OPENCODE_GO_FETCH_INTERVAL_SECONDS,
        MAX_POLL_INTERVAL_SECONDS,
        OPENCODE_GO_FETCH_MIN_INTERVAL_SECONDS,
    );
}

/// Clamp the OpenRouter fetch interval, daily limit, and model slug.
///
/// Parameters: config - merged config object mutated in place.
/// Returns: none.
fn validate_openrouter_fields(config: &mut Value) {
    let openrouter = cli_object(config, "openrouter");
    clamp_interval_field(
        openrouter,
        "openrouter",
        "fetch_min_interval_seconds",
        MIN_OPENROUTER_FETCH_INTERVAL_SECONDS,
        MAX_POLL_INTERVAL_SECONDS,
        OPENROUTER_FETCH_MIN_INTERVAL_SECONDS,
    );
    clamp_interval_field(
        openrouter,
        "openrouter",
        "daily_limit",
        MIN_OPENROUTER_DAILY_LIMIT,
        MAX_OPENROUTER_DAILY_LIMIT,
        OPENROUTER_DAILY_LIMIT_DEFAULT,
    );
    let model_slug = openrouter
        .get("model_slug")
        .and_then(Value::as_str)
        .unwrap_or("");
    if model_slug.trim().is_empty() {
        openrouter.insert("model_slug".into(), json!(OPENROUTER_MODEL_SLUG_DEFAULT));
    } else {
        let trimmed = model_slug.trim().to_string();
        openrouter.insert("model_slug".into(), json!(trimmed));
    }
}

/// Clamp the Cursor fetch interval into range.
///
/// Parameters: config - merged config object mutated in place.
/// Returns: none.
fn validate_cursor_fetch_interval(config: &mut Value) {
    let cursor = cli_object(config, "cursor");
    clamp_interval_field(
        cursor,
        "cursor",
        "fetch_min_interval_seconds",
        MIN_CURSOR_FETCH_INTERVAL_SECONDS,
        MAX_POLL_INTERVAL_SECONDS,
        CURSOR_FETCH_MIN_INTERVAL_SECONDS,
    );
}

/// Clamp the `codex_reset_forecast` section back into supported ranges.
///
/// Kept separate from the per-CLI loop because the forecast is not a CLI: it
/// has no source/window shape and aggregates third-party sites instead.
/// Clamp the `codex_reset_forecast` section back into supported ranges.
///
/// Kept separate from the per-CLI loop because the forecast is not a CLI: it
/// has no source/window shape and aggregates third-party sites instead.
fn validate_codex_reset_forecast(config: &mut Value) {
    if !config
        .get("codex_reset_forecast")
        .map(Value::is_object)
        .unwrap_or(false)
    {
        config["codex_reset_forecast"] = default_config()["codex_reset_forecast"].clone();
    }
    let forecast = &mut config["codex_reset_forecast"];

    let enabled = forecast.get("enabled").and_then(Value::as_bool).unwrap_or(
        default_config()["codex_reset_forecast"]["enabled"]
            .as_bool()
            .unwrap_or(false),
    );
    forecast["enabled"] = json!(enabled);

    let forecast_obj = forecast.as_object_mut().expect("forecast is an object");
    clamp_interval_field(
        forecast_obj,
        "codex_reset_forecast",
        "fetch_min_interval_seconds",
        MIN_CODEX_RESET_FORECAST_FETCH_INTERVAL_SECONDS,
        MAX_POLL_INTERVAL_SECONDS,
        CODEX_RESET_FORECAST_FETCH_INTERVAL_DEFAULT,
    );
    clamp_min_field(
        forecast_obj,
        "stale_after_seconds",
        MIN_STALE_AFTER_SECONDS,
        json!(CODEX_RESET_FORECAST_STALE_AFTER_SECONDS),
    );
    validate_forecast_horizon(forecast);
    validate_forecast_sites(forecast);
}

/// Clamp the forecast horizon to the supported consensus horizons.
///
/// Parameters: forecast - codex_reset_forecast object mutated in place.
/// Returns: none.
fn validate_forecast_horizon(forecast: &mut Value) {
    let horizon = forecast
        .get("horizon")
        .and_then(Value::as_str)
        .unwrap_or("");
    if !CONSENSUS_HORIZONS.contains(&horizon) {
        logging::warn(format!(
            "codex_reset_forecast horizon {horizon:?} is not one of {CONSENSUS_HORIZONS:?}; using {CODEX_RESET_FORECAST_HORIZON_DEFAULT}"
        ));
        forecast["horizon"] = json!(CODEX_RESET_FORECAST_HORIZON_DEFAULT);
    }
}

/// Drop unknown forecast site ids and normalize each site's enabled flag.
///
/// Parameters: forecast - codex_reset_forecast object mutated in place.
/// Returns: none.
fn validate_forecast_sites(forecast: &mut Value) {
    if !forecast.get("sites").map(Value::is_object).unwrap_or(false) {
        forecast["sites"] = default_forecast_sites();
    }
    // Unknown site ids are dropped so a stale config cannot resurrect a source
    // that was removed from the registry.
    let known: Vec<String> = FORECAST_SITES
        .iter()
        .map(|site| site.id)
        .chain(RESET_REFERENCE_SITES.iter().map(|site| site.id))
        .map(str::to_string)
        .collect();
    if let Some(sites) = forecast["sites"].as_object_mut() {
        sites.retain(|id, _| known.contains(id));
        for id in &known {
            let entry = sites.entry(id.clone()).or_insert_with(|| json!({}));
            if !entry.is_object() {
                *entry = json!({});
            }
            let site_enabled = entry
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            entry["enabled"] = json!(site_enabled);
        }
    }
}

/// Atomically write `config` as pretty JSON to the config file.
pub fn save_config(config: &Value, path: Option<&Path>) -> std::io::Result<()> {
    let target = path
        .map(Path::to_path_buf)
        .unwrap_or_else(|| config_path(None));
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = target.with_extension("tmp");
    let mut text = serde_json::to_string_pretty(config).unwrap_or_else(|_| "{}".into());
    text.push('\n');
    fs::write(&tmp, text)?;
    fs::rename(&tmp, &target)?;
    logging::info(format!("config saved to {}", target.display()));
    Ok(())
}

/// Get a dotted key (e.g. `clis.codex.enabled`) from a config object.
pub fn get_dotted(config: &Value, key_path: &str) -> Option<Value> {
    let mut node = config;
    for key in key_path.split('.') {
        node = node.get(key)?;
    }
    Some(node.clone())
}

/// Set a dotted key, creating intermediate objects as needed.
pub fn set_dotted(config: &mut Value, key_path: &str, value: Value) {
    let keys: Vec<&str> = key_path.split('.').collect();
    let mut node = config;
    for key in &keys[..keys.len() - 1] {
        if !node.get(*key).map(Value::is_object).unwrap_or(false) {
            node[*key] = json!({});
        }
        node = &mut node[*key];
    }
    node[keys[keys.len() - 1]] = value;
}

/// Print a config value the way the installer Python helper used to.
pub fn format_config_value(value: &Value) -> String {
    match value {
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

