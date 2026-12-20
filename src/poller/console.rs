//! Codex console target selection for live pane refreshes.
#![allow(unused_imports)]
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

pub fn do_refresh_and_capture(
    session: &str,
    cli_id: &str,
    window: &str,
    hooks: &PollHooks,
) -> Option<String> {
    let sleeper = hooks
        .sleeper
        .clone()
        .unwrap_or_else(|| Arc::new(real_sleep));
    if let Some(tmux) = &hooks.tmux {
        refresh_and_capture(session, cli_id, window, sleeper.as_ref(), tmux.as_ref())
    } else {
        refresh_and_capture(session, cli_id, window, sleeper.as_ref(), &RealTmux)
    }
}

/// Return the console window every registered Codex account should own.
///
/// One window per ACC login keeps both accounts' `/status` readings live, so
/// the panel shows every instance's 5h limit rather than only the selected
/// one's. Installs without a registry keep the single historical `codex`
/// window on `~/.codex`.
pub fn codex_console_plan(home: &Path) -> Vec<CodexConsole> {
    let (rows, _) = load_codex_account_registry(home);
    if rows.is_empty() {
        let default_home = selected_codex_home(home);
        if !codex_home_authenticated(&default_home) {
            logging::debug("skipping Codex debug console until the default home finishes login");
            return Vec::new();
        }
        return vec![CodexConsole {
            window: codex_console_window(1),
            home: default_home,
            instance_id: None,
        }];
    }
    rows.into_iter()
        .filter(|row| {
            let ready = codex_home_authenticated(&row.home);
            if !ready {
                logging::debug(format!(
                    "skipping Codex debug console for instance {} until login finishes",
                    row.id
                ));
            }
            ready
        })
        .map(|row| CodexConsole {
            window: codex_console_window(row.id),
            home: row.home,
            instance_id: Some(row.id),
        })
        .collect()
}

/// One CLI console window and the account it is expected to be logged into.
pub struct ConsoleTarget {
    /// tmux window name.
    pub window: String,
    /// ACC Codex instance id this window reports for, when there is one.
    pub instance_id: Option<i64>,
    /// `CODEX_HOME` the window should be running.
    pub home: Option<PathBuf>,
}

/// Return every console window that reports for one CLI.
///
/// Non-Codex CLIs have a single login and so a single window. Codex gets one
/// window per ACC-registered account, which is what lets both logins publish
/// their own 5h limits on the same tick — including right after a reboot, when
/// no account has a rollout newer than the boot.
///
/// Args:
///     cli_id: CLI being polled.
///     snapshot: Headless reading, carrying `instances` for Codex.
///     home: User home used to resolve the default Codex login.
///
/// Returns:
///     Console targets in instance order.
pub fn console_targets(cli_id: &str, snapshot: &Value, home: &Path) -> Vec<ConsoleTarget> {
    if cli_id != "codex" {
        return vec![ConsoleTarget {
            window: cli_id.to_string(),
            instance_id: None,
            home: None,
        }];
    }
    let rows = snapshot.get("instances").and_then(Value::as_array);
    let Some(rows) = rows.filter(|rows| !rows.is_empty()) else {
        return vec![ConsoleTarget {
            window: codex_console_window(1),
            instance_id: None,
            home: Some(selected_codex_home(home)),
        }];
    };
    rows.iter()
        .filter_map(|row| {
            let id = row.get("id").and_then(Value::as_i64)?;
            Some(ConsoleTarget {
                window: codex_console_window(id),
                instance_id: Some(id),
                home: row.get("home").and_then(Value::as_str).map(PathBuf::from),
            })
        })
        .collect()
}

/// Return when this console's account last had a pane capture applied.
pub fn console_pane_checked_at(last: Option<&Value>, instance_id: Option<i64>) -> f64 {
    let top_level = || {
        last.and_then(|l| l.get("pane_checked_at").and_then(Value::as_f64))
            .unwrap_or(0.0)
    };
    let Some(instance_id) = instance_id else {
        return top_level();
    };
    last.and_then(|l| l.get("instances"))
        .and_then(Value::as_array)
        .and_then(|rows| {
            rows.iter()
                .find(|row| row.get("id").and_then(Value::as_i64) == Some(instance_id))
        })
        .and_then(|row| row.get("pane_checked_at").and_then(Value::as_f64))
        .unwrap_or(0.0)
}

/// Read the `CODEX_HOME` a console window is logged into.
pub fn console_home_of(hooks: &PollHooks, session: &str, window: &str) -> Option<String> {
    match &hooks.tmux {
        Some(tmux) => console_codex_home(tmux.as_ref(), session, window),
        None => console_codex_home(&RealTmux, session, window),
    }
}
