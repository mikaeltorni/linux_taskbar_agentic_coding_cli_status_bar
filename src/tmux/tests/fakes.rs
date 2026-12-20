//! Tests: fakes.
#![allow(unused_imports)]
use super::*;
use crate::tmux::*;
use crate::test_support::{write_codex_auth, Sandbox};
use std::sync::Mutex;

    pub struct FakeTmux {
        pub calls: Mutex<Vec<Vec<String>>>,
        pub has_session: bool,
        pub captures: Mutex<Vec<String>>,
        pub codex_home_env: Option<String>,
    }

    impl TmuxRunner for FakeTmux {
        fn run(&self, args: &[String]) -> (i32, String, String) {
            self.calls.lock().unwrap().push(args.to_vec());
            if args.first().map(String::as_str) == Some("has-session") {
                return (
                    if self.has_session { 0 } else { 1 },
                    String::new(),
                    String::new(),
                );
            }
            if args.first().map(String::as_str) == Some("list-windows") {
                return (0, "codex\n".into(), String::new());
            }
            if args.first().map(String::as_str) == Some("list-panes") {
                return (0, "1\n".into(), String::new());
            }
            if args.first().map(String::as_str) == Some("capture-pane") {
                let mut caps = self.captures.lock().unwrap();
                let stdout = if caps.is_empty() {
                    String::new()
                } else {
                    caps.remove(0)
                };
                return (0, stdout, String::new());
            }
            (0, String::new(), String::new())
        }

        fn process_codex_home(&self, _pid: &str) -> Option<String> {
            self.codex_home_env.clone()
        }

        fn process_age_seconds(&self, _pid: &str) -> Option<f64> {
            None
        }

        fn process_cmdline(&self, _pid: &str) -> Option<String> {
            None
        }
    }

    pub const CODEX_READY_PANE: &str = "› Ask Codex to do anything\n  ? for shortcuts\n";

    pub const CODEX_SIGN_IN_PANE: &str = "  Welcome to Codex, OpenAI's command-line coding agent\n\
        \n  Sign in with ChatGPT to use Codex as part of your paid plan\n\
        > 1. Sign in with ChatGPT\n  2. Sign in with Device Code\n\
        \n  3. Provide your own API key\n  Press enter to continue\n";

    pub const CODEX_LOGIN_IN_PROGRESS_PANE: &str = "  Finish signing in via your browser\n\
        \n  If the link doesn't open automatically, open the following link to authenticate:\n\
        \n  https://auth.openai.com/oauth/authorize?client_id=app\n";

    /// Build a fake tmux whose capture-pane calls return `captures` in order.
    ///
    /// Parameters: captures - pane texts returned by successive captures.
    /// Returns: the fake runner.
    pub fn fake_with_captures(captures: &[&str]) -> FakeTmux {
        println!("captures={captures:?}");
        let fake = FakeTmux {
            calls: Mutex::new(Vec::new()),
            has_session: true,
            captures: Mutex::new(captures.iter().map(|text| (*text).to_string()).collect()),
            codex_home_env: None,
        };
        println!("FakeTmux(captures={})", captures.len());
        fake
    }

    /// Return every send-keys call the fake runner recorded.
    ///
    /// Parameters: tmux - fake runner after the capture under test.
    /// Returns: the recorded send-keys argument lists.
    pub fn send_keys_calls(tmux: &FakeTmux) -> Vec<Vec<String>> {
        println!("tmux=FakeTmux");
        let calls: Vec<Vec<String>> = tmux
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.first().map(String::as_str) == Some("send-keys"))
            .cloned()
            .collect();
        println!("{calls:?}");
        calls
    }

    /// Fake runner that records ACC login-console requests.
    pub struct LoginFake {
        pub inner: FakeTmux,
        pub requests: Mutex<Vec<i64>>,
    }

    impl TmuxRunner for LoginFake {
        fn run(&self, args: &[String]) -> (i32, String, String) {
            self.inner.run(args)
        }

        fn request_codex_login_console(&self, instance_id: i64) -> bool {
            self.requests.lock().unwrap().push(instance_id);
            true
        }
    }

    /// Build a login-recording fake whose captures return `captures` in order.
    ///
    /// Parameters: captures - pane texts returned by successive captures.
    /// Returns: the fake runner.
    pub fn login_fake(captures: &[&str]) -> LoginFake {
        println!("captures={captures:?}");
        let fake = LoginFake {
            inner: fake_with_captures(captures),
            requests: Mutex::new(Vec::new()),
        };
        println!("LoginFake");
        fake
    }

    /// tmux runner that reports the windows it was told exist and answers
    /// `CODEX_HOME` per window, the way two separate account consoles do.
    pub struct MultiWindowTmux {
        pub calls: Mutex<Vec<Vec<String>>>,
        pub windows: Vec<String>,
        pub homes: std::collections::HashMap<String, String>,
        /// Age every pane reports; None keeps the panes old enough to judge.
        pub pane_age_seconds: Option<f64>,
        /// Optional `/proc/<pid>/cmdline` per window pid (window name).
        pub cmdlines: std::collections::HashMap<String, String>,
    }

    impl TmuxRunner for MultiWindowTmux {
        fn run(&self, args: &[String]) -> (i32, String, String) {
            self.calls.lock().unwrap().push(args.to_vec());
            match args.first().map(String::as_str) {
                Some("has-session") => (0, String::new(), String::new()),
                Some("list-windows") => {
                    (0, format!("{}\n", self.windows.join("\n")), String::new())
                }
                // The pane "pid" is the window name so the fake can answer a
                // different CODEX_HOME per console.
                Some("list-panes") => {
                    let target = args.get(2).cloned().unwrap_or_default();
                    let window = target.split(':').next_back().unwrap_or("").to_string();
                    (0, format!("{window}\n"), String::new())
                }
                _ => (0, String::new(), String::new()),
            }
        }

        fn process_codex_home(&self, pid: &str) -> Option<String> {
            self.homes.get(pid).cloned()
        }

        fn process_age_seconds(&self, _pid: &str) -> Option<f64> {
            self.pane_age_seconds
        }

        fn process_cmdline(&self, pid: &str) -> Option<String> {
            self.cmdlines.get(pid).cloned()
        }
    }

    pub fn install_fake_codex(home: &Path) -> Option<std::ffi::OsString> {
        let bin = home.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("codex"), "#!/bin/sh\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        let mut mode = std::fs::metadata(bin.join("codex")).unwrap().permissions();
        mode.set_mode(0o755);
        std::fs::set_permissions(bin.join("codex"), mode).unwrap();
        let original = std::env::var_os("PATH");
        unsafe {
            std::env::set_var("PATH", format!("{}:/usr/bin", bin.display()));
        }
        original
    }

    pub fn restore_path(original: Option<std::ffi::OsString>) {
        unsafe {
            match original {
                Some(path) => std::env::set_var("PATH", path),
                None => std::env::remove_var("PATH"),
            }
        }
    }
