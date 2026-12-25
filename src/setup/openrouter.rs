//! OpenRouter management key and monitored model.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use regex::Regex;

use super::context::{environment, read_secret_file, Context};
use super::prompt::{ask, choose, edit_until, interactive};
use super::report::{complain, say};
use super::settings::{get, set, whole_number};
use super::{monitors, poller, Failed, Outcome};
use crate::installer_ops;

const VARIABLE: &str = "OPENROUTER_MANAGEMENT_API_KEY";
const MODEL_KEY: &str = "clis.openrouter.model_slug";
const LIMIT_KEY: &str = "clis.openrouter.daily_limit";

/// Locate the environment file the poller service loads.
/// Parameters: context - install locations.
/// Returns: the file path.
fn env_path(context: &Context) -> PathBuf {
    eprintln!("home={}", context.home.display());
    let path = context.home.join(".config/agentic-cli-status/.env");
    eprintln!("{}", path.display());
    path
}

/// Tell whether the poller can find a management key.
/// Parameters: none.
/// Returns: true when one is configured.
fn key_configured() -> bool {
    eprintln!("parameters=none");
    let configured = installer_ops::has_openrouter_key(None) == 0;
    eprintln!("{configured}");
    configured
}

/// Tell whether a file assigns the key.
/// Parameters: path - shell or environment file; exports - also accept
/// indented and `export` lines.
/// Returns: true when an assignment is found.
fn assigns_key(path: &Path, exports: bool) -> bool {
    eprintln!("path={}", path.display());
    let prefix = if exports { r"\s*(export\s+)?" } else { "" };
    let pattern = Regex::new(&format!("(?m)^{prefix}{VARIABLE}=")).expect("valid pattern");
    let found = fs::read(path).is_ok_and(|text| pattern.is_match(&String::from_utf8_lossy(&text)));
    eprintln!("{found}");
    found
}

/// Tell the user about keys that already exist elsewhere, without showing them.
/// Parameters: context - install locations; target - file about to be written.
/// Returns: None.
fn notice_existing(context: &Context, target: &Path) {
    eprintln!("target={}", target.display());
    let mut found = false;
    if environment(VARIABLE).is_some() {
        eprintln!("Notice: {VARIABLE} already exists in the current environment - the installer will overwrite the .env file value");
        found = true;
    }
    if assigns_key(target, false) {
        eprintln!(
            "Notice: {VARIABLE} already exists in {} - the installer will overwrite it",
            target.display()
        );
        found = true;
    }
    let home = &context.home;
    for file in [
        home.join(".bashrc"),
        home.join(".profile"),
        home.join(".zshrc"),
        PathBuf::from("/etc/environment"),
    ] {
        if assigns_key(&file, true) {
            eprintln!(
                "Notice: {VARIABLE} already exists in {} - the installer will keep the .env file value",
                file.display()
            );
            found = true;
        }
    }
    let prefix = format!("{VARIABLE}=");
    let in_session = found
        && Command::new("systemctl")
            .args(["--user", "show-environment"])
            .stderr(Stdio::null())
            .output()
            .is_ok_and(|output| {
                String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .any(|line| line.starts_with(&prefix))
            });
    if in_session {
        eprintln!("Notice: {VARIABLE} already exists in the systemd user environment - the installer will keep the .env file value");
    }
    eprintln!("None");
}

/// Save the management key for the poller service.
/// Parameters: context - install locations; key - secret, never printed.
/// Returns: whether it was saved.
fn save_key(context: &Context, key: &str) -> Outcome {
    eprintln!("key=<redacted>");
    let path = env_path(context);
    if key.is_empty() {
        complain("OpenRouter management API key cannot be empty.");
        eprintln!("Failed");
        return Err(Failed);
    }
    notice_existing(context, &path);
    if let Err(error) = write_private(&path, &format!("{VARIABLE}={key}\n")) {
        complain(&format!("Could not write {}: {error}", path.display()));
        eprintln!("Failed");
        return Err(Failed);
    }
    say(&format!(
        "OpenRouter management API key saved to {} (mode 600).",
        path.display()
    ));
    eprintln!("Ok");
    Ok(())
}

/// Write a file only its owner can read.
/// Parameters: path - file to replace; text - secret content, never printed.
/// Returns: the first I/O error, if any.
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    eprintln!("path={}", path.display());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.set_permissions(fs::Permissions::from_mode(0o600))?;
    file.write_all(text.as_bytes())?;
    eprintln!("Ok");
    Ok(())
}

/// Copy the key from the checkout's `.env`, when it has one.
/// Parameters: context - install locations.
/// Returns: whether a key was found and saved.
fn import_from_repo(context: &Context) -> Outcome {
    eprintln!("repo={}", context.repo.display());
    let text = fs::read_to_string(context.repo.join(".env")).unwrap_or_default();
    let key = text
        .lines()
        .find_map(|line| line.strip_prefix(VARIABLE)?.strip_prefix('='))
        .map(unquote)
        .unwrap_or_default();
    eprintln!("found={}", !key.is_empty());
    if key.is_empty() {
        return Err(Failed);
    }
    save_key(context, key)
}

/// Drop one quote mark from each end of a value.
/// Parameters: value - text after the equals sign, never printed.
/// Returns: the bare value.
fn unquote(value: &str) -> &str {
    eprintln!("value=<redacted>");
    let quotes = ['"', '\''];
    let value = value.strip_prefix(quotes).unwrap_or(value);
    let value = value.strip_suffix(quotes).unwrap_or(value);
    eprintln!("<redacted>");
    value
}

/// Get a key from the checkout or the user.
/// Parameters: context - install locations.
/// Returns: whether a key was saved.
fn configure_key(context: &Context) -> Outcome {
    eprintln!("monitor=openrouter");
    if import_from_repo(context).is_ok() {
        return Ok(());
    }
    if !interactive() {
        complain("OpenRouter key setup requires an interactive terminal or a repo .env file.");
        eprintln!("Failed");
        return Err(Failed);
    }
    say("OpenRouter management API key — create one at https://openrouter.ai/settings/management-keys");
    say("Key input — pick one:");
    say("  [1] Paste key here");
    say("  [2] Read key from a text file (one line, no quotes)");
    loop {
        let choice = choose("Choice [1]: ", "1", &["1", "2"], "Enter 1 or 2.")?;
        let (key, empty) = if choice == "1" {
            (ask("management API key: ")?, "Key cannot be empty.")
        } else {
            let file = ask("Path to file containing the management API key: ")?;
            let Some(key) = read_secret_file(Path::new(&file)) else {
                complain(&format!("File not found: {file}"));
                continue;
            };
            (key, "File is empty.")
        };
        if !key.is_empty() {
            return save_key(context, &key);
        }
        complain(empty);
    }
}

/// Ask for the monitored model and its daily request limit.
/// Parameters: none.
/// Returns: whether both were saved.
fn configure_model() -> Outcome {
    eprintln!("monitor=openrouter");
    let slug = edit_until(
        "OpenRouter model slug to monitor (e.g. stealth/ox-alpha): ",
        &get(MODEL_KEY),
        "Model slug cannot be empty.",
        |text| !text.is_empty(),
    )?;
    let answer = edit_until(
        "Daily free-request limit for that model (default 1000): ",
        &get(LIMIT_KEY),
        "Enter a whole number from 1 to 100000.",
        |text| whole_number(text, 1..=100_000).is_some(),
    )?;
    let limit = whole_number(&answer, 1..=100_000).ok_or(Failed)?;
    set(MODEL_KEY, slug.as_str())?;
    set(LIMIT_KEY, limit)?;
    say(&format!(
        "OpenRouter model saved: {slug} (daily limit {limit} requests, UTC midnight reset)."
    ));
    eprintln!("Ok");
    Ok(())
}

/// Enable monitoring and collect a missing key and model.
/// Parameters: context - install locations.
/// Returns: whether monitoring was enabled.
pub fn install(context: &Context) -> Outcome {
    eprintln!("monitor=openrouter");
    monitors::enable("openrouter")?;
    if !key_configured() {
        say("OpenRouter headless monitoring needs a management API key.");
        let _ = import_from_repo(context);
        if !key_configured() {
            if !interactive() {
                say(&format!(
                    "Non-interactive install: add {VARIABLE} to repo .env or configure later."
                ));
            } else if configure_key(context).is_err() {
                say("Skipped key setup; configure later via the installer menu.");
            }
        }
        if interactive() && configure_model().is_err() {
            say("Skipped model slug setup; configure later via the installer menu.");
        }
    }
    poller::restart_service(context);
    eprintln!("Ok");
    Ok(())
}

/// Change the monitor's options; without a terminal only the key is imported.
/// Parameters: context - install locations.
/// Returns: whether the options were saved.
pub fn configure(context: &Context) -> Outcome {
    eprintln!("monitor=openrouter");
    let asking = interactive();
    if asking {
        let stale = monitors::ask_staleness("openrouter")?;
        set("clis.openrouter.stale_after_seconds", stale)?;
    } else if import_from_repo(context).is_err() {
        complain("OpenRouter configure requires an interactive terminal or a repo .env file.");
        eprintln!("Failed");
        return Err(Failed);
    }
    set("clis.openrouter.source", "headless")?;
    if asking {
        configure_key(context)?;
        configure_model()?;
    }
    poller::restart_service(context);
    say(&format!(
        "OpenRouter monitoring reconfigured: source=headless management key at {}.",
        env_path(context).display()
    ));
    eprintln!("Ok");
    Ok(())
}

/// Summarize options, key state and monitored model.
/// Parameters: none.
/// Returns: the one-line summary.
pub fn status() -> String {
    eprintln!("monitor=openrouter");
    let key = if key_configured() {
        "management key configured"
    } else {
        "management key missing"
    };
    let summary = format!(
        "{}, {key}, {}, limit {}/day UTC",
        monitors::status("openrouter"),
        get(MODEL_KEY),
        get(LIMIT_KEY)
    );
    eprintln!("{summary}");
    summary
}
