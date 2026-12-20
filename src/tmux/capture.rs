//! Sending slash commands and capturing pane output into rate-limit data.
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

pub fn send_slash(tmux: &dyn TmuxRunner, target: &str, command: &str, sleeper: &dyn Fn(f64)) -> bool {
    for keys in [
        vec!["Escape".into()],
        vec!["Escape".into()],
        vec!["C-u".into()],
        vec!["-l".into(), command.into()],
        vec!["Enter".into()],
    ] {
        let mut args = vec!["send-keys".into(), "-t".into(), target.into()];
        args.extend(keys.clone());
        let result = tmux.run(&args);
        if result.0 != 0 {
            logging::warn(format!("send-keys to {target} failed: {}", result.2.trim()));
            return false;
        }
        if keys.first().map(String::as_str) == Some("Escape") {
            sleeper(0.1);
        } else if keys.first().map(String::as_str) == Some("-l") {
            // Let the TUI finish its paste burst; an immediate Enter can be
            // grouped into the paste and inserted as another composer newline.
            sleeper(0.3);
        }
    }
    true
}

/// Open the Codex `/usage` menu that prints the reset count.
///
/// Current Codex exposes the allowance in the bare menu. A literal newline is
/// composer input, not Enter: submit a key event instead. Never select redeem.
pub fn send_codex_usage_menu(tmux: &dyn TmuxRunner, target: &str, sleeper: &dyn Fn(f64)) -> bool {
    logging::debug(format!(
        "codex {target}: submitting bare /usage menu, not /usage daily"
    ));
    send_slash(tmux, target, "/usage", sleeper)
}

pub fn capture_pane(tmux: &dyn TmuxRunner, target: &str) -> Option<String> {
    let captured = tmux.run(&[
        "capture-pane".into(),
        "-p".into(),
        "-t".into(),
        target.into(),
    ]);
    if captured.0 != 0 {
        logging::warn(format!(
            "capture-pane {target} failed: {}",
            captured.2.trim()
        ));
        return None;
    }
    Some(captured.1)
}

pub fn rate_limit_line() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\blimit\b[^\n]*\d+\s*%").unwrap())
}

/// Text the Codex TUI shows while its ChatGPT login is missing or underway.
///
/// On these screens Enter starts a browser login and Escape cancels the
/// pending one, so the console must not be typed into.
pub const CODEX_SIGN_IN_MARKERS: &[&str] = &[
    "Sign in with ChatGPT",
    "Sign in with Device Code",
    "Finish signing in via your browser",
    "open the following link to authenticate",
];

/// Return whether a Codex pane shows the ChatGPT sign-in flow.
///
/// Parameters: text - captured pane text.
/// Returns: true when the pane is on a sign-in or login-in-progress screen.
pub fn codex_pane_needs_login(text: &str) -> bool {
    println!("text={text:?}");
    let needs_login = CODEX_SIGN_IN_MARKERS
        .iter()
        .any(|marker| text.contains(marker));
    println!("{needs_login}");
    needs_login
}

/// Return whether a captured Codex pane can safely receive slash commands.
///
/// A blank pane has not drawn yet; keys sent then reach whichever screen
/// appears first, which for a signed-out account is the sign-in screen.
///
/// When a console first shows the sign-in flow, ACC is asked once to open
/// that account's press-Enter login console; the user signs in from there.
///
/// Parameters: tmux - runner; window - console window name; text - captured
///     pane text.
/// Returns: true when the pane shows a drawn, signed-in Codex TUI.
pub fn codex_pane_accepts_keys(tmux: &dyn TmuxRunner, window: &str, text: &str) -> bool {
    println!("tmux=TmuxRunner window={window} text={text:?}");
    let accepts = if text.trim().is_empty() {
        logging::debug(format!("Codex debug console {window} has not drawn yet; not typing"));
        false
    } else if codex_pane_needs_login(text) {
        if note_codex_sign_in_screen(window, true) {
            if let Some(instance_id) = codex_console_instance_id(window) {
                tmux.request_codex_login_console(instance_id);
            }
        }
        false
    } else {
        note_codex_sign_in_screen(window, false);
        true
    };
    println!("{accepts}");
    accepts
}

/// Track sign-in episodes so each is logged and handled once per window.
///
/// Parameters: window - console window name; on_sign_in - whether the pane
///     currently shows the sign-in flow.
/// Returns: true when this call starts a new sign-in episode.
pub fn note_codex_sign_in_screen(window: &str, on_sign_in: bool) -> bool {
    println!("window={window} on_sign_in={on_sign_in}");
    static SIGNED_OUT: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let mut seen = SIGNED_OUT
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let started = if !on_sign_in {
        seen.remove(window);
        false
    } else if seen.insert(window.to_string()) {
        logging::info(format!(
            "Codex debug console {window} shows the ChatGPT sign-in screen; not typing into it"
        ));
        true
    } else {
        false
    };
    println!("{started}");
    started
}

/// Run `/status` until its rate-limit lines render.
///
/// Parameters: tmux - runner; target - `session:window`; sleeper - delay hook.
/// Returns: the last capture, or None when nothing was captured. A capture
///     showing the sign-in flow ends the retries so no further Enter is sent.
pub fn capture_codex_status(
    tmux: &dyn TmuxRunner,
    target: &str,
    sleeper: &dyn Fn(f64),
) -> Option<String> {
    println!("tmux=TmuxRunner target={target} sleeper=Fn");
    let mut captured = None;
    for _ in 0..CODEX_STATUS_ATTEMPTS {
        if !send_slash(tmux, target, "/status", sleeper) {
            break;
        }
        sleeper(CAPTURE_DELAY_SECONDS);
        captured = capture_pane(tmux, target);
        let Some(text) = captured.as_deref() else {
            break;
        };
        if rate_limit_line().is_match(text) || codex_pane_needs_login(text) {
            break;
        }
    }
    println!("{captured:?}");
    captured
}

/// Send the CLI's rate-limit slash command and capture its pane text.
///
/// `window` names the console to drive; it differs from `cli_id` for the extra
/// Codex accounts, which each own a `codex-<id>` window running their own
/// `CODEX_HOME`. A Codex console is captured before any key is sent and left
/// untouched while blank or on the ChatGPT sign-in flow.
///
/// Parameters: session - console session; cli_id - CLI being polled;
///     window - console window; sleeper - delay hook; tmux - runner.
/// Returns: the captured pane text, or None when nothing could be read.
pub fn refresh_and_capture(
    session: &str,
    cli_id: &str,
    window: &str,
    sleeper: &dyn Fn(f64),
    tmux: &dyn TmuxRunner,
) -> Option<String> {
    println!("session={session} cli_id={cli_id} window={window} sleeper=Fn tmux=TmuxRunner");
    let target = format!("{session}:{window}");
    let captured = capture_cli_rate_limits(&target, cli_id, window, sleeper, tmux);
    println!("{captured:?}");
    captured
}

/// Drive one console's rate-limit commands; see [`refresh_and_capture`].
///
/// Parameters: target - `session:window`; cli_id - CLI being polled;
///     window - console window; sleeper - delay hook; tmux - runner.
/// Returns: the captured pane text, or None when nothing could be read.
pub fn capture_cli_rate_limits(
    target: &str,
    cli_id: &str,
    window: &str,
    sleeper: &dyn Fn(f64),
    tmux: &dyn TmuxRunner,
) -> Option<String> {
    println!("target={target} cli_id={cli_id} window={window} sleeper=Fn tmux=TmuxRunner");
    let Some(command) = slash_command(cli_id) else {
        println!("None");
        return None;
    };
    let is_codex = cli_id == "codex";
    let manual = uses_manual_console(cli_id);
    if manual
        && !capture_pane(tmux, target).is_some_and(|before| manual_console_accepts_keys(&before))
    {
        println!("None");
        return None;
    }
    if is_codex
        && !capture_pane(tmux, target).is_some_and(|before| codex_pane_accepts_keys(tmux, window, &before))
    {
        println!("None");
        return None;
    }
    let sent = if is_codex {
        send_codex_usage_menu(tmux, target, sleeper)
    } else {
        send_slash(tmux, target, command, sleeper)
    };
    if !sent {
        println!("None");
        return None;
    }
    sleeper(CAPTURE_DELAY_SECONDS);
    let Some(mut text) = capture_pane(tmux, target) else {
        println!("None");
        return None;
    };
    if manual && !manual_console_accepts_keys(&text) {
        println!("None");
        return None;
    }
    if is_codex {
        if !codex_pane_accepts_keys(tmux, window, &text) {
            println!("None");
            return None;
        }
        if let Some(status_text) = capture_codex_status(tmux, target, sleeper) {
            if !codex_pane_accepts_keys(tmux, window, &status_text) {
                println!("None");
                return None;
            }
            text = format!("{}\n{status_text}", text.trim_end());
        }
    }
    let _ = tmux.run(&["send-keys".into(), "-t".into(), target.into(), "Escape".into()]);
    println!("{text:?}");
    Some(text)
}

/// No-op sleeper for tests.
pub fn noop_sleep(_: f64) {}

/// Real sleeper.
pub fn real_sleep(seconds: f64) {
    if seconds > 0.0 {
        std::thread::sleep(Duration::from_secs_f64(seconds));
    }
}
