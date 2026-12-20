//! TmuxRunner trait, real tmux invocation, and CLI binary resolution.
#![allow(unused_imports)]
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
use super::*;

pub const CAPTURE_DELAY_SECONDS: f64 = 4.0;

pub const CODEX_STATUS_ATTEMPTS: usize = 3;

pub const CLI_COMMANDS: &[(&str, &str)] = &[
    ("codex", "codex"),
    ("claude_code", "claude"),
    ("grok", "grok"),
    ("opencode_go", "opencode"),
];

pub const WINDOW_ENV: &[&str] = &[
    "ATTS_SUPPRESS_ANNOUNCEMENTS=1",
    "CODEX_AGENT_SKIP_TRACKER=1",
];

/// ACC environment variable naming the Codex account a launch belongs to.
pub const ACC_CODEX_INSTANCE_ENV: &str = "ACC_CODEX_INSTANCE";

pub const BINARY_FALLBACK_DIRS: &[&str] = &[".local/bin", ".grok/bin", ".codex/bin", ".opencode/bin"];

pub fn cli_binary_name(cli_id: &str) -> Option<&'static str> {
    CLI_COMMANDS
        .iter()
        .find(|(id, _)| *id == cli_id)
        .map(|(_, bin)| *bin)
}

/// Return the subset of `cli_ids` that own a tmux debug-console window.
pub fn tmux_console_cli_ids(cli_ids: &[String]) -> Vec<String> {
    cli_ids
        .iter()
        .filter(|id| cli_binary_name(id).is_some())
        .cloned()
        .collect()
}

/// Trait wrapping tmux subprocess calls so tests can inject a fake.
pub trait TmuxRunner: Send + Sync {
    fn run(&self, args: &[String]) -> (i32, String, String);

    /// Read `CODEX_HOME` from a pane process. `new-window -e` puts the
    /// variable on the child, not on `tmux show-environment`.
    fn process_codex_home(&self, pid: &str) -> Option<String> {
        read_proc_environ_var(pid, "CODEX_HOME")
    }

    /// Seconds since a pane process started, or None when the pid is gone.
    fn process_age_seconds(&self, pid: &str) -> Option<f64> {
        read_proc_age_seconds(pid)
    }

    /// Nul-separated `/proc/<pid>/cmdline` of a pane process.
    fn process_cmdline(&self, pid: &str) -> Option<String> {
        read_proc_cmdline(pid)
    }

    /// Ask ACC to open the press-Enter login console for one Codex account.
    ///
    /// The default does nothing, so test runners can never open a terminal;
    /// only [`RealTmux`] launches ACC.
    ///
    /// Parameters: self - runner; instance_id - ACC Codex instance id.
    /// Returns: true when a request was sent.
    fn request_codex_login_console(&self, instance_id: i64) -> bool {
        println!("self=TmuxRunner instance_id={instance_id}");
        println!("false");
        false
    }
}

/// Production tmux runner.
pub struct RealTmux;

impl TmuxRunner for RealTmux {
    fn run(&self, args: &[String]) -> (i32, String, String) {
        let output = Command::new("tmux").args(args).output();
        match output {
            Ok(Output {
                status,
                stdout,
                stderr,
            }) => (
                status.code().unwrap_or(1),
                String::from_utf8_lossy(&stdout).into_owned(),
                String::from_utf8_lossy(&stderr).into_owned(),
            ),
            Err(exc) => (1, String::new(), exc.to_string()),
        }
    }

    fn request_codex_login_console(&self, instance_id: i64) -> bool {
        println!("self=RealTmux instance_id={instance_id}");
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let requested = spawn_acc_login_console(&home, instance_id);
        println!("{requested}");
        requested
    }
}

pub fn which(binary: &str) -> Option<PathBuf> {
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(':') {
            let candidate = Path::new(dir).join(binary);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Return whether the tmux binary is installed.
pub fn tmux_available() -> bool {
    which("tmux").is_some()
}

/// Return the absolute path of a CLI's binary, or None when missing.
pub fn resolve_cli_binary(cli_id: &str, home: &Path) -> Option<PathBuf> {
    let binary = cli_binary_name(cli_id)?;
    // The user-managed CLI is updated by the setup repository. systemd's PATH
    // can still prefer an obsolete global npm install with a different /usage.
    if cli_id == "codex" {
        let managed = home.join(".local/share/linux_codex_claude_code_setup/npm/bin/codex");
        if managed.is_file() {
            return Some(managed);
        }
    }
    if let Some(found) = which(binary) {
        return Some(found);
    }
    for rel in BINARY_FALLBACK_DIRS {
        let candidate = home.join(rel).join(binary);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Newer Codex builds need this mode when the optional shared daemon package
/// is absent. Probe the installed binary so older builds keep their CLI syntax.
pub fn codex_supports_no_daemon(binary: &Path) -> bool {
    match Command::new(binary).arg("--help").output() {
        Ok(output) if output.status.success() => {
            String::from_utf8_lossy(&output.stdout).contains("--no-daemon")
        }
        Ok(_) => false,
        Err(error) => {
            logging::warn(format!("cannot probe Codex console options: {error}"));
            false
        }
    }
}

/// Build the `-e VAR=value` arguments a console window is created with.
///
/// The `codex` launcher hands the run to ACC, which re-exports `CODEX_HOME`
/// for the *selected* account.  Passing `ACC_CODEX_INSTANCE` pins the account
/// the launcher resolves, so a console keeps the login it was created for
/// instead of drifting to the selection and being torn down every tick.
pub fn window_env_args(
    cli_id: &str,
    codex_home: Option<&Path>,
    instance_id: Option<i64>,
) -> Vec<String> {
    let mut args = Vec::new();
    for var in WINDOW_ENV {
        args.push("-e".into());
        args.push((*var).into());
    }
    if cli_id == "codex" {
        if let Some(home) = codex_home {
            args.push("-e".into());
            args.push(format!("CODEX_HOME={}", home.display()));
        }
        if let Some(id) = instance_id {
            args.push("-e".into());
            args.push(format!("{ACC_CODEX_INSTANCE_ENV}={id}"));
        }
    }
    args
}

/// Parse `/proc/<pid>/environ` for `key`. Returns None when the pid is
/// gone or the variable is missing.
pub fn read_proc_environ_var(pid: &str, key: &str) -> Option<String> {
    if !pid.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let bytes = fs::read(format!("/proc/{pid}/environ")).ok()?;
    let prefix = format!("{key}=");
    bytes
        .split(|b| *b == 0)
        .filter_map(|chunk| std::str::from_utf8(chunk).ok())
        .find_map(|entry| entry.strip_prefix(&prefix).map(str::to_string))
}

/// Return how long a process has been running, from `/proc/<pid>`.
///
/// The kernel stamps the directory with the process start time, so its mtime
/// dates the pane without parsing clock ticks.
///
/// Args:
///     pid: Process id as printed by tmux.
///
/// Returns:
///     Age in seconds, or None when the pid is gone or unreadable.
pub fn read_proc_age_seconds(pid: &str) -> Option<f64> {
    if !pid.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let started = fs::metadata(format!("/proc/{pid}")).ok()?.modified().ok()?;
    SystemTime::now()
        .duration_since(started)
        .ok()
        .map(|age| age.as_secs_f64())
}

pub fn homes_match(left: &str, right: &Path) -> bool {
    Path::new(left) == right
}

/// Recognize a Codex launcher or its installed native payload in a pane command line.
///
/// Parameters: cmdline - NUL-separated pane argv; binary - resolved Codex launcher path.
/// Returns: true for the launcher, its sibling codex-native, or their canonical targets.
/// Missing cmdlines are handled by the caller before this classification.
pub fn cmdline_runs_binary(cmdline: &str, binary: &Path) -> bool {
    println!("cmdline={cmdline:?} binary={}", binary.display());
    // The managed hook launcher execs codex-native; npm payloads can in turn
    // exec a vendor binary behind a symlink. Both are the current runtime.
    let native = binary.with_file_name("codex-native");
    let mut paths = vec![binary.to_path_buf()];
    if native.is_file() {
        paths.push(native);
    }
    for path in paths.clone() {
        if let Ok(canonical) = path.canonicalize() {
            paths.push(canonical);
        }
    }
    let result = cmdline
        .split('\0')
        .any(|arg| !arg.is_empty() && paths.iter().any(|path| Path::new(arg) == path));
    println!("{result}");
    result
}

pub fn read_proc_cmdline(pid: &str) -> Option<String> {
    if !pid.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let bytes = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    if bytes.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}
