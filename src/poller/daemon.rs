//! Poll tick, background refresh workers, and the daemon loop.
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
    load_config, slash_command, state_dir, CLI_IDS, CLAUDE_ENDPOINT_MIN_INTERVAL_SECONDS, CODEX_RESET_FORECAST_STALE_AFTER_SECONDS,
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

pub const REMOTE_HEADLESS_CLI_IDS: &[&str] =
    &["claude_code", "opencode_go", "openrouter", "cursor", "vibe", "antigravity"];

/// Job id used to run the Codex reset forecast through the same background
/// worker as the remote CLI collectors. It is not a CLI, so it is kept out of
/// `REMOTE_HEADLESS_CLI_IDS` and only widens the worker pool.
pub const CODEX_RESET_FORECAST_JOB_ID: &str = "codex_reset_forecast";

/// Every id the background worker pool must be able to service concurrently.
pub const REMOTE_HEADLESS_JOB_IDS: &[&str] = &[
    "claude_code",
    "opencode_go",
    "openrouter",
    "cursor",
    "vibe",
    "antigravity",
    CODEX_RESET_FORECAST_JOB_ID,
];

/// Optional test/production hooks for collectors and tmux.
#[derive(Clone, Default)]
pub struct PollHooks {
    pub http: Option<Arc<dyn HttpOpener>>,
    pub refresh_http: Option<Arc<dyn HttpOpener>>,
    pub openrouter_fetch: Option<OpenRouterFetch>,
    pub tmux: Option<Arc<dyn TmuxRunner>>,
    pub tmux_available: Option<bool>,
    pub claude_running: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
    pub sleeper: Option<Arc<dyn Fn(f64) + Send + Sync>>,
    /// Inject the read-only Codex reset metadata source in tests.
    pub codex_reset_reader: Option<Arc<dyn Fn(&Path, &str) -> Result<i64, String> + Send + Sync>>,
    /// Inject an account-scoped read-only timer metadata source in tests.
    pub codex_metadata_reader: Option<Arc<dyn Fn(&Path, &str) -> Result<Value, String> + Send + Sync>>,
}

/// Run one poll tick and write the aggregated status file.
/// Parameters: home - optional home directory; previous - previous status; now - optional epoch seconds; tmux_refresh_request - optional refresh callback; headless_refresh_worker - optional background worker; hooks - injectable collectors.
/// Returns: the published status document.
pub fn poll_once(
    home: Option<&Path>,
    previous: Option<&Value>,
    now: Option<f64>,
    tmux_refresh_request: Option<&dyn Fn(&str, &str, &str) -> bool>,
    headless_refresh_worker: Option<&HeadlessRefreshWorker>,
    hooks: &PollHooks,
) -> Value {
    println!("home={home:?}, previous={previous:?}, now={now:?}, tmux_refresh_request={:p}, headless_refresh_worker={:p}, hooks={hooks:p}", tmux_refresh_request.map_or(std::ptr::null(), |callback| callback as *const _ as *const ()), headless_refresh_worker.map_or(std::ptr::null(), |worker| worker as *const _ as *const ()));
    let home_buf = home
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into())));
    let home = home_buf.as_path();
    let now = now.unwrap_or_else(now_epoch);
    let config = load_config(None);
    let enabled: Vec<String> = CLI_IDS
        .iter()
        .filter(|cli| config["clis"][*cli]["enabled"].as_bool().unwrap_or(false))
        .map(|s| (*s).to_string())
        .collect();
    ensure_consoles_for(home, &config, &enabled, hooks);
    let previous_clis = previous
        .and_then(|p| p.get("clis"))
        .cloned()
        .unwrap_or(json!({}));
    let mut status = json!({
        "generated_at": now,
        "poll_interval_seconds": config["poll_interval_seconds"],
        "clis": {},
    });
    let provider_targets = crate::failover_click::provider_failover_targets(home);
    for cli_id in CLI_IDS {
        let cli_config = &config["clis"][cli_id];
        if !cli_config["enabled"].as_bool().unwrap_or(false) {
            status["clis"][cli_id] = json!({"enabled": false});
            continue;
        }
        let last_cli = previous_clis.get(*cli_id);
        let headless_snapshot = headless_worker_snapshot(
            cli_id,
            cli_config,
            headless_refresh_worker,
            last_cli,
            home,
            now,
            hooks,
        );
        let mut snapshot = collect_cli(
            cli_id,
            cli_config,
            &config["tmux"],
            home,
            last_cli,
            now,
            tmux_refresh_request,
            headless_snapshot,
            hooks,
        );
        if *cli_id == "codex" {
            snapshot = apply_codex_extras(snapshot, home, now, cli_config, hooks);
        }
        snapshot = forecast_cli_limits(snapshot, cli_id, last_cli, home, now, cli_config);
        snapshot["enabled"] = json!(true);
        finalize_cli_status(&mut status, cli_id, snapshot, last_cli, &provider_targets);
    }
    suppress_superseded_opencode_go(&mut status);
    status["codex_reset_forecast"] =
        poll_codex_reset_forecast(&config, previous, home, now, headless_refresh_worker, hooks);
    write_status(&status, home);
    println!("{status}");
    status
}

/// Ensure the tmux debug consoles exist for the enabled console CLIs.
///
/// Parameters: home - account home; config - loaded config; enabled - enabled CLI
///   ids; hooks - test/production hooks.
/// Returns: none.
fn ensure_consoles_for(home: &Path, config: &Value, enabled: &[String], hooks: &PollHooks) {
    let console_clis = tmux_console_cli_ids(enabled);
    if !(config["tmux"]
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true)
        && !console_clis.is_empty())
    {
        return;
    }
    let session = config["tmux"]
        .as_str()
        .unwrap_or("agentic-cli-status");
    let available = hooks.tmux_available.unwrap_or_else(tmux_available);
    let codex_consoles = codex_console_plan(home);
    if let Some(tmux) = &hooks.tmux {
        ensure_console(
            session,
            &console_clis,
            home,
            tmux.as_ref(),
            available,
            &codex_consoles,
        );
    } else {
        ensure_console(
            session,
            &console_clis,
            home,
            &RealTmux,
            available,
            &codex_consoles,
        );
    }
}

/// Take or request the headless worker snapshot for a remote CLI.
///
/// Parameters: cli_id - provider; cli_config - CLI config; worker - background
///   worker; last_cli - previous snapshot; home - account home; now - current
///   time; hooks - test/production hooks.
/// Returns: the snapshot to seed collect_cli with, if any.
fn headless_worker_snapshot(
    cli_id: &str,
    cli_config: &Value,
    worker: Option<&HeadlessRefreshWorker>,
    last_cli: Option<&Value>,
    home: &Path,
    now: f64,
    hooks: &PollHooks,
) -> Option<Value> {
    let worker = worker?;
    if !REMOTE_HEADLESS_CLI_IDS.contains(&cli_id)
        || !matches!(cli_config["source"].as_str(), Some("auto") | Some("headless"))
    {
        return None;
    }
    let headless_snapshot = worker
        .take_result(cli_id)
        .or_else(|| last_cli.cloned())
        .or_else(|| Some(json!({"windows": []})));
    worker.request(
        cli_id,
        home,
        headless_snapshot.clone(),
        cli_config.clone(),
        now,
        hooks,
    );
    headless_snapshot
}

/// Apply the Codex-only extras: reset counts, per-instance auth, and forecast.
///
/// Parameters: snapshot - collected codex snapshot; home - account home; now -
///   current time; cli_config - codex CLI config; hooks - test/production hooks.
/// Returns: the snapshot with reset counts, auth flags, and forecast applied.
fn apply_codex_extras(
    mut snapshot: Value,
    home: &Path,
    now: f64,
    cli_config: &Value,
    hooks: &PollHooks,
) -> Value {
    if let Some(reader) = hooks.codex_reset_reader.as_ref() {
        snapshot = refresh_codex_reset_counts(snapshot, home, now, reader.as_ref());
    } else {
        let binary = resolve_cli_binary("codex", home);
        let records = std::cell::RefCell::new(HashMap::new());
        snapshot = refresh_codex_reset_counts(snapshot, home, now, &|codex_home, account| {
            let read = if let Some(reader) = hooks.codex_metadata_reader.as_ref() {
                reader(codex_home, account)
            } else {
                binary.as_deref().ok_or("Codex CLI is unavailable".to_string())
                    .and_then(|path| read_codex_rate_limit_metadata(path, codex_home, account))
            };
            records.borrow_mut().insert(codex_home.to_path_buf(), read.as_ref().ok().cloned());
            read.and_then(|metadata| metadata["resets_available"].as_i64()
                .ok_or_else(|| "Codex reset availability response had no count".to_string()))
        });
        snapshot = attach_codex_timer_metadata(snapshot, &records.into_inner(), home, now);
    }
    let stale_after = cli_config["stale_after_seconds"].as_i64().unwrap_or(1800);
    if let Some(rows) = snapshot.get_mut("instances").and_then(Value::as_array_mut) {
        for row in rows {
            let authenticated = row.get("home").and_then(Value::as_str)
                .map(|path| codex_home_authenticated(Path::new(path))).unwrap_or(false);
            row["authenticated"] = json!(authenticated);
            row["stale"] = json!(is_stale(row, stale_after, now));
            row["available"] = json!(has_verified_usage(row));
        }
    } else {
        snapshot["authenticated"] = json!(codex_home_authenticated(&home.join(".codex")));
    }
    snapshot
}

/// Apply the per-CLI forecast (codex/claude_code/vibe/antigravity) to a snapshot.
///
/// Parameters: snapshot - collected snapshot; cli_id - provider; last_cli -
///   previous snapshot; home - account home; now - current time; cli_config -
///   CLI config with the Claude read interval.
/// Returns: the snapshot with its forecast applied when applicable.
fn forecast_cli_limits(
    snapshot: Value,
    cli_id: &str,
    last_cli: Option<&Value>,
    home: &Path,
    now: f64,
    cli_config: &Value,
) -> Value {
    println!("snapshot={snapshot}, cli_id={cli_id}, last_cli={last_cli:?}, home={home:?}, now={now}, cli_config=<cli config>");
    let result = match cli_id {
        "codex" => forecast_codex_limits(snapshot, last_cli, home, now),
        "claude_code" => {
            let interval = headless_fetch_interval(cli_config, "endpoint_min_interval_seconds")
                .unwrap_or(CLAUDE_ENDPOINT_MIN_INTERVAL_SECONDS as f64);
            forecast_claude_limits(snapshot, last_cli, home, now, interval)
        }
        "vibe" => forecast_vibe_limits(snapshot, last_cli, home, now),
        "antigravity" => forecast_antigravity_limits(snapshot, last_cli, home, now),
        _ => snapshot,
    };
    println!("{result}");
    result
}

/// Write one CLI's finalized entry into the status object.
///
/// Parameters: status - status object mutated in place; cli_id - provider;
///   snapshot - collected snapshot; last_cli - previous snapshot; provider_targets -
///   provider failover targets.
/// Returns: none.
fn finalize_cli_status(
    status: &mut Value,
    cli_id: &str,
    mut snapshot: Value,
    last_cli: Option<&Value>,
    provider_targets: &HashMap<String, crate::failover_click::FailoverSchedule>,
) {
    let available = snapshot.get("instances").and_then(Value::as_array)
        .filter(|rows| !rows.is_empty())
        .map(|rows| rows.iter().any(|row| row["available"] == true))
        .unwrap_or_else(|| has_verified_usage(&snapshot));
    snapshot["available"] = json!(available);
    if snapshot.get("error").map(|e| !e.is_null()).unwrap_or(false) {
        let prev_err = last_cli.and_then(|l| l.get("error"));
        if prev_err != snapshot.get("error") {
            logging::warn(format!("cli {cli_id}: {}", snapshot["error"]));
        }
    }
    if let Some((_, _, badge)) = crate::failover_click::PROVIDER_ACCOUNTS.iter()
        .find(|(cli, _, _)| *cli == cli_id)
    {
        let schedule = provider_targets.get(*badge);
        snapshot["failover_target"] = json!(schedule.map(|schedule| &schedule.target));
        snapshot["failover_on_5h"] = json!(schedule.is_some_and(|schedule| schedule.on_5h));
    }
    status["clis"][cli_id] = snapshot;
}

/// Hide the opencode_go segment when the free tier supersedes it.
///
/// Parameters: status - status object mutated in place.
/// Returns: none.
fn suppress_superseded_opencode_go(status: &mut Value) {
    // Free-tier detection: when ACC's local OpenCode reading reports the free
    // tier with verified usage, the subscription-era opencode_go segment
    // yields to the custom opencode_free segment instead of showing stale
    // workspace-page data.
    if status["clis"]["opencode_free"]["free_tier"] == true
        && status["clis"]["opencode_free"]["available"] == true
        && status["clis"]["opencode_go"]["enabled"] == true
    {
        status["clis"]["opencode_go"]["available"] = json!(false);
        status["clis"]["opencode_go"]["superseded_by"] = json!("opencode_free");
    }
}


pub type HeadlessJob = (String, PathBuf, Option<Value>, Value, f64, PollHooks);

/// Run remote headless collectors without blocking the shared poll tick.
pub struct HeadlessRefreshWorker {
    pub queue: Arc<Mutex<VecDeque<Option<HeadlessJob>>>>,
    pub pending: Arc<Mutex<HashSet<String>>>,
    pub results: Arc<Mutex<HashMap<String, Value>>>,
    pub started: Arc<Mutex<bool>>,
    pub threads: Mutex<Vec<JoinHandle<()>>>,
}

impl Default for HeadlessRefreshWorker {
    fn default() -> Self {
        Self::new()
    }
}

impl HeadlessRefreshWorker {
    pub fn new() -> Self {
        Self {
            queue: Arc::new(Mutex::new(VecDeque::new())),
            pending: Arc::new(Mutex::new(HashSet::new())),
            results: Arc::new(Mutex::new(HashMap::new())),
            started: Arc::new(Mutex::new(false)),
            threads: Mutex::new(Vec::new()),
        }
    }

    pub fn start(&self) {
        let mut started = self.started.lock().unwrap();
        if *started {
            return;
        }
        *started = true;
        drop(started);
        let mut threads = self.threads.lock().unwrap();
        for index in 0..REMOTE_HEADLESS_JOB_IDS.len() {
            let queue = self.queue.clone();
            let pending = self.pending.clone();
            let results = self.results.clone();
            threads.push(
                thread::Builder::new()
                    .name(format!("agentic-cli-status-remote-{index}"))
                    .spawn(move || loop {
                        let job = loop {
                            if let Some(item) = queue.lock().unwrap().pop_front() {
                                break item;
                            }
                            thread::sleep(Duration::from_millis(20));
                        };
                        let Some((cli_id, home, last, cli_config, now, hooks)) = job else {
                            return;
                        };
                        let result = collect_headless(
                            &cli_id,
                            &home,
                            last.as_ref(),
                            &cli_config,
                            now,
                            &hooks,
                        );
                        results.lock().unwrap().insert(cli_id.clone(), result);
                        pending.lock().unwrap().remove(&cli_id);
                    })
                    .expect("spawn remote collector"),
            );
        }
        logging::info("background remote collector workers started");
    }

    pub fn request(
        &self,
        cli_id: &str,
        home: &Path,
        last: Option<Value>,
        cli_config: Value,
        now: f64,
        hooks: &PollHooks,
    ) -> bool {
        {
            let started = self.started.lock().unwrap();
            let mut pending = self.pending.lock().unwrap();
            if !*started || pending.contains(cli_id) {
                return false;
            }
            pending.insert(cli_id.to_string());
        }
        self.queue.lock().unwrap().push_back(Some((
            cli_id.to_string(),
            home.to_path_buf(),
            last,
            cli_config,
            now,
            hooks.clone(),
        )));
        true
    }

    pub fn take_result(&self, cli_id: &str) -> Option<Value> {
        self.results.lock().unwrap().remove(cli_id)
    }

    pub fn close(&self) {
        let mut started = self.started.lock().unwrap();
        if !*started {
            return;
        }
        *started = false;
        drop(started);
        for _ in 0..REMOTE_HEADLESS_JOB_IDS.len() {
            self.queue.lock().unwrap().push_back(None);
        }
        let mut threads = self.threads.lock().unwrap();
        let mut alive = false;
        for handle in threads.drain(..) {
            if handle.join().is_err() {
                alive = true;
            }
        }
        if alive {
            logging::info("background remote collectors still exiting asynchronously");
        } else {
            logging::info("background remote collector workers stopped");
        }
    }
}

/// Console refresh job: `(session, cli_id, window)`.
pub type TmuxJob = (String, String, String);

/// Run slow tmux slash-command captures outside the five-second poll tick.
pub struct TmuxRefreshWorker {
    pub home: PathBuf,
    pub hooks: PollHooks,
    pub queue: Arc<Mutex<VecDeque<Option<TmuxJob>>>>,
    pub pending: Arc<Mutex<HashSet<(String, String)>>>,
    pub started: Arc<Mutex<bool>>,
    pub thread: Mutex<Option<JoinHandle<()>>>,
}

impl TmuxRefreshWorker {
    pub fn new(home: PathBuf, hooks: PollHooks) -> Self {
        Self {
            home,
            hooks,
            queue: Arc::new(Mutex::new(VecDeque::new())),
            pending: Arc::new(Mutex::new(HashSet::new())),
            started: Arc::new(Mutex::new(false)),
            thread: Mutex::new(None),
        }
    }

    pub fn start(&self) {
        let mut started = self.started.lock().unwrap();
        if *started {
            return;
        }
        *started = true;
        drop(started);
        let queue = self.queue.clone();
        let pending = self.pending.clone();
        let home = self.home.clone();
        let hooks = self.hooks.clone();
        let handle = thread::Builder::new()
            .name("agentic-cli-status-tmux-refresh".into())
            .spawn(move || loop {
                let job = loop {
                    if let Some(item) = queue.lock().unwrap().pop_front() {
                        break item;
                    }
                    thread::sleep(Duration::from_millis(20));
                };
                let Some((session, cli_id, window)) = job else {
                    return;
                };
                if let Some(text) = do_refresh_and_capture(&session, &cli_id, &window, &hooks) {
                    save_pane_capture(&home, &window, &text);
                }
                pending.lock().unwrap().remove(&(session, window));
            })
            .expect("spawn tmux worker");
        *self.thread.lock().unwrap() = Some(handle);
        logging::info("background tmux refresh worker started");
    }

    /// Queue a `/status` capture for one console window.
    ///
    /// Jobs are keyed by window, not by CLI, so each ACC Codex account's
    /// console is refreshed on its own instead of one login crowding out the
    /// other.
    pub fn request(&self, session: &str, cli_id: &str, window: &str) -> bool {
        let key = (session.to_string(), window.to_string());
        {
            let started = self.started.lock().unwrap();
            let mut pending = self.pending.lock().unwrap();
            if !*started || pending.contains(&key) {
                return false;
            }
            pending.insert(key.clone());
        }
        self.queue.lock().unwrap().push_back(Some((
            session.to_string(),
            cli_id.to_string(),
            window.to_string(),
        )));
        logging::debug(format!("queued background tmux refresh for {window}"));
        true
    }

    pub fn close(&self) {
        let mut started = self.started.lock().unwrap();
        if !*started {
            return;
        }
        *started = false;
        drop(started);
        self.queue.lock().unwrap().push_back(None);
        if let Some(handle) = self.thread.lock().unwrap().take() {
            let _ = handle.join();
        }
        logging::info("background tmux refresh worker stopped");
    }
}

/// Poll forever at the configured rate until SIGTERM/SIGINT.
pub fn run_daemon(home: Option<&Path>, hooks: PollHooks) {
    logging::info(format!(
        "agentic-cli-status poller starting (pid {})",
        std::process::id()
    ));
    let stop = Arc::new(Mutex::new(false));
    install_stop_handler(stop.clone());
    let home_buf = home
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into())));
    let mut previous = load_previous_status(&home_buf);
    let tmux_worker = TmuxRefreshWorker::new(home_buf.clone(), hooks.clone());
    let headless_worker = HeadlessRefreshWorker::new();
    tmux_worker.start();
    headless_worker.start();
    let mut overrun = false;
    while !*stop.lock().unwrap() {
        let tick_started = Instant::now();
        let tick = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            poll_once(
                Some(&home_buf),
                previous.as_ref(),
                None,
                Some(&|session, cli_id, window| tmux_worker.request(session, cli_id, window)),
                Some(&headless_worker),
                &hooks,
            )
        }));
        match tick {
            Ok(status) => previous = Some(status),
            Err(_) => logging::error("poll tick failed: panic in poll_once"),
        }
        let interval = previous
            .as_ref()
            .and_then(|p| p.get("poll_interval_seconds").and_then(Value::as_i64))
            .unwrap_or_else(|| {
                load_config(None)["poll_interval_seconds"]
                    .as_i64()
                    .unwrap_or(5)
            });
        let delay = next_tick_delay(0.0, interval, tick_started.elapsed().as_secs_f64());
        if delay == 0.0 && !overrun {
            logging::warn(format!("poll tick exceeded configured {interval}s cadence"));
            overrun = true;
        } else if delay > 0.0 && overrun {
            logging::info(format!("poll tick cadence recovered to {interval}s"));
            overrun = false;
        }
        let deadline = Instant::now() + Duration::from_secs_f64(delay);
        while !*stop.lock().unwrap() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            thread::sleep(remaining.min(Duration::from_secs(1)));
        }
    }
    tmux_worker.close();
    headless_worker.close();
    logging::info("agentic-cli-status poller stopped");
}

/// Install SIGTERM/SIGINT to flip `stop`.
pub fn install_stop_handler(stop: Arc<Mutex<bool>>) {
    thread::spawn(move || unsafe {
        let mut set = std::mem::zeroed::<libc::sigset_t>();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGTERM);
        libc::sigaddset(&mut set, libc::SIGINT);
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        let mut sig: libc::c_int = 0;
        if libc::sigwait(&set, &mut sig) == 0 {
            logging::info(format!("received signal {sig}; stopping"));
            *stop.lock().unwrap() = true;
        }
    });
}
