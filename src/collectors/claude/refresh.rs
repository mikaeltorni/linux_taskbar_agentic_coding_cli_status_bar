//! OAuth token refresh with lock-file and retry handling.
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

pub const CLAUDE_OAUTH_REFRESH_LOCK_NAME: &str = ".oauth_refresh.lock";

pub const CLAUDE_OAUTH_REFRESH_LOCK_TIMEOUT_SECONDS: f64 = 5.0;

pub fn claude_refresh_lock_path(home: &Path) -> PathBuf {
    home.join(".claude").join(CLAUDE_OAUTH_REFRESH_LOCK_NAME)
}

pub fn try_flock_exclusive(fd: i32) -> bool {
    unsafe { libc::flock(fd, libc::LOCK_EX | libc::LOCK_NB) == 0 }
}

pub fn unlock_fd(fd: i32) {
    unsafe {
        libc::flock(fd, libc::LOCK_UN);
    }
}

/// Read and parse Claude Code's credentials document.
///
/// Parameters:
///   creds_file: path to `~/.claude/.credentials.json`.
///
/// Returns the parsed document, or a human-readable error string.
pub fn read_credentials(creds_file: &Path) -> Result<Value, String> {
    let text =
        fs::read_to_string(creds_file).map_err(|exc| format!("credentials unavailable: {exc}"))?;
    serde_json::from_str(&text).map_err(|exc| format!("credentials unavailable: {exc}"))
}

/// Return the stored access token when it is present and not yet expired.
///
/// Expiry is judged against the wall clock (`now_epoch`), the same clock
/// :func:`claude_access_token` uses, so both agree on whether the credentials
/// file currently holds a usable token; the collector's injectable `now` only
/// drives polling intervals and refresh-token lifetimes.
///
/// Parameters:
///   oauth: the `claudeAiOauth` object from the credentials document.
///
/// Returns the usable access token, or None when it is missing or expired.
pub fn fresh_access_token(oauth: &Value) -> Option<String> {
    let token = oauth.get("accessToken").and_then(Value::as_str)?;
    if token.is_empty() {
        return None;
    }
    match oauth.get("expiresAt").and_then(Value::as_f64) {
        Some(expires_at) if expires_at / 1000.0 < now_epoch() => None,
        _ => Some(token.to_string()),
    }
}

/// Re-read credentials after acquiring the lock.
///
/// Parameters: creds_file - credentials path.
/// Returns: Some((creds, oauth, fresh token)) when the file re-reads.
fn reread_credentials(creds_file: &Path) -> Option<(Value, Value, Option<String>)> {
    let latest = read_credentials(creds_file).ok()?;
    let latest_oauth = latest.get("claudeAiOauth").cloned().unwrap_or(json!({}));
    let fresh = fresh_access_token(&latest_oauth);
    Some((latest, latest_oauth, fresh))
}

/// Apply the refresh payload, write credentials back, and build the result.
///
/// Parameters: creds_file - credentials path; mut creds - credentials object;
///   oauth - oauth object mutated in place; payload - refresh response; now -
///   current time; lock_file - held refresh lock, released on every path.
/// Returns: the (token, subscription, error) result tuple.
fn finish_refresh(
    creds_file: &Path,
    mut creds: Value,
    oauth: &mut Value,
    payload: &Value,
    now: f64,
    lock_file: Option<&std::fs::File>,
) -> (Option<String>, Option<Value>, Option<String>) {
    let unlock = || {
        if let Some(file) = lock_file {
            unlock_fd(file.as_raw_fd());
        }
    };
    let Some(new_access) = payload
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
    else {
        unlock();
        return (
            None,
            oauth.get("subscriptionType").cloned(),
            Some("refresh response missing access_token".into()),
        );
    };
    apply_refresh_payload(oauth, payload, now);
    creds["claudeAiOauth"] = oauth.clone();
    let write_result = write_credentials(creds_file, &creds);
    unlock();
    if let Err(exc) = write_result {
        logging::error(format!("claude oauth refresh write-back failed: {exc}"));
        return (
            Some(new_access),
            oauth.get("subscriptionType").cloned(),
            Some(format!("refresh write-back failed: {exc}")),
        );
    }
    logging::info("claude oauth refresh succeeded; credentials updated");
    (
        Some(new_access),
        oauth.get("subscriptionType").cloned(),
        None,
    )
}

/// Refresh Claude Code's OAuth access token using the stored refresh token.
///
/// A still valid token is returned untouched. An *expired* token is refreshed
/// even while Claude Code is running: sessions launched with a long-lived
/// `CLAUDE_CODE_OAUTH_TOKEN` (Agent Command Center's token file) never rewrite
/// `~/.claude/.credentials.json`, so nothing else would ever renew it and the
/// usage tile would stay frozen forever. The refresh runs under the shared
/// advisory lock, re-reads the credentials once the lock is held (so a token
/// another writer just rotated in is used instead of a stale one), and writes
/// the result back atomically.
///
/// Parameters:
///   home: home directory holding `.claude/.credentials.json`.
///   now: epoch seconds override for tests.
///   opener: HTTP opener override for tests.
///   is_running: predicate reporting whether Claude Code is running.
///   lock_timeout: seconds to wait for the refresh lock.
///
/// Returns `(access token, subscription type, error message)`.
pub fn claude_refresh_oauth_token(
    home: &Path,
    now: Option<f64>,
    opener: Option<&dyn HttpOpener>,
    is_running: Option<&dyn Fn() -> bool>,
    lock_timeout: Option<f64>,
) -> (Option<String>, Option<Value>, Option<String>) {
    let now = now.unwrap_or_else(now_epoch);
    let running = is_running.unwrap_or(&|| claude_is_running(Path::new("/proc")));
    let lock_timeout = lock_timeout.unwrap_or(CLAUDE_OAUTH_REFRESH_LOCK_TIMEOUT_SECONDS);
    let creds_file = home.join(".claude").join(".credentials.json");
    let mut creds: Value = match read_credentials(&creds_file) {
        Ok(value) => value,
        Err(error) => return (None, None, Some(error)),
    };
    let mut oauth = creds.get("claudeAiOauth").cloned().unwrap_or(json!({}));
    if let Some(result) = valid_token_skip(&oauth, running) {
        return result;
    }
    let default_opener = UreqOpener;
    let opener: &dyn HttpOpener = opener.unwrap_or(&default_opener);
    let lock_file = open_refresh_lock(home);
    if let Some(ref file) = lock_file {
        if !wait_for_lock(file, lock_timeout) {
            logging::warn("claude oauth refresh lock timed out");
            return (
                None,
                oauth.get("subscriptionType").cloned(),
                Some("refresh lock timed out".into()),
            );
        }
        // Whoever held the lock (or Claude Code itself) may have refreshed the
        // credentials while we waited; re-read them so we never spend a refresh
        // token that has already been rotated away.
        if let Some((latest, latest_oauth, fresh)) = reread_credentials(&creds_file) {
            if let Some(token) = fresh {
                if let Some(file) = lock_file.as_ref() {
                    unlock_fd(file.as_raw_fd());
                }
                logging::info("claude oauth token already refreshed by another writer");
                return (
                    Some(token),
                    latest_oauth.get("subscriptionType").cloned(),
                    None,
                );
            }
            creds = latest;
            oauth = latest_oauth;
        }
    } else {
        logging::warn("claude oauth refresh lock unavailable");
    }
    let refresh_token = match usable_refresh_token(&oauth, now) {
        Ok(token) => token,
        Err(message) => {
            if let Some(file) = lock_file.as_ref() {
                unlock_fd(file.as_raw_fd());
            }
            return (None, oauth.get("subscriptionType").cloned(), Some(message));
        }
    };
    let scopes = oauth_scopes(&oauth);
    let request = build_refresh_request(home, &refresh_token, &scopes);
    logging::info("claude oauth access token expired; refreshing");
    let payload = match call_refresh(opener, &request) {
        Ok(payload) => payload,
        Err(message) => {
            if let Some(file) = lock_file.as_ref() {
                unlock_fd(file.as_raw_fd());
            }
            return (None, oauth.get("subscriptionType").cloned(), Some(message));
        }
    };
    finish_refresh(&creds_file, creds, &mut oauth, &payload, now, lock_file.as_ref())
}

/// Return the early result when the stored access token is still valid.
///
/// Parameters: oauth - stored oauth object; running - is-running predicate.
/// Returns: Some(result) when the refresh is skipped with a valid token.
fn valid_token_skip(
    oauth: &Value,
    running: &dyn Fn() -> bool,
) -> Option<(Option<String>, Option<Value>, Option<String>)> {
    if running() {
        if let Some(token) = fresh_access_token(oauth) {
            logging::info("claude oauth token still valid; refresh skipped");
            return Some((Some(token), oauth.get("subscriptionType").cloned(), None));
        }
    }
    None
}

/// Open the oauth refresh lock file, creating its directory if needed.
///
/// Parameters: home - account home.
/// Returns: the opened lock file, or None when it cannot be opened.
fn open_refresh_lock(home: &Path) -> Option<std::fs::File> {
    let lock_path = claude_refresh_lock_path(home);
    let _ = fs::create_dir_all(lock_path.parent().unwrap_or(Path::new(".")));
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .open(&lock_path)
        .ok()
}

/// Wait for the exclusive refresh lock until the deadline.
///
/// Parameters: file - lock file; lock_timeout - seconds to wait.
/// Returns: true when the lock was acquired, false on timeout.
fn wait_for_lock(file: &std::fs::File, lock_timeout: f64) -> bool {
    let fd = file.as_raw_fd();
    let deadline = Instant::now() + Duration::from_secs_f64(lock_timeout);
    loop {
        if try_flock_exclusive(fd) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Validate the stored refresh token and expiry.
///
/// Parameters: oauth - stored oauth object; now - current time.
/// Returns: the refresh token, or the rejection message.
fn usable_refresh_token(oauth: &Value, now: f64) -> Result<String, String> {
    let Some(refresh_token) = oauth
        .get("refreshToken")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
        .map(str::to_string)
    else {
        return Err("no refresh token in credentials".into());
    };
    if let Some(refresh_expires_at) = oauth.get("refreshTokenExpiresAt").and_then(Value::as_f64) {
        if refresh_expires_at / 1000.0 < now {
            return Err("refresh token expired".into());
        }
    }
    Ok(refresh_token)
}

/// Collect the oauth scopes, defaulting to the standard scope list.
///
/// Parameters: oauth - stored oauth object.
/// Returns: the scope strings to request.
fn oauth_scopes(oauth: &Value) -> Vec<String> {
    match oauth.get("scopes").and_then(Value::as_array) {
        Some(list) if !list.is_empty() => list
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        _ => DEFAULT_SCOPES.iter().map(|s| (*s).to_string()).collect(),
    }
}

/// Build the token-refresh HTTP request.
///
/// Parameters: home - account home; refresh_token - refresh token; scopes -
///   requested scopes.
/// Returns: the POST request for the oauth token endpoint.
fn build_refresh_request(home: &Path, refresh_token: &str, scopes: &[String]) -> HttpRequest {
    let body = json!({
        "grant_type": "refresh_token",
        "refresh_token": refresh_token,
        "client_id": oauth_client_id(),
        "scope": scopes.join(" "),
    });
    HttpRequest {
        url: oauth_token_url(),
        method: "POST".into(),
        headers: vec![
            ("Content-Type".into(), "application/json".into()),
            ("Accept".into(), "application/json".into()),
            ("User-Agent".into(), claude_user_agent(home)),
            ("anthropic-beta".into(), CLAUDE_OAUTH_BETA.into()),
        ],
        body: Some(serde_json::to_vec(&body).unwrap_or_default()),
        timeout: Duration::from_secs(15),
    }
}

/// Send the token-refresh request and parse the JSON payload.
///
/// Parameters: opener - HTTP opener; request - refresh request.
/// Returns: the parsed payload, or the rejection message.
fn call_refresh(opener: &dyn HttpOpener, request: &HttpRequest) -> Result<Value, String> {
    match opener.open(request) {
        Ok(response) => match serde_json::from_str::<Value>(&response.text()) {
            Ok(v) => Ok(v),
            Err(exc) => {
                logging::error(format!("claude oauth refresh failed: {exc}"));
                Err(format!("refresh failed: {exc}"))
            }
        },
        Err(exc) => {
            if let Some(status) = exc.status {
                let body_text: String = String::from_utf8_lossy(&exc.body)
                    .chars()
                    .take(200)
                    .collect();
                logging::error(format!("claude oauth refresh HTTP {status}: {body_text}"));
                Err(format!("refresh HTTP {status}"))
            } else {
                logging::error(format!("claude oauth refresh failed: {exc}"));
                Err(format!("refresh failed: {exc}"))
            }
        }
    }
}

/// Apply a successful refresh payload onto the stored oauth object.
///
/// Parameters: oauth - oauth object mutated in place; payload - refresh
///   response; now - current time.
/// Returns: none.
fn apply_refresh_payload(oauth: &mut Value, payload: &Value, now: f64) {
    if let Some(new_access) = payload.get("access_token").and_then(Value::as_str) {
        oauth["accessToken"] = json!(new_access);
    }
    if let Some(new_refresh) = payload.get("refresh_token").and_then(Value::as_str) {
        if !new_refresh.is_empty() {
            oauth["refreshToken"] = json!(new_refresh);
        }
    }
    if let Some(expires_in) = payload.get("expires_in").and_then(Value::as_f64) {
        oauth["expiresAt"] = json!(((now + expires_in) * 1000.0) as i64);
    }
    if let Some(refresh_expires_in) = payload
        .get("refresh_token_expires_in")
        .and_then(Value::as_f64)
    {
        oauth["refreshTokenExpiresAt"] = json!(((now + refresh_expires_in) * 1000.0) as i64);
    }
}

/// Atomically write the credentials file.
///
/// Parameters: creds_file - credentials path; creds - credentials object.
/// Returns: the io result of the write-back.
fn write_credentials(creds_file: &Path, creds: &Value) -> std::io::Result<()> {
    if let Some(parent) = creds_file.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = creds_file.with_file_name(".credentials.tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        serde_json::to_writer_pretty(&mut file, creds)?;
    }
    let mode = fs::metadata(creds_file).map(|m| m.permissions()).ok();
    if let Some(perms) = mode {
        let _ = fs::set_permissions(&tmp, perms);
    } else {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, creds_file)?;
    Ok(())
}


pub fn retry_after_seconds(exc: &HttpError, fallback: f64) -> f64 {
    header_ci(&exc.headers, "Retry-After")
        .filter(|v| v.chars().all(|c| c.is_ascii_digit()))
        .and_then(|v| v.parse().ok())
        .unwrap_or(fallback)
}
