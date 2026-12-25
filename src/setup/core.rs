//! The part every install deploys: poller, `crs`, taskbar extension, config.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

use super::context::Context;
use super::files::install;
use super::report::{complain, say};
use super::session::enable_extension;
use super::{Failed, Outcome};
use crate::crs::COMMAND_NAME;
use crate::installer_ops;

const POLLER: &str = "agentic-cli-status";
const EXTENSION: &str = "agentic-cli-status@local";

/// Deploy the core. Existing config is kept, so reinstalling is safe.
/// Parameters: context - install locations.
/// Returns: whether every required file was deployed.
pub fn deploy(context: &Context) -> Outcome {
    eprintln!("repo={}", context.repo.display());
    let poller = context.command_path(POLLER);
    say(&format!(
        "Deploying agentic-cli-status poller to {}",
        poller.display()
    ));
    let program = std::env::current_exe().map_err(|_| Failed)?;
    if fs::canonicalize(&poller).ok() != fs::canonicalize(&program).ok() {
        install(&program, &poller, Some(0o755))?;
    }
    link_crs(context)?;
    // Leftovers of the former Python package must not be mistaken for the poller.
    let share = context.home.join(".local/share/agentic-cli-status");
    for old in ["agentic_cli_status", "venv"] {
        let _ = fs::remove_dir_all(share.join(old));
    }
    say(&format!("Deploying extension {EXTENSION}"));
    let target = context.extension_dir(EXTENSION);
    for source in extension_files(context)? {
        let name = source.file_name().unwrap_or_default();
        install(&source, &target.join(name), None)?;
    }
    if installer_ops::config_init() != 0 {
        eprintln!("Failed");
        return Err(Failed);
    }
    enable_extension(EXTENSION, "Extension");
    say("Core deploy complete. New extension code loads after the next Shell reload/login.");
    eprintln!("Ok");
    Ok(())
}

/// Point the `crs` command at the poller, which answers to that name.
/// Parameters: context - install locations.
/// Returns: whether the link exists.
fn link_crs(context: &Context) -> Outcome {
    eprintln!("command={COMMAND_NAME}");
    let link = context.command_path(COMMAND_NAME);
    let _ = fs::remove_file(&link);
    if let Err(error) = symlink(POLLER, &link) {
        complain(&format!("Could not create {}: {error}", link.display()));
        eprintln!("Failed");
        return Err(Failed);
    }
    say(&format!(
        "Deploying crs setup shorthand to {}",
        link.display()
    ));
    eprintln!("Ok");
    Ok(())
}

/// List the extension sources. `extension.js` imports its siblings, so every
/// top-level script is included.
/// Parameters: context - install locations.
/// Returns: the source paths, or a failure when the extension is unreadable.
fn extension_files(context: &Context) -> Result<Vec<PathBuf>, Failed> {
    eprintln!("extension={EXTENSION}");
    let source = context.repo.join(EXTENSION);
    let entries = fs::read_dir(&source).map_err(|error| {
        complain(&format!("Could not read {}: {error}", source.display()));
        Failed
    })?;
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "js"))
        .collect();
    files.push(source.join("metadata.json"));
    files.push(source.join("stylesheet.css"));
    files.push(
        context
            .repo
            .join("acc-model-status@local/icons/mistral.svg"),
    );
    eprintln!("{}", files.len());
    Ok(files)
}
