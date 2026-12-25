//! `agentic-cli-status setup` from outside: a sandbox home, stub session
//! commands, and a real terminal for the questions.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;
use tempfile::TempDir;

/// One isolated target home with stubbed session commands.
struct Sandbox {
    dir: TempDir,
}

impl Sandbox {
    /// Create the home, an empty checkout and the command stubs.
    /// Parameters: none.
    /// Returns: the sandbox.
    fn new() -> Self {
        println!("parameters=none");
        let dir = TempDir::new().unwrap();
        for name in ["home", "repo", "bin"] {
            fs::create_dir(dir.path().join(name)).unwrap();
        }
        for name in ["systemctl", "tmux", "gsettings", "gnome-extensions"] {
            let stub = dir.path().join("bin").join(name);
            fs::write(
                &stub,
                format!("#!/bin/sh\necho \"{name} $*\" >>\"$CALLS\"\n"),
            )
            .unwrap();
            fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
        }
        println!("{}", dir.path().display());
        Self { dir }
    }

    /// Resolve a path inside the sandbox.
    /// Parameters: self; relative - path below the sandbox root.
    /// Returns: the absolute path.
    fn path(&self, relative: &str) -> PathBuf {
        println!("relative={relative}");
        let path = self.dir.path().join(relative);
        println!("{}", path.display());
        path
    }

    /// Prepare a program with only the sandbox environment.
    /// Parameters: self; program - executable.
    /// Returns: the command.
    fn command(&self, program: &Path) -> Command {
        println!("program={}", program.display());
        let mut command = Command::new(program);
        command
            .env_clear()
            .env("HOME", self.path("home"))
            .env("CALLS", self.path("calls"))
            .env("ACS_LOG_DIR", self.path("log"))
            .env("ACS_INSTALL_LOG", self.path("log/install.log"))
            .env("TERM", "xterm")
            .env("SHELL", "/bin/sh")
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.path("bin").display()),
            );
        println!("None");
        command
    }

    /// Run a setup action without a terminal.
    /// Parameters: self; arguments - action; variables - extra environment.
    /// Returns: the process output.
    fn setup(&self, arguments: &[&str], variables: &[(&str, &str)]) -> Output {
        println!("arguments={arguments:?}");
        let output = self
            .command(Path::new(env!("CARGO_BIN_EXE_agentic-cli-status")))
            .arg("setup")
            .arg("--repo")
            .arg(self.path("repo"))
            .args(arguments)
            .envs(variables.iter().copied())
            .stdin(Stdio::null())
            .output()
            .unwrap();
        println!("{output:?}");
        output
    }

    /// Run a setup action in a pseudo-terminal, answering each question once it
    /// appears.
    /// Parameters: self; action - setup arguments; dialogue - question fragment
    /// and answer pairs, in order.
    /// Returns: the exit status and the screen text.
    fn converse(&self, action: &str, dialogue: &[(&str, &str)]) -> (i32, String) {
        println!("action={action}");
        let screen = self.path("screen");
        let _ = fs::remove_file(&screen);
        let line = format!(
            "{} setup --repo {} {action}",
            env!("CARGO_BIN_EXE_agentic-cli-status"),
            self.path("repo").display()
        );
        let mut child = self
            .command(Path::new("script"))
            .args(["-qefc", &line])
            .arg(&screen)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let mut keyboard = child.stdin.take().unwrap();
        let mut seen = 0;
        for (question, answer) in dialogue {
            seen = wait_for(&screen, question, seen);
            keyboard.write_all(answer.as_bytes()).unwrap();
            keyboard.write_all(b"\r").unwrap();
        }
        let status = child.wait().unwrap().code().unwrap();
        drop(keyboard);
        let text = String::from_utf8_lossy(&fs::read(&screen).unwrap()).into_owned();
        println!("{status}\n{text}");
        (status, text)
    }

    /// Read the poller config.
    /// Parameters: self; pointer - JSON pointer.
    /// Returns: the value there.
    fn config(&self, pointer: &str) -> Value {
        println!("pointer={pointer}");
        let text = fs::read(self.path("home/.config/agentic-cli-status/config.json")).unwrap();
        let config: Value = serde_json::from_slice(&text).unwrap();
        let value = config.pointer(pointer).cloned().unwrap_or(Value::Null);
        println!("{value}");
        value
    }
}

/// Wait until text appears on the recorded screen.
/// Parameters: screen - typescript file; text - expected fragment; from - byte
/// offset where the search starts.
/// Returns: the offset after the match.
fn wait_for(screen: &Path, text: &str, from: usize) -> usize {
    println!("text={text} from={from}");
    for _ in 0..200 {
        let seen = fs::read(screen).unwrap_or_default();
        let start = from.min(seen.len());
        let found = seen[start..]
            .windows(text.len())
            .position(|window| window == text.as_bytes());
        if let Some(position) = found {
            let end = start + position + text.len();
            println!("{end}");
            return end;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!(
        "{text:?} not shown: {}",
        String::from_utf8_lossy(&fs::read(screen).unwrap_or_default())
    );
}

/// Ask again after a bad answer, then save both options.
/// Parameters: none.
/// Returns: None.
#[test]
fn monitor_options_are_asked_until_valid() {
    println!("parameters=none");
    let sandbox = Sandbox::new();
    let (status, screen) = sandbox.converse(
        "configure codex",
        &[
            ("[auto|headless|tmux]: ", "\u{15}sideways"),
            ("Enter auto, headless, or tmux.", "\u{15}tmux"),
            ("(>=60): ", "\u{15}59"),
            ("60 or more.", "\u{15}900"),
        ],
    );
    assert_eq!(status, 0);
    assert!(screen.contains("codex monitoring reconfigured: source=tmux stale_after=900s."));
    assert_eq!(sandbox.config("/clis/codex/source"), "tmux");
    assert_eq!(sandbox.config("/clis/codex/stale_after_seconds"), 900);
    println!("None");
}

/// Keep the prefilled answers when Enter is pressed alone.
/// Parameters: none.
/// Returns: None.
#[test]
fn enter_keeps_the_current_values() {
    println!("parameters=none");
    let sandbox = Sandbox::new();
    let (status, _) = sandbox.converse(
        "configure claude_code",
        &[
            ("[auto|headless|tmux]: ", ""),
            ("(>=60): ", ""),
            ("429 lockouts): ", ""),
        ],
    );
    assert_eq!(status, 0);
    assert_eq!(sandbox.config("/clis/claude_code/source"), "auto");
    assert_eq!(
        sandbox.config("/clis/claude_code/endpoint_min_interval_seconds"),
        180
    );
    println!("None");
}

/// Stop the whole installer on Ctrl+C at an editable question.
/// Parameters: none.
/// Returns: None.
#[test]
fn interrupt_stops_without_saving() {
    println!("parameters=none");
    let sandbox = Sandbox::new();
    let (status, _) = sandbox.converse("configure-polling-rate", &[("default 5): ", "\u{3}")]);
    assert_ne!(status, 0);
    assert!(!sandbox
        .path("home/.config/agentic-cli-status/config.json")
        .exists());
    println!("None");
}

/// Save OpenCode Go credentials pasted at the terminal, readable by the owner only.
/// Parameters: none.
/// Returns: None.
#[test]
fn opencode_credentials_can_be_pasted() {
    println!("parameters=none");
    let sandbox = Sandbox::new();
    let (status, screen) = sandbox.converse(
        "configure opencode_go",
        &[
            ("(default 1): ", ""),
            ("workspace ID: ", "nope"),
            ("workspace URL.", "\u{15}wrk_abc123"),
            ("(default 2): ", "1"),
            ("auth cookie: ", "Fe26.2-a-long-enough-cookie-value"),
        ],
    );
    assert_eq!(status, 0);
    assert!(screen.contains("OpenCode Go credentials saved"));
    let file = sandbox.path("home/.config/opencode/opencode-go-usage.json");
    let saved: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved["workspaceId"], "wrk_abc123");
    assert_eq!(saved["authCookie"], "Fe26.2-a-long-enough-cookie-value");
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    println!("None");
}

/// Import the OpenRouter key from the checkout without a terminal, restart only
/// an installed service, and show no key, old or new.
/// Parameters: none.
/// Returns: None.
#[test]
fn openrouter_key_is_imported_and_never_shown() {
    println!("parameters=none");
    let sandbox = Sandbox::new();
    let refused = sandbox.setup(&["configure", "openrouter"], &[]);
    assert_eq!(refused.status.code(), Some(1));
    fs::write(
        sandbox.path("repo/.env"),
        "OPENROUTER_MANAGEMENT_API_KEY=\"new-secret\"\r\n",
    )
    .unwrap();
    fs::write(
        sandbox.path("home/.bashrc"),
        "export OPENROUTER_MANAGEMENT_API_KEY=old-secret\n",
    )
    .unwrap();
    let units = sandbox.path("home/.config/systemd/user");
    fs::create_dir_all(&units).unwrap();
    fs::write(units.join("agentic-cli-status.service"), "").unwrap();
    let output = sandbox.setup(
        &["configure", "openrouter"],
        &[("OPENROUTER_MANAGEMENT_API_KEY", "shell-secret")],
    );
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(stdout.contains("OpenRouter monitoring reconfigured"));
    assert!(stderr.contains("already exists in the current environment"));
    assert!(stderr.contains(".bashrc"));
    let log = fs::read_to_string(sandbox.path("log/install.log")).unwrap();
    assert!(![stdout, stderr, log].concat().contains("-secret"));
    let env = sandbox.path("home/.config/agentic-cli-status/.env");
    assert_eq!(
        fs::read_to_string(&env).unwrap(),
        "OPENROUTER_MANAGEMENT_API_KEY=new-secret\n"
    );
    assert_eq!(
        fs::metadata(&env).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let calls = fs::read_to_string(sandbox.path("calls")).unwrap();
    assert!(calls.contains("systemctl --user restart agentic-cli-status.service"));
    println!("None");
}

/// Refuse a polling rate outside the range and leave no config behind.
/// Parameters: none.
/// Returns: None.
#[test]
fn polling_rate_is_checked() {
    println!("parameters=none");
    let sandbox = Sandbox::new();
    for rate in ["4", "3601", "fast"] {
        let output = sandbox.setup(
            &["apply-polling-rate"],
            &[("ACS_POLL_INTERVAL_SECONDS", rate)],
        );
        assert_eq!(output.status.code(), Some(1), "{rate}");
    }
    let output = sandbox.setup(
        &["apply-polling-rate"],
        &[("ACS_POLL_INTERVAL_SECONDS", "42")],
    );
    assert!(output.status.success());
    assert_eq!(sandbox.config("/poll_interval_seconds"), 42);
    println!("None");
}
