//! Taskbar click failover: cycle ACC's persisted failover targets.
//!
//! Plain left-click cycles accounts on the same CLI. Alt+left-click cycles
//! other providers for the selected tile. The helper
//! updates ACC's session registry under the same lock as its tracker so
//! ACC can apply the chosen destination when a quota is exhausted.
#![allow(unused_imports)]

mod registry;
mod targets;
#[cfg(test)]
mod tests;

pub use registry::{CLI_FAILOVER_FIELD, FAILOVER_FIELD, FAILOVER_ON_5H_FIELD, FailoverSchedule, REGISTRY_LOCK_REL, REGISTRY_REL};
pub use targets::{PROVIDER_ACCOUNTS, cycle_failover_targets, default_home, provider_failover_targets, run};
use registry::{next_choice, parse_mode, scoped_choices, store_target, target_tag, usable_cli_account};
use targets::{DestinationScope, available_cli_tags, five_hour_limited_codex_destination, live_source_tag, weekly_restricted_accounts};

use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use serde_json::{json, Value};
use crate::collectors::codex::{
    bound_codex_instance, load_codex_account_registry, tracker_state_dir, CodexAccountInstance,
    TRANSFERRED_SOURCE_SESSION_TAG,
};
