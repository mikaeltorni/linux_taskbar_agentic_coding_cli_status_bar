//! `agentic-cli-status` — headless rate-limit poller for the GNOME taskbar.
//!
//! Replaces the former Python package. The GNOME Shell extension still reads
//! `status.json`; this binary is the only runtime that writes it.
//!
//! Usage:
//!     agentic-cli-status --once     # single tick, then exit
//!     agentic-cli-status --daemon   # loop at the configured rate
//!     agentic-cli-status --show     # pretty-print the status file
//!     agentic-cli-status config-get KEY
//!     agentic-cli-status config-set KEY JSON_VALUE
//!     agentic-cli-status codex-failover-click account|account-5h|provider|provider-5h|single <badge or CX id> | all

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use agentic_cli_status::config::load_config;
use agentic_cli_status::crs;
use agentic_cli_status::installer_ops;
use agentic_cli_status::logging;
use agentic_cli_status::setup::{self, SetupCommand};
use agentic_cli_status::poller::{poll_once, run_daemon, status_path, PollHooks};

#[derive(Parser)]
#[command(
    name = "agentic-cli-status",
    about = "Headless rate-limit poller for Codex, Claude Code, Grok, OpenCode Go, OpenRouter, and Cursor spending",
    version
)]
struct Cli {
    /// Run one tick and exit.
    #[arg(long, conflicts_with_all = ["daemon", "show"])]
    once: bool,
    /// Read local/headless data without issuing console slash commands.
    #[arg(long, requires = "once")]
    no_tmux_refresh: bool,
    /// Poll at the configured rate until SIGTERM/SIGINT.
    #[arg(long, conflicts_with_all = ["once", "show"])]
    daemon: bool,
    /// Print the current status file.
    #[arg(long, conflicts_with_all = ["once", "daemon"])]
    show: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Print one dotted config key's effective value.
    ConfigGet { key: String },
    /// Set one dotted config key from a JSON value.
    ConfigSet { key: String, value: String },
    /// Seed the default config file when it is missing.
    ConfigInit,
    /// Exit 0 when an OpenRouter management API key is configured.
    HasOpenrouterKey,
    /// Register the opencode-go-usage plugin in opencode.json.
    RegisterOpencodePlugin { path: PathBuf },
    /// Write OpenCode Go workspace ID and auth cookie.
    WriteOpencodeCreds {
        path: PathBuf,
        workspace: String,
        cookie: String,
    },
    /// Exit 0 when OpenCode Go credentials in PATH are valid.
    OpencodeCredsValid { path: PathBuf },
    /// Print the stored OpenCode Go workspace ID.
    OpencodeWorkspaceId { path: PathBuf },
    /// Installer actions, run by `install.sh`.
    #[command(hide = true)]
    Setup {
        /// Checkout to deploy from.
        #[arg(long)]
        repo: std::path::PathBuf,
        #[command(subcommand)]
        command: SetupCommand,
    },
    /// Cursor spending-page monitor (not a coding CLI).
    Crs {
        #[command(subcommand)]
        command: CrsCommand,
    },
    /// Write the Cursor spending-page session cookie.
    WriteCursorCreds { path: PathBuf, cookie: String },
    /// Exit 0 when Cursor spending credentials in PATH are valid.
    CursorCredsValid { path: PathBuf },
    /// Cycle a CLI tile's persisted ACC failover destination.
    CodexFailoverClick {
        /// `account` cycles same-provider accounts; `account-5h` toggles Codex switching below 5% remaining; `provider` cycles other CLIs on weekly exhaustion; `provider-5h` also enables 5h exhaustion. Legacy modes: `single` and `all`.
        mode: String,
        /// Clicked badge (e.g. AG1) or numeric CX id, required except with `all`.
        instance_id: Option<String>,
    },
}

#[derive(Subcommand)]
enum CrsCommand {
    /// Enable CRS from ACS_CRS_AUTH_COOKIE / ACS_CRS_FETCH_INTERVAL_SECONDS (no TTY).
    Setup,
}

/// Parse CLI options once and route the selected status operation.
/// Parameters: none.
/// Returns: the process exit status.
fn main() -> ExitCode {
    eprintln!("parameters=none");
    let mut arguments = std::env::args_os();
    if arguments
        .next()
        .is_some_and(|program| crs::is_crs(&program))
    {
        let command = arguments.next();
        let status = crs::run(command.as_deref().and_then(|value| value.to_str()));
        return ExitCode::from(status as u8);
    }
    let cli = Cli::parse();
    let code = if let Some(command) = cli.command {
        match command {
            Command::ConfigGet { key } => installer_ops::config_get(&key),
            Command::ConfigSet { key, value } => installer_ops::config_set(&key, &value),
            Command::ConfigInit => installer_ops::config_init(),
            Command::HasOpenrouterKey => installer_ops::has_openrouter_key(None),
            Command::RegisterOpencodePlugin { path } => {
                installer_ops::register_opencode_plugin(&path)
            }
            Command::WriteOpencodeCreds {
                path,
                workspace,
                cookie,
            } => installer_ops::write_opencode_creds(&path, &workspace, &cookie),
            Command::OpencodeCredsValid { path } => installer_ops::opencode_creds_valid(&path),
            Command::OpencodeWorkspaceId { path } => installer_ops::opencode_workspace_id(&path),
            Command::Setup { repo, command } => setup::run(repo, command),
            Command::Crs { command } => match command {
                CrsCommand::Setup => installer_ops::crs_setup(None),
            },
            Command::WriteCursorCreds { path, cookie } => {
                installer_ops::write_cursor_creds(&path, &cookie)
            }
            Command::CursorCredsValid { path } => installer_ops::cursor_creds_valid(&path),
            Command::CodexFailoverClick { mode, instance_id } => {
                agentic_cli_status::failover_click::run(
                    &mode,
                    instance_id.as_deref(),
                    &agentic_cli_status::failover_click::default_home(),
                )
            }
        }
    } else if cli.show {
        let target = status_path(None);
        match fs::read_to_string(&target) {
            Ok(text) => {
                print!("{text}");
                0
            }
            Err(exc) => {
                eprintln!("no status available at {}: {exc}", target.display());
                1
            }
        }
    } else if cli.once {
        logging::info("running one poll tick");
        let skip_console = |_: &str, _: &str, _: &str| false;
        let refresh = if cli.no_tmux_refresh {
            Some(&skip_console as &dyn Fn(&str, &str, &str) -> bool)
        } else {
            None
        };
        let _ = poll_once(None, None, None, refresh, None, &PollHooks::default());
        0
    } else if cli.daemon {
        run_daemon(None, PollHooks::default());
        0
    } else {
        eprintln!("specify --once, --daemon, --show, or a subcommand");
        let _ = load_config(None);
        2
    };
    let result = ExitCode::from(code as u8);
    eprintln!("{result:?}");
    result
}
