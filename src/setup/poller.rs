//! Polling rate, tmux console and startup service.

use super::context::{environment, Context};
use super::files::install;
use super::prompt::edit_until;
use super::report::{complain, log, say};
use super::session::{has_program, quiet, systemctl};
use super::settings::{get, set, whole_number};
use super::{Failed, Outcome};

const SERVICE: &str = "agentic-cli-status.service";
const TMUX_SESSION: &str = "agentic-cli-status";
const RATE_KEY: &str = "poll_interval_seconds";

/// Save the polling rate given in the environment, or confirm the current one.
/// Parameters: none.
/// Returns: whether a valid rate was saved.
pub fn apply_rate() -> Outcome {
    eprintln!("parameters=none");
    let text = environment("ACS_POLL_INTERVAL_SECONDS").unwrap_or_else(|| get(RATE_KEY));
    let Some(seconds) = whole_number(&text, 5..=3600) else {
        complain("ACS_POLL_INTERVAL_SECONDS must be a whole number from 5 to 3600.");
        eprintln!("Failed");
        return Err(Failed);
    };
    set(RATE_KEY, seconds)?;
    say(&format!("Polling rate: every {seconds} seconds."));
    eprintln!("Ok");
    Ok(())
}

/// Ask for a new polling rate.
/// Parameters: none.
/// Returns: whether it was saved.
pub fn configure_rate() -> Outcome {
    eprintln!("parameters=none");
    let answer = edit_until(
        "Poll every N SECONDS (5-3600, default 5): ",
        &get(RATE_KEY),
        "Enter a whole number of seconds from 5 to 3600.",
        |text| whole_number(text, 5..=3600).is_some(),
    )?;
    let seconds = whole_number(&answer, 5..=3600).ok_or(Failed)?;
    set(RATE_KEY, seconds)?;
    say(&format!(
        "Polling rate saved: every {seconds} seconds (applies on the next tick, no restart needed)."
    ));
    eprintln!("Ok");
    Ok(())
}

/// Summarize the polling rate.
/// Parameters: none.
/// Returns: the one-line summary.
pub fn rate_status() -> String {
    eprintln!("parameters=none");
    let summary = format!("every {} seconds", get(RATE_KEY));
    eprintln!("{summary}");
    summary
}

/// Enable the background tmux console, which starts once tmux exists.
/// Parameters: none.
/// Returns: whether the config was saved.
pub fn enable_tmux_console() -> Outcome {
    eprintln!("parameters=none");
    if !has_program("tmux") {
        say("tmux is not installed (linux_installations_setup provides it); console stays enabled in config and activates once tmux exists.");
    }
    set("tmux.enabled", true)?;
    say(&format!(
        "tmux debug console enabled: attach with 'tmux attach -t {TMUX_SESSION}'."
    ));
    eprintln!("Ok");
    Ok(())
}

/// Disable the tmux console and end its session.
/// Parameters: none.
/// Returns: whether the config was saved.
pub fn disable_tmux_console() -> Outcome {
    eprintln!("parameters=none");
    set("tmux.enabled", false)?;
    quiet("tmux", &["kill-session", "-t", TMUX_SESSION]);
    say("tmux debug console disabled.");
    eprintln!("Ok");
    Ok(())
}

/// Restart the poller service when it is installed; a failure is only reported.
/// Parameters: context - install locations.
/// Returns: None.
pub fn restart_service(context: &Context) {
    eprintln!("service={SERVICE}");
    if context.unit_path(SERVICE).is_file() {
        if systemctl(&["daemon-reload"])
            .and_then(|()| systemctl(&["restart", SERVICE]))
            .is_ok()
        {
            say(&format!("Poller service restarted ({SERVICE})."));
        } else {
            say(&format!(
                "Could not restart {SERVICE}; run: systemctl --user restart {SERVICE}"
            ));
        }
    }
    eprintln!("None");
}

/// Install the poller unit, start it and enable it at login.
/// Parameters: context - install locations.
/// Returns: whether the unit file was installed.
pub fn install_service(context: &Context) -> Outcome {
    eprintln!("service={SERVICE}");
    let unit = context.unit_path(SERVICE);
    install(&context.repo.join("systemd").join(SERVICE), &unit, None)?;
    log("INFO", &format!("installed unit {}", unit.display()));
    if systemctl(&["daemon-reload"])
        .and_then(|()| systemctl(&["enable", "--now", SERVICE]))
        .is_ok()
    {
        restart_service(context);
        say(&format!("Poller service enabled and started ({SERVICE})."));
    } else {
        say(&format!("Poller service installed; enable it after login with: systemctl --user enable --now {SERVICE}"));
    }
    eprintln!("Ok");
    Ok(())
}
