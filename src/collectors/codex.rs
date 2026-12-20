//! Codex collector: `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`.
#![allow(unused_imports)]

mod accounts;
mod credits;
mod labels;
mod failover;
#[cfg(test)]
mod tests;

pub use accounts::{CODEX_INSTANCES_FILE, CODEX_TRACKER_STATE_DIR, CodexAccountInstance, codex_home_authenticated, collect_codex, collect_codex_accounts, collect_codex_at, load_codex_account_instances, load_codex_account_registry, selected_codex_home, tracker_state_dir};
pub use credits::{CODEX_RESET_CREDITS_MIN_INTERVAL_SECONDS, CODEX_SAME_RESET_TOLERANCE_SECONDS, CODEX_SCAN_DAYS, credit_block_phrase, refresh_codex_reset_counts};
pub use labels::{codex_window_label};
pub use failover::{TRANSFERRED_SOURCE_SESSION_TAG, bound_codex_instance, codex_failover_targets};
use accounts::{instance_snapshot, last_account_registry, last_instance_by_id};
use credits::{Candidate, codex_last_rate_limits, codex_rollover_read_due, credit_state, file_mtime, recent_rollouts, walk_day_dirs};
use labels::{WINDOW_DURATION_LABELS};
use failover::{is_badge_tag, parse_failover_target};

use std::collections::{HashMap, HashSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use serde_json::{json, Value};
use super::util::{now_epoch, tail_lines, to_epoch, to_percent, TAIL_READ_BYTES};
use crate::logging;
use crate::snapshot::{carry_last_reading, carry_reset_metadata, snapshot, Window};
use crate::failover_click::{FailoverSchedule, FAILOVER_ON_5H_FIELD};
