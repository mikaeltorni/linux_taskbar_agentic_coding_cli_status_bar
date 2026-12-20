//! Background tmux debug console for the agentic CLI status poller.
#![allow(unused_imports)]

mod runner;
mod console;
mod capture;
#[cfg(test)]
mod tests;

pub use runner::{CAPTURE_DELAY_SECONDS, CLI_COMMANDS, CODEX_STATUS_ATTEMPTS, RealTmux, TmuxRunner, resolve_cli_binary, tmux_available, tmux_console_cli_ids};
pub use console::{CodexConsole, acc_login_console_command, codex_console_instance_id, codex_console_window, console_codex_home, ensure_console, take_codex_console_refresh};
pub use capture::{codex_pane_needs_login, noop_sleep, real_sleep, refresh_and_capture};
use runner::{ACC_CODEX_INSTANCE_ENV, BINARY_FALLBACK_DIRS, WINDOW_ENV, cli_binary_name, cmdline_runs_binary, codex_supports_no_daemon, homes_match, read_proc_age_seconds, read_proc_cmdline, read_proc_environ_var, which, window_env_args};
use console::{CODEX_CONSOLE_REFRESH, CONSOLE_SETTLE_SECONDS, DesiredWindow, auth_json_age_seconds, codex_console_refresh, console_pane_pid, console_started_before_auth, drop_unregistered_codex_windows, is_codex_window, kill_console_window, manual_console_accepts_keys, mark_codex_console_refresh, note_missing_cli, note_waiting_for_auth, recreate_codex_window_if_stale, spawn_acc_login_console, uses_manual_console};
use capture::{CODEX_SIGN_IN_MARKERS, capture_cli_rate_limits, capture_codex_status, capture_pane, codex_pane_accepts_keys, note_codex_sign_in_screen, rate_limit_line, send_codex_usage_menu, send_slash};

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};
use regex::Regex;
use crate::collectors::{codex::load_codex_account_instances, codex_home_authenticated};
use crate::config::slash_command;
use crate::logging;
