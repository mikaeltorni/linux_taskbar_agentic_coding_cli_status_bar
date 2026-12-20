//! Codex debug-console window lifecycle (create, reconcile, close).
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

/// Seconds a freshly started console pane is left alone before it is judged.
///
/// A pane younger than this is still walking its launcher exec chain, so its
/// environment is not yet the login the window will run.
pub const CONSOLE_SETTLE_SECONDS: f64 = 45.0;

/// Codex debug windows recreated since the last poll, by window name.
///
/// Each ACC account owns its own console window, so the pending set names the
/// windows whose next poll must capture `/status` instead of trusting the pane
/// text left behind by the login that window used to run.
pub static CODEX_CONSOLE_REFRESH: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

pub fn codex_console_refresh() -> &'static Mutex<HashSet<String>> {
    CODEX_CONSOLE_REFRESH.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Return and clear the Codex console windows that need an immediate `/status`.
pub fn take_codex_console_refresh() -> HashSet<String> {
    let mut pending = codex_console_refresh()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    std::mem::take(&mut *pending)
}

pub fn mark_codex_console_refresh(window: &str) {
    codex_console_refresh()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(window.to_string());
}

/// One window the console session should end up with.
pub struct DesiredWindow {
    /// tmux window name.
    pub window: String,
    /// CLI the window runs.
    pub cli_id: String,
    /// `CODEX_HOME` for Codex windows tied to an ACC account.
    pub codex_home: Option<PathBuf>,
    /// ACC registry instance id for Codex windows.
    pub instance_id: Option<i64>,
}

/// One ACC Codex account's debug console window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodexConsole {
    /// tmux window name, unique per account.
    pub window: String,
    /// `CODEX_HOME` the window's `codex` process runs with.
    pub home: PathBuf,
    /// ACC registry instance id, exported so the launcher keeps this account.
    pub instance_id: Option<i64>,
}

/// Return the console window name that belongs to an ACC Codex instance.
///
/// Instance 1 keeps the historical `codex` window so single-account installs
/// are untouched; every extra login gets `codex-<id>`. Names are derived from
/// the instance id rather than the selection, so switching accounts never
/// rebuilds a window and both logins stay monitored at the same time.
pub fn codex_console_window(instance_id: i64) -> String {
    if instance_id <= 1 {
        "codex".to_string()
    } else {
        format!("codex-{instance_id}")
    }
}

/// Return whether a tmux window name belongs to a Codex debug console.
pub fn is_codex_window(window: &str) -> bool {
    window == "codex"
        || window
            .strip_prefix("codex-")
            .is_some_and(|id| !id.is_empty() && id.chars().all(|ch| ch.is_ascii_digit()))
}

/// Return the ACC command that opens one account's login console.
///
/// Parameters: home - user home holding `.local/bin/acc`; instance_id - ACC
///     Codex instance id.
/// Returns: the argv of `acc ca instance login N`.
pub fn acc_login_console_command(home: &Path, instance_id: i64) -> Vec<String> {
    println!("home={} instance_id={instance_id}", home.display());
    let argv = vec![
        home.join(".local/bin/acc").to_string_lossy().into_owned(),
        "ca".into(),
        "instance".into(),
        "login".into(),
        instance_id.to_string(),
    ];
    println!("{argv:?}");
    argv
}

/// Launch `acc ca instance login N` for an explicitly configured multi-account setup.
///
/// ACC keeps one console per account, so a repeated request reuses it.
///
/// Parameters: home - user home; instance_id - ACC Codex instance id.
/// Returns: true when the ACC command started.
pub fn spawn_acc_login_console(home: &Path, instance_id: i64) -> bool {
    println!("home={} instance_id={instance_id}", home.display());
    let accounts = load_codex_account_instances(home);
    let has_multiple_accounts = accounts
        .iter()
        .find(|account| account.id == instance_id)
        .is_some_and(|target| {
            accounts
                .iter()
                .any(|account| account.id != target.id && account.home != target.home)
        });
    if !has_multiple_accounts {
        println!("false");
        return false;
    }
    let argv = acc_login_console_command(home, instance_id);
    if !Path::new(&argv[0]).is_file() {
        logging::warn(format!(
            "cannot open a Codex login console for instance {instance_id}: {} is missing",
            argv[0]
        ));
        println!("false");
        return false;
    }
    let started = match Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            logging::info(format!(
                "asked ACC to open the Codex login console for instance {instance_id}"
            ));
            true
        }
        Err(error) => {
            logging::warn(format!(
                "cannot open a Codex login console for instance {instance_id}: {error}"
            ));
            false
        }
    };
    println!("{started}");
    started
}

/// Return the ACC instance id a Codex console window reports for.
///
/// Parameters: window - console window name (`codex` or `codex-<id>`).
/// Returns: the instance id, or None for a non-Codex window name.
pub fn codex_console_instance_id(window: &str) -> Option<i64> {
    println!("window={window}");
    let instance_id = if window == "codex" {
        Some(1)
    } else {
        window
            .strip_prefix("codex-")
            .filter(|id| !id.is_empty() && id.chars().all(|ch| ch.is_ascii_digit()))
            .and_then(|id| id.parse().ok())
    };
    println!("{instance_id:?}");
    instance_id
}

/// Return the `CODEX_HOME` the tmux debug console is currently logged into.
///
/// Read straight from the console process environment, so the reading is the
/// account identity itself rather than a guess from usage numbers.
///
/// Args:
///     tmux: Runner used to query the console session.
///     session: Detached console session name.
///     window: Console window name, one per ACC account.
///
/// Returns:
///     The console pane's `CODEX_HOME`, or None when the window or the
///     variable is missing.
pub fn console_codex_home(tmux: &dyn TmuxRunner, session: &str, window: &str) -> Option<String> {
    let pid = console_pane_pid(tmux, session, window)?;
    tmux.process_codex_home(&pid)
}

/// Return the pid of a console window's first pane, or None when it is gone.
pub fn console_pane_pid(tmux: &dyn TmuxRunner, session: &str, window: &str) -> Option<String> {
    let result = tmux.run(&[
        "list-panes".into(),
        "-t".into(),
        format!("{session}:{window}"),
        "-F".into(),
        "#{pane_pid}".into(),
    ]);
    if result.0 != 0 {
        return None;
    }
    let pid = result.1.trim().lines().next()?.trim();
    if pid.is_empty() {
        return None;
    }
    Some(pid.to_string())
}

/// Kill a Codex debug window when it is logged into a different ACC instance
/// or still running an older `codex` binary than the poller would launch.
pub fn recreate_codex_window_if_stale(
    session: &str,
    existing: &mut HashSet<String>,
    tmux: &dyn TmuxRunner,
    window: &str,
    desired_home: &Path,
    desired_binary: Option<&Path>,
) {
    if !existing.contains(window) {
        return;
    }
    let Some(pid) = console_pane_pid(tmux, session, window) else {
        return;
    };
    let current = tmux.process_codex_home(&pid);
    let home_ok = current
        .as_deref()
        .is_some_and(|home| homes_match(home, desired_home));
    let binary_ok = match (desired_binary, tmux.process_cmdline(&pid)) {
        (Some(binary), Some(cmd)) => cmdline_runs_binary(&cmd, binary),
        _ => true,
    };
    if home_ok && binary_ok {
        if console_started_before_auth(tmux, &pid, desired_home) {
            logging::info(format!(
                "recreating Codex debug console {window}; login finished after the pane started"
            ));
            if !kill_console_window(session, tmux, window) {
                return;
            }
            existing.remove(window);
            mark_codex_console_refresh(window);
        }
        return;
    }
    // The launcher execs through wrapper processes before the CLI settles on
    // its final environment, so a young pane can still be reading the pre-exec
    // value.  Rebuilding it then would restart that wait every tick and the
    // account would never live long enough to answer `/status`.
    if tmux
        .process_age_seconds(&pid)
        .is_some_and(|age| age < CONSOLE_SETTLE_SECONDS)
    {
        logging::debug(format!(
            "Codex debug console {window} is still starting; leaving it to settle"
        ));
        return;
    }
    if !binary_ok {
        logging::info(format!(
            "recreating Codex debug console {window} with {} (pane still on an older binary)",
            desired_binary
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "codex".into())
        ));
    } else {
        logging::info(format!(
            "recreating Codex debug console {window} with CODEX_HOME={} (was {})",
            desired_home.display(),
            current.as_deref().unwrap_or("unset")
        ));
    }
    if !kill_console_window(session, tmux, window) {
        return;
    }
    existing.remove(window);
    mark_codex_console_refresh(window);
}

/// Kill one console window, reporting whether tmux accepted the request.
pub fn kill_console_window(session: &str, tmux: &dyn TmuxRunner, window: &str) -> bool {
    let killed = tmux.run(&[
        "kill-window".into(),
        "-t".into(),
        format!("{session}:{window}"),
    ]);
    if killed.0 != 0 {
        logging::warn(format!(
            "could not restart Codex debug console {window}: {}",
            killed.2.trim()
        ));
        return false;
    }
    true
}

/// Kill Codex console windows whose ACC account is no longer registered.
///
/// ACC can retire a login while the poller runs. Leaving its window behind
/// would keep a `codex` process alive for an account nothing reads.
pub fn drop_unregistered_codex_windows(
    session: &str,
    existing: &mut HashSet<String>,
    tmux: &dyn TmuxRunner,
    desired: &HashSet<String>,
) {
    let orphans: Vec<String> = existing
        .iter()
        .filter(|window| is_codex_window(window) && !desired.contains(*window))
        .cloned()
        .collect();
    for window in orphans {
        logging::info(format!(
            "closing Codex debug console {window}; its ACC account is no longer registered"
        ));
        if kill_console_window(session, tmux, &window) {
            existing.remove(&window);
        }
    }
}

/// Log a missing CLI binary once per process so the five-second poll loop
/// cannot flood journald.
pub fn note_missing_cli(cli_id: &str) {
    static MISSING: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let mut seen = MISSING
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if seen.insert(cli_id.to_string()) {
        logging::info(format!(
            "cli {cli_id} not installed; skipping console window"
        ));
    }
}

/// Log once per window that a Codex console is waiting on ChatGPT login.
pub fn note_waiting_for_auth(window: &str, home: &Path) {
    static WAITING: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let mut seen = WAITING
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if seen.insert(window.to_string()) {
        logging::info(format!(
            "skipping Codex debug console {window} until {}/auth.json exists",
            home.display()
        ));
    }
}

/// Seconds since ``auth.json`` was written, when the file exists.
pub fn auth_json_age_seconds(home: &Path) -> Option<f64> {
    let modified = fs::metadata(home.join("auth.json")).ok()?.modified().ok()?;
    SystemTime::now()
        .duration_since(modified)
        .ok()
        .map(|age| age.as_secs_f64())
}

/// Return whether a console process started before this home finished login.
///
/// The status-bar ``codex`` TUI opens a browser login when ``auth.json`` is
/// missing. After ACC writes that file the original process stays in the
/// OAuth retry loop, so the pane must be rebuilt onto the authenticated TUI.
pub fn console_started_before_auth(tmux: &dyn TmuxRunner, pid: &str, home: &Path) -> bool {
    let Some(age) = tmux.process_age_seconds(pid) else {
        return false;
    };
    let Some(auth_age) = auth_json_age_seconds(home) else {
        return false;
    };
    auth_age + 1.0 < age
}

/// Ensure the detached console session exists with one window per console.
///
/// `codex_consoles` lists every ACC Codex account and the window that keeps it
/// logged in. Each account owns a window of its own, so `/status` reports both
/// logins on every tick instead of only the selected one. A window still
/// running a different `CODEX_HOME` — after ACC re-registers an account — is
/// recreated, and windows for retired accounts are closed.
///
/// Homes without ``auth.json`` are not started: a bare ``codex`` TUI there
/// opens a ChatGPT login browser every few seconds. After login lands, a
/// console that started beforehand is rebuilt so that loop dies.
///
/// Parameters: session - tmux session name; cli_ids - configured monitoring
///     providers; home - user home; tmux - command runner; available - tmux
///     availability; codex_consoles - account-specific Codex windows.
/// Returns: whether the debug session exists or was created.
pub fn ensure_console(
    session: &str,
    cli_ids: &[String],
    home: &Path,
    tmux: &dyn TmuxRunner,
    available: bool,
    codex_consoles: &[CodexConsole],
) -> bool {
    println!(
        "session={session} cli_ids={cli_ids:?} home={} tmux={tmux:p} available={available} codex_consoles={codex_consoles:?}",
        home.display()
    );
    if !available {
        logging::warn("tmux not installed; console disabled");
        println!("false");
        return false;
    }
    let (mut have_session, mut existing) = session_windows(tmux, session);
    let wants_codex = cli_ids.iter().any(|id| id == "codex");
    // Grok and Claude start in the user's terminal. A detached TUI can initiate
    // interactive authentication before the poller has captured any output.
    let desired = desired_windows(cli_ids, home, codex_consoles, wants_codex);
    if wants_codex {
        reconcile_codex_windows(session, &desired, home, tmux, &mut existing);
        drop_unregistered_codex_windows(session, &mut existing, tmux, &codex_window_set(&desired));
    }
    let mut created_any = have_session;
    for DesiredWindow {
        window,
        cli_id,
        codex_home,
        instance_id,
    } in &desired
    {
        if existing.contains(window) {
            continue;
        }
        match create_console_window(
            tmux,
            session,
            home,
            &mut have_session,
            window,
            cli_id,
            codex_home.as_deref(),
            *instance_id,
        ) {
            Err(()) => {
                println!("false");
                return false;
            }
            Ok(created) => {
                created_any = created_any || created;
                logging::info(format!(
                    "created console window {window} in session {session}"
                ));
            }
        }
    }
    println!("{created_any}");
    created_any
}

/// Query whether the tmux session exists and which windows it has.
///
/// Parameters: tmux - tmux runner; session - session name.
/// Returns: (session exists, existing window names).
fn session_windows(tmux: &dyn TmuxRunner, session: &str) -> (bool, HashSet<String>) {
    let has = tmux.run(&["has-session".into(), "-t".into(), session.into()]);
    let have_session = has.0 == 0;
    let mut existing = HashSet::new();
    if have_session {
        let listed = tmux.run(&[
            "list-windows".into(),
            "-t".into(),
            session.into(),
            "-F".into(),
            "#{window_name}".into(),
        ]);
        existing = listed.1.split_whitespace().map(str::to_string).collect();
    }
    (have_session, existing)
}

/// Compute the desired console windows for the requested CLIs.
///
/// Parameters: cli_ids - enabled console CLI ids; home - account home;
///   codex_consoles - registered codex consoles; wants_codex - codex requested.
/// Returns: the desired window list.
fn desired_windows(
    cli_ids: &[String],
    home: &Path,
    codex_consoles: &[CodexConsole],
    wants_codex: bool,
) -> Vec<DesiredWindow> {
    let mut desired: Vec<DesiredWindow> = Vec::new();
    for cli_id in cli_ids {
        if cli_id == "codex" || uses_manual_console(cli_id) {
            continue;
        }
        desired.push(DesiredWindow {
            window: cli_id.clone(),
            cli_id: cli_id.clone(),
            codex_home: None,
            instance_id: None,
        });
    }
    if wants_codex {
        if codex_consoles.is_empty() {
            // No ACC registry: the single historical window on the CLI's own
            // default `CODEX_HOME`, but only after ChatGPT login has finished.
            let default_home = home.join(".codex");
            if codex_home_authenticated(&default_home) {
                desired.push(DesiredWindow {
                    window: codex_console_window(1),
                    cli_id: "codex".to_string(),
                    codex_home: None,
                    instance_id: None,
                });
            } else {
                note_waiting_for_auth(&codex_console_window(1), &default_home);
            }
        }
        for console in codex_consoles {
            if !codex_home_authenticated(&console.home) {
                note_waiting_for_auth(&console.window, &console.home);
                continue;
            }
            desired.push(DesiredWindow {
                window: console.window.clone(),
                cli_id: "codex".to_string(),
                codex_home: Some(console.home.clone()),
                instance_id: console.instance_id,
            });
        }
    }
    desired
}

/// Recreate stale codex console windows for their registered homes.
///
/// Parameters: session - tmux session; desired - desired windows; home - account
///   home; tmux - tmux runner; existing - existing window names mutated in place.
/// Returns: none.
fn reconcile_codex_windows(
    session: &str,
    desired: &[DesiredWindow],
    home: &Path,
    tmux: &dyn TmuxRunner,
    existing: &mut HashSet<String>,
) {
    let desired_binary = resolve_cli_binary("codex", home);
    for entry in desired {
        if let Some(codex_home) = &entry.codex_home {
            recreate_codex_window_if_stale(
                session,
                existing,
                tmux,
                &entry.window,
                codex_home,
                desired_binary.as_deref(),
            );
        }
    }
}

/// Collect the codex window names from the desired list.
///
/// Parameters: desired - desired windows.
/// Returns: the set of codex window names.
fn codex_window_set(desired: &[DesiredWindow]) -> HashSet<String> {
    desired
        .iter()
        .filter(|entry| entry.cli_id == "codex")
        .map(|entry| entry.window.clone())
        .collect()
}

/// Create one console window (or the session's first window).
///
/// Parameters: tmux - tmux runner; session - session name; home - account home;
///   have_session - whether the session exists, updated on creation;
///   window - window name; cli_id - CLI id; codex_home - codex home override;
///   instance_id - codex instance id.
/// Returns: Ok(created) when the window was created, Err(()) when session
///   creation failed.
fn create_console_window(
    tmux: &dyn TmuxRunner,
    session: &str,
    home: &Path,
    have_session: &mut bool,
    window: &str,
    cli_id: &str,
    codex_home: Option<&Path>,
    instance_id: Option<i64>,
) -> Result<bool, ()> {
    if cli_binary_name(cli_id).is_none() {
        logging::debug(format!("cli {cli_id} has no tmux console; skipping window"));
        return Ok(false);
    }
    let Some(binary) = resolve_cli_binary(cli_id, home) else {
        note_missing_cli(cli_id);
        return Ok(false);
    };
    let mut command = vec![binary.to_string_lossy().into_owned()];
    if cli_id == "codex" && codex_supports_no_daemon(&binary) {
        command.push("--no-daemon".into());
    }
    let mut env_args = window_env_args(cli_id, codex_home, instance_id);
    if !*have_session {
        let mut args = vec!["new-session".into(), "-d".into()];
        args.append(&mut env_args);
        args.extend(["-s".into(), session.into(), "-n".into(), window.to_string()]);
        args.extend(command.clone());
        let result = tmux.run(&args);
        *have_session = result.0 == 0;
        if !*have_session {
            logging::error(format!(
                "failed to create tmux session {session}: {}",
                result.2.trim()
            ));
            return Err(());
        }
        Ok(true)
    } else {
        let mut args = vec!["new-window".into(), "-d".into()];
        args.append(&mut env_args);
        args.extend(["-t".into(), session.into(), "-n".into(), window.to_string()]);
        args.extend(command);
        let result = tmux.run(&args);
        if result.0 != 0 {
            logging::error(format!(
                "failed to create console window {window}: {}",
                result.2.trim()
            ));
        }
        Ok(result.0 == 0)
    }
}


/// Identify providers whose sessions must be opened in a user terminal.
/// Parameters: cli_id - configured monitoring provider.
/// Returns: whether the provider requires manual startup.
pub fn uses_manual_console(cli_id: &str) -> bool {
    println!("cli_id={cli_id}");
    let manual = matches!(cli_id, "grok" | "claude_code");
    println!("{manual}");
    manual
}

/// Check whether a manually opened provider pane can accept a usage command.
/// Parameters: text - captured pane output, which may include a login prompt.
/// Returns: whether the pane has drawn without showing interactive sign-in.
pub fn manual_console_accepts_keys(text: &str) -> bool {
    println!("captured_text_bytes={}", text.len());
    let prompt = text.to_ascii_lowercase();
    let accepts = !prompt.trim().is_empty()
        && !["sign in", "sign-in", "log in", "login", "authenticate", "authorization code"]
            .iter()
            .any(|marker| prompt.contains(marker));
    println!("{accepts}");
    accepts
}
