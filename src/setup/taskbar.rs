//! Optional taskbar parts: the model status extension and the Harbor watcher.

use std::path::Path;
use std::process::Command;

use super::context::Context;
use super::files::install;
use super::report::{complain, log, say};
use super::session::{enable_extension, has_program, quiet, systemctl};
use super::{Failed, Outcome};

const EXTENSION: &str = "acc-model-status@local";
const SCHEMA: &str = "org.gnome.shell.extensions.acc-model-status";
const HARBOR: &str = "harbor-taskbar";
const HARBOR_SERVICE: &str = "harbor-taskbar.service";

/// Every file of the model status extension. `tests/deploy.rs` compares this
/// list with the directory, so a new file can never ship half installed.
pub const EXTENSION_FILES: &[&str] = &[
    "acc_button.js",
    "acc_button_confirm.js",
    "acc_button_hover.js",
    "acc_button_panel.js",
    "acc_button_progress.js",
    "acc_button_rename.js",
    "acc_button_search.js",
    "acc_button_watch.js",
    "acc_completion.js",
    "acc_constants.js",
    "acc_format.js",
    "acc_guide.js",
    "acc_layout.js",
    "acc_panel_cell.js",
    "acc_payload.js",
    "acc_progress.js",
    "acc_separators.js",
    "acc_shortcuts.js",
    "acc_prompt_images.js",
    "acc_super_prompt.js",
    "acc_task_layer.js",
    "acc_workflow.js",
    "acc_timers.js",
    "acc_trace.js",
    "acc_windows.js",
    "harbor.js",
    "extension.js",
    "metadata.json",
    "schemas/org.gnome.shell.extensions.acc-model-status.gschema.xml",
    "stylesheet.css",
    "icons/acc-provider-antigravity-symbolic.svg",
    "icons/acc-provider-api-symbolic.svg",
    "icons/acc-provider-claude-symbolic.svg",
    "icons/acc-provider-cline-symbolic.svg",
    "icons/acc-provider-codex-symbolic.svg",
    "icons/acc-provider-generic-symbolic.svg",
    "icons/acc-provider-grok-symbolic.svg",
    "icons/acc-provider-nvidia-symbolic.svg",
    "icons/acc-provider-opencode-symbolic.svg",
    "icons/acc-provider-openrouter-symbolic.svg",
    "icons/acc-provider-qwen-symbolic.svg",
    "icons/acc-provider-vibe-symbolic.svg",
    "icons/antigravity.svg",
    "icons/mistral.svg",
];

/// Deploy the Harbor watcher and the model status extension.
/// Parameters: context - install locations; harbor - built watcher; clicks -
/// built X11 click observer; accelerator - search hotkey, empty for the default.
/// Returns: whether every file was deployed.
pub fn deploy(context: &Context, harbor: &Path, clicks: &Path, accelerator: &str) -> Outcome {
    eprintln!(
        "harbor={} clicks={} accelerator={accelerator}",
        harbor.display(),
        clicks.display()
    );
    deploy_harbor(context, harbor)?;
    let source = context.repo.join(EXTENSION);
    let target = context.extension_dir(EXTENSION);
    say(&format!("Deploying model status bar extension {EXTENSION}"));
    log(
        "INFO",
        &format!("installing {EXTENSION} from {}", source.display()),
    );
    install(clicks, &target.join("acc-popup-clicks"), Some(0o755))?;
    for file in EXTENSION_FILES {
        if !source.join(file).is_file() {
            complain(&format!(
                "Missing extension file {EXTENSION}/{file}; aborting deploy."
            ));
            eprintln!("Failed");
            return Err(Failed);
        }
        install(&source.join(file), &target.join(file), None)?;
    }
    let schemas = target.join("schemas");
    if !has_program("glib-compile-schemas") {
        complain("glib-compile-schemas unavailable; model status keybinding may activate after package installation.");
    } else if !Command::new("glib-compile-schemas")
        .arg(&schemas)
        .status()
        .is_ok_and(|status| status.success())
    {
        complain("glib-compile-schemas failed; the search hotkey may not work.");
    }
    save_search_hotkey(&schemas, accelerator);
    enable_extension(EXTENSION, "Model status bar");
    say("Model status bar deployed. New extension code loads after the next Shell reload/login.");
    eprintln!("Ok");
    Ok(())
}

/// Save the search hotkey through the schema just compiled, so it works before
/// the Shell reloads.
/// Parameters: schemas - installed schema folder; accelerator - hotkey or empty.
/// Returns: None.
fn save_search_hotkey(schemas: &Path, accelerator: &str) {
    eprintln!("accelerator={accelerator}");
    if accelerator.is_empty() {
        say("No search hotkey captured; keeping the schema default Super+Shift+F.");
        eprintln!("None");
        return;
    }
    let value = format!("['{}']", accelerator.replace('\'', "\\'"));
    let setting = ["set", SCHEMA, "search-accelerator", value.as_str()];
    let folder = schemas.to_string_lossy();
    let mut local = vec!["--schemadir", folder.as_ref()];
    local.extend(setting);
    if quiet("gsettings", &local) {
        say(&format!(
            "Agent search bar hotkey set to {accelerator} ({SCHEMA} search-accelerator)."
        ));
    } else {
        quiet("gsettings", &setting);
        say(&format!("Agent search bar hotkey recorded as {accelerator}; it applies once the extension schema is installed."));
    }
    eprintln!("None");
}

/// Install and start the independent Harbor watcher.
/// Parameters: context - install locations; program - built watcher.
/// Returns: whether its files are installed; service problems are only reported.
fn deploy_harbor(context: &Context, program: &Path) -> Outcome {
    eprintln!("program={}", program.display());
    install(program, &context.command_path(HARBOR), Some(0o755))?;
    install(
        &context.repo.join("systemd").join(HARBOR_SERVICE),
        &context.unit_path(HARBOR_SERVICE),
        Some(0o644),
    )?;
    // Without a user session the unit still starts at the next login.
    let _ = systemctl(&["daemon-reload"]);
    let _ = systemctl(&["enable", "--now", HARBOR_SERVICE]);
    let _ = systemctl(&["restart", HARBOR_SERVICE]);
    if !context.command_path("agent-tts").is_file() {
        say("Harbor progress is ready. Completion speech requires agent-tts from linux_codex_claude_code_tts_announcements (bash install.sh).");
    }
    eprintln!("Ok");
    Ok(())
}
