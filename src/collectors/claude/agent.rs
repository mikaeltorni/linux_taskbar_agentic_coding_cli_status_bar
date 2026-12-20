//! Claude Code endpoint URLs, OAuth client info, and user-agent/is-running detection.
#![allow(unused_imports)]
use std::fs::{self, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use regex::Regex;
use serde_json::{json, Value};
use super::super::util::{now_epoch, to_epoch, to_percent};
use crate::config::CLAUDE_ENDPOINT_MIN_INTERVAL_SECONDS;
use crate::http::{header_ci, HttpError, HttpOpener, HttpRequest, UreqOpener};
use crate::logging;
use crate::snapshot::{carry_last_reading, snapshot, Window};
use super::*;

pub const CLAUDE_USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";

pub const CLAUDE_OAUTH_BETA: &str = "oauth-2025-04-20";

pub const CLAUDE_UA_FALLBACK_VERSION: &str = "2.0.0";

pub fn oauth_token_url() -> String {
    std::env::var("CLAUDE_CODE_OAUTH_TOKEN_URL")
        .unwrap_or_else(|_| "https://api.anthropic.com/v1/oauth/token".into())
}

pub fn oauth_client_id() -> String {
    std::env::var("CLAUDE_CODE_OAUTH_CLIENT_ID")
        .unwrap_or_else(|_| "9d1c250a-e61b-44d9-88ed-5944d1962f5e".into())
}

pub const DEFAULT_SCOPES: &[&str] = &[
    "user:file_upload",
    "user:inference",
    "user:mcp_servers",
    "user:profile",
    "user:sessions:claude_code",
];

pub fn version_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[0-9][0-9A-Za-z_.-]*$").unwrap())
}

/// Return the `claude-code/<version>` User-Agent the endpoint expects.
pub fn claude_user_agent(home: &Path) -> String {
    for candidate in [
        home.join(".local")
            .join("state")
            .join("claude")
            .join("latest-version"),
        home.join(".claude").join("version"),
    ] {
        if let Ok(version) = fs::read_to_string(&candidate) {
            let version = version.trim();
            if version_re().is_match(version) {
                return format!("claude-code/{version}");
            }
        }
    }
    let installed = home.join(".local").join("bin").join("claude");
    if let Ok(resolved) = fs::canonicalize(&installed) {
        if let Some(version) = resolved.file_name().and_then(|n| n.to_str()) {
            if version_re().is_match(version) {
                return format!("claude-code/{version}");
            }
        }
    }
    format!("claude-code/{CLAUDE_UA_FALLBACK_VERSION}")
}

pub fn claude_access_token(home: &Path) -> (Option<String>, Option<Value>, Option<String>) {
    let creds_file = home.join(".claude").join(".credentials.json");
    let creds: Value = match fs::read_to_string(&creds_file) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(exc) => return (None, None, Some(format!("credentials unavailable: {exc}"))),
        },
        Err(exc) => return (None, None, Some(format!("credentials unavailable: {exc}"))),
    };
    let oauth = creds.get("claudeAiOauth").cloned().unwrap_or(json!({}));
    let token = oauth.get("accessToken").and_then(Value::as_str);
    if token.map(str::is_empty).unwrap_or(true) {
        return (
            None,
            oauth.get("subscriptionType").cloned(),
            Some("no accessToken in credentials".into()),
        );
    }
    if let Some(expires_at) = oauth.get("expiresAt").and_then(Value::as_f64) {
        if expires_at / 1000.0 < now_epoch() {
            return (
                None,
                oauth.get("subscriptionType").cloned(),
                Some("access token expired".into()),
            );
        }
    }
    (
        token.map(str::to_string),
        oauth.get("subscriptionType").cloned(),
        None,
    )
}

/// Return True when a Claude Code process appears to be running.
pub fn claude_is_running(proc_root: &Path) -> bool {
    let entries = match fs::read_dir(proc_root) {
        Ok(entries) => entries,
        Err(_) => return false,
    };
    for entry in entries.filter_map(|e| e.ok()) {
        if !entry
            .file_name()
            .to_string_lossy()
            .chars()
            .all(|c| c.is_ascii_digit())
        {
            continue;
        }
        let raw = match fs::read(entry.path().join("cmdline")) {
            Ok(raw) => raw,
            Err(_) => continue,
        };
        if raw.is_empty() {
            continue;
        }
        for part in raw.split(|b| *b == 0) {
            if part.is_empty() {
                continue;
            }
            let arg = String::from_utf8_lossy(part);
            let base = Path::new(arg.as_ref())
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            if base == "claude" {
                return true;
            }
            if base == "cli.js" && arg.contains("claude-code") {
                return true;
            }
        }
    }
    false
}
