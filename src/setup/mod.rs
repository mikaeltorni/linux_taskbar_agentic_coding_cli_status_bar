//! Installer actions behind `agentic-cli-status setup`.
//!
//! `lib/status_setup.sh` runs these as the target user, one per component
//! action the installer framework calls by name.
//!
//! - `context` — the checkout and target home an action works on
//! - `report` — progress messages and the installer log
//! - `prompt` — terminal questions
//! - `files` — copying payload files into place
//! - `session` — systemd and GNOME session commands
//! - `settings` — reading and saving poller config values
//! - `core`, `poller`, `monitors`, `opencode_go`, `openrouter`, `cursor`,
//!   `taskbar` — one module per component

pub mod context;
pub mod core;
pub mod cursor;
pub mod files;
pub mod monitors;
pub mod opencode_go;
pub mod openrouter;
pub mod poller;
pub mod prompt;
pub mod report;
pub mod session;
pub mod settings;
pub mod taskbar;

use std::path::PathBuf;

use clap::Subcommand;

use self::context::Context;

/// Why an action stopped; the message was already shown to the user.
#[derive(Debug, PartialEq, Eq)]
pub struct Failed;

/// Outcome of one installer action.
pub type Outcome = Result<(), Failed>;

/// Installer actions, each named after what it does to one component.
#[derive(Subcommand)]
pub enum SetupCommand {
    /// Deploy the poller, the `crs` shorthand and the taskbar extension.
    Core,
    /// Enable one monitor and collect what it needs.
    Enable { monitor: String },
    /// Stop one monitor.
    Disable { monitor: String },
    /// Change one monitor's options.
    Configure { monitor: String },
    /// Print one monitor's option summary.
    Status { monitor: String },
    /// Save the polling rate from ACS_POLL_INTERVAL_SECONDS or the config.
    ApplyPollingRate,
    /// Ask for a new polling rate.
    ConfigurePollingRate,
    /// Print the polling rate.
    PollingRateStatus,
    /// Enable the background tmux console.
    EnableTmuxConsole,
    /// Disable the tmux console and end its session.
    DisableTmuxConsole,
    /// Install and start the poller user service.
    StartupService,
    /// Deploy the model status extension and the Harbor watcher.
    ModelStatusBar {
        /// Built `harbor-taskbar` binary.
        #[arg(long)]
        harbor_bin: PathBuf,
        /// Built `acc-popup-clicks` binary.
        #[arg(long)]
        clicks_bin: PathBuf,
        /// Search hotkey to save; empty keeps the schema default.
        #[arg(long, default_value = "")]
        search_accelerator: String,
    },
}

/// Run one installer action.
/// Parameters: repo - checkout to deploy from; command - the action.
/// Returns: the process exit status.
pub fn run(repo: PathBuf, command: SetupCommand) -> i32 {
    eprintln!("repo={}", repo.display());
    let context = Context::new(repo);
    let outcome = match command {
        SetupCommand::Core => core::deploy(&context),
        SetupCommand::Enable { monitor } => enable(&context, &monitor),
        SetupCommand::Disable { monitor } => monitors::disable(&monitor),
        SetupCommand::Configure { monitor } => configure(&context, &monitor),
        SetupCommand::Status { monitor } => {
            println!("{}", status(&context, &monitor));
            Ok(())
        }
        SetupCommand::ApplyPollingRate => poller::apply_rate(),
        SetupCommand::ConfigurePollingRate => poller::configure_rate(),
        SetupCommand::PollingRateStatus => {
            println!("{}", poller::rate_status());
            Ok(())
        }
        SetupCommand::EnableTmuxConsole => poller::enable_tmux_console(),
        SetupCommand::DisableTmuxConsole => poller::disable_tmux_console(),
        SetupCommand::StartupService => poller::install_service(&context),
        SetupCommand::ModelStatusBar {
            harbor_bin,
            clicks_bin,
            search_accelerator,
        } => taskbar::deploy(&context, &harbor_bin, &clicks_bin, &search_accelerator),
    };
    let status = i32::from(outcome.is_err());
    eprintln!("{status}");
    status
}

/// Enable one monitor with its credential step, when it has one.
/// Parameters: context - install locations; monitor - config identifier.
/// Returns: whether the monitor was enabled.
fn enable(context: &Context, monitor: &str) -> Outcome {
    eprintln!("monitor={monitor}");
    let outcome = match monitor {
        "opencode_go" => opencode_go::install(context),
        "openrouter" => openrouter::install(context),
        "cursor" => cursor::install(context),
        _ => monitors::enable(monitor),
    };
    eprintln!("{outcome:?}");
    outcome
}

/// Ask for one monitor's options.
/// Parameters: context - install locations; monitor - config identifier.
/// Returns: whether the new options were saved.
fn configure(context: &Context, monitor: &str) -> Outcome {
    eprintln!("monitor={monitor}");
    let outcome = match monitor {
        "claude_code" => monitors::configure_claude_code(),
        "opencode_go" => opencode_go::configure(context),
        "openrouter" => openrouter::configure(context),
        "cursor" => cursor::configure(context),
        _ => monitors::configure(monitor),
    };
    eprintln!("{outcome:?}");
    outcome
}

/// Summarize one monitor for the installer menu.
/// Parameters: context - install locations; monitor - config identifier.
/// Returns: the one-line summary.
fn status(context: &Context, monitor: &str) -> String {
    eprintln!("monitor={monitor}");
    let summary = match monitor {
        "claude_code" => monitors::claude_code_status(),
        "opencode_go" => opencode_go::status(context),
        "openrouter" => openrouter::status(),
        "cursor" => cursor::status(context),
        _ => monitors::status(monitor),
    };
    eprintln!("{summary}");
    summary
}
