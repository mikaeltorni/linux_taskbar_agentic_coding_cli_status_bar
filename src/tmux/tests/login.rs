//! Tests: login.
#![allow(unused_imports)]
use super::*;
use crate::tmux::*;
use crate::test_support::{write_codex_auth, Sandbox};
use std::sync::Mutex;

    /// A signed-out console asks ACC for that account's login console once.
    ///
    /// Repeated polls of the same sign-in screen must not open more consoles;
    /// a later sign-out after the account recovered asks again.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn signed_out_console_requests_one_acc_login_console() {
        println!("parameters=none");
        let tmux = login_fake(&[
            CODEX_SIGN_IN_PANE,
            CODEX_SIGN_IN_PANE,
            CODEX_LOGIN_IN_PROGRESS_PANE,
        ]);
        for _ in 0..3 {
            assert!(refresh_and_capture("acs", "codex", "codex-31", &noop_sleep, &tmux).is_none());
        }
        assert_eq!(*tmux.requests.lock().unwrap(), vec![31]);
        assert_eq!(send_keys_calls(&tmux.inner), Vec::<Vec<String>>::new());

        let tmux_again = login_fake(&[CODEX_READY_PANE, "", CODEX_SIGN_IN_PANE]);
        let _ = refresh_and_capture("acs", "codex", "codex-31", &noop_sleep, &tmux_again);
        assert!(tmux_again.requests.lock().unwrap().is_empty());
        let tmux_signed_out = login_fake(&[CODEX_SIGN_IN_PANE]);
        let _ = refresh_and_capture("acs", "codex", "codex-31", &noop_sleep, &tmux_signed_out);
        assert_eq!(*tmux_signed_out.requests.lock().unwrap(), vec![31]);
        println!("None");
    }

    /// The historical `codex` window belongs to ACC instance 1.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn primary_codex_window_requests_instance_one() {
        println!("parameters=none");
        assert_eq!(codex_console_instance_id("codex"), Some(1));
        assert_eq!(codex_console_instance_id("codex-2"), Some(2));
        assert_eq!(codex_console_instance_id("codex-x"), None);
        assert_eq!(codex_console_instance_id("grok"), None);
        println!("None");
    }

    /// Blank, signed-in and unrecognised windows never ask for a login console.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn only_signed_out_codex_consoles_request_login() {
        println!("parameters=none");
        for (window, pane) in [
            ("codex-32", ""),
            ("codex-33", CODEX_READY_PANE),
            ("codex-x", CODEX_SIGN_IN_PANE),
        ] {
            let tmux = login_fake(&[pane]);
            let _ = refresh_and_capture("acs", "codex", window, &noop_sleep, &tmux);
            assert!(tmux.requests.lock().unwrap().is_empty(), "{window} {pane:?}");
        }
        println!("None");
    }

    /// The test fakes never launch a real ACC login console.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn default_runner_hook_does_not_open_a_console() {
        println!("parameters=none");
        let tmux = fake_with_captures(&[CODEX_SIGN_IN_PANE]);
        assert!(!tmux.request_codex_login_console(34));
        println!("None");
    }

    /// The production request runs `acc ca instance login N` from the home's bin.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn acc_login_console_command_targets_the_instance() {
        println!("parameters=none");
        let home = Path::new("/home/test");
        assert_eq!(
            acc_login_console_command(home, 3),
            vec![
                "/home/test/.local/bin/acc".to_string(),
                "ca".into(),
                "instance".into(),
                "login".into(),
                "3".into(),
            ]
        );
        println!("None");
    }

    /// Keep first-run Grok and Claude sign-in in their user's terminal.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn grok_and_claude_never_start_detached_logins() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        let bin = sandbox.home.join(".local/bin");
        fs::create_dir_all(&bin).unwrap();
        for program in ["grok", "claude"] {
            fs::write(bin.join(program), "#!/bin/sh\nexit 0\n").unwrap();
        }
        let tmux = FakeTmux {
            calls: Mutex::new(Vec::new()),
            has_session: false,
            captures: Mutex::new(Vec::new()),
            codex_home_env: None,
        };
        assert!(!ensure_console(
            "acs",
            &["grok".into(), "claude_code".into()],
            &sandbox.home,
            &tmux,
            true,
            &[],
        ));
        let calls = tmux.calls.lock().unwrap();
        assert!(!calls.iter().any(|args| matches!(args[0].as_str(), "new-window" | "new-session")));
        println!("None");
    }

    /// Require a configured second account before spawning ACC login assistance.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn account_login_console_requires_registered_multiple_instances() {
        println!("parameters=none");
        use std::os::unix::fs::PermissionsExt;

        let sandbox = Sandbox::new();
        let acc = sandbox.home.join(".local/bin/acc");
        fs::create_dir_all(acc.parent().unwrap()).unwrap();
        fs::write(&acc, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&acc, fs::Permissions::from_mode(0o755)).unwrap();
        let registry = sandbox
            .home
            .join(".local/state/codex-agent-tracker/codex-instances.json");
        fs::create_dir_all(registry.parent().unwrap()).unwrap();

        assert!(!spawn_acc_login_console(&sandbox.home, 1));
        let primary = serde_json::json!({"id": 1, "home": sandbox.home.join(".codex")});
        fs::write(&registry, serde_json::json!({"instances": [&primary]}).to_string()).unwrap();
        assert!(!spawn_acc_login_console(&sandbox.home, 1));
        let extra = serde_json::json!({"id": 2, "home": sandbox.home.join(".codex-account-2")});
        fs::write(&registry, serde_json::json!({"instances": [primary, extra]}).to_string()).unwrap();
        assert!(!spawn_acc_login_console(&sandbox.home, 3));
        assert!(spawn_acc_login_console(&sandbox.home, 2));
        println!("None");
    }
