//! Per-CLI collection: headless collectors merged with live tmux panes.
#![allow(unused_imports)]

mod grok;
mod headless;
mod tmux;
mod pane;
mod collect;
mod console;

pub use grok::{collect_grok_cli, resolve_grok_snapshot};
pub use headless::{collect_headless};
pub use pane::{merge_cli_pane};
pub use collect::{collect_cli};
use grok::{carry_grok_pane_reading, grok_pane_snapshot, grok_tmux_wanted, save_grok_pane_if_windows};
use headless::{collect_claude_headless, collect_cli_headless_snapshot, headless_fetch_interval};
use tmux::{tmux_enabled, tmux_session};
use pane::{apply_pane_reset_counts, apply_pane_windows, collect_prior_reset_metadata, pane_has_windows, pane_should_apply};
use collect::{finalize_cli_snapshot, prepare_cli_snapshot};
use console::{cli_tmux_wanted, collect_endpoint_marks, console_tmux_plan, drop_recreated_console_pane_captures, merge_console_pane, refresh_all_consoles, refresh_console_pane, request_live_pane, reuse_saved_pane};

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use serde_json::{json, Value};
use crate::collectors::codex::refresh_codex_reset_counts;
use crate::collectors::codex_reset_credits::read_codex_rate_limit_metadata;
use crate::collectors::openrouter::OpenRouterFetch;
use crate::collectors::{
    codex_home_authenticated, codex_status_send_failed, collect_claude, collect_codex_accounts,
    collect_codex_reset_forecast, collect_cursor, collect_grok, collect_opencode_go,
    collect_antigravity, collect_opencode_free, collect_openrouter, collect_vibe, load_codex_account_registry, parse_pane, selected_codex_home,
};
use crate::config::{
    load_config, slash_command, state_dir, CLI_IDS, CODEX_RESET_FORECAST_STALE_AFTER_SECONDS,
};
use crate::http::HttpOpener;
use crate::logging;
use crate::snapshot::{carry_last_reading, carry_reset_metadata};
use crate::tmux::{
    codex_console_window, console_codex_home, ensure_console, real_sleep, refresh_and_capture,
    resolve_cli_binary, take_codex_console_refresh, tmux_available, tmux_console_cli_ids,
    CodexConsole, RealTmux, TmuxRunner,
};
use super::*;
