//! Claude Code: OAuth usage endpoint with Claude Code's own credentials.
#![allow(unused_imports)]

mod agent;
mod refresh;
mod windows;
#[cfg(test)]
mod tests;

pub use agent::{CLAUDE_OAUTH_BETA, CLAUDE_UA_FALLBACK_VERSION, CLAUDE_USAGE_URL, claude_is_running, claude_user_agent};
pub use refresh::{CLAUDE_OAUTH_REFRESH_LOCK_NAME, CLAUDE_OAUTH_REFRESH_LOCK_TIMEOUT_SECONDS, claude_refresh_oauth_token};
pub use windows::{collect_claude};
use agent::{DEFAULT_SCOPES, claude_access_token, oauth_client_id, oauth_token_url, version_re};
use refresh::{claude_refresh_lock_path, fresh_access_token, read_credentials, retry_after_seconds, try_flock_exclusive, unlock_fd};
use windows::{claude_windows};

use std::fs::{self, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use regex::Regex;
use serde_json::{json, Value};
use super::util::{now_epoch, to_epoch, to_percent};
use crate::config::CLAUDE_ENDPOINT_MIN_INTERVAL_SECONDS;
use crate::http::{header_ci, HttpError, HttpOpener, HttpRequest, UreqOpener};
use crate::logging;
use crate::snapshot::{carry_last_reading, snapshot, Window};
