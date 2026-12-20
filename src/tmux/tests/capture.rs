//! Tests: capture.
#![allow(unused_imports)]
use super::*;
use crate::tmux::*;
use crate::test_support::{write_codex_auth, Sandbox};
use std::sync::Mutex;

    #[test]
    pub fn codex_combines_usage_allowance_with_status_breakdown() {
        let tmux = FakeTmux {
            calls: Mutex::new(Vec::new()),
            has_session: true,
            captures: Mutex::new(vec![
                CODEX_READY_PANE.into(),
                "Usage\n› 1. Show usage\n  2. Redeem usage limit reset\nYou have 1 usage limit reset available.\n".into(),
                "5h limit: 99% left\nWeekly limit: 9% left\n".into(),
            ]),
            codex_home_env: None,
        };
        let text = refresh_and_capture("acs", "codex", "codex", &noop_sleep, &tmux).unwrap();
        assert!(text.contains("1 usage limit reset available"));
        assert!(text.contains("Weekly limit: 9% left"));
        let calls = tmux.calls.lock().unwrap().clone();
        let send_keys: Vec<_> = calls
            .iter()
            .filter(|c| c.first().map(String::as_str) == Some("send-keys"))
            .cloned()
            .collect();
        let expected: Vec<String> = ["send-keys", "-t", "acs:codex", "-l", "/status"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        assert!(send_keys.iter().any(|c| c == &expected));
        let payloads = sent_key_payloads(&calls);
        assert!(
            !payloads.iter().any(|k| k.contains("daily")),
            "typed /usage must not become /usage daily: {payloads:?}"
        );
        let usage_send = send_keys
            .iter()
            .find(|c| c.iter().any(|k| k.contains("/usage")))
            .expect("/usage must be typed");
        assert_eq!(
            usage_send,
            &["send-keys", "-t", "acs:codex", "-l", "/usage"]
                .iter()
                .map(|s| (*s).to_string())
                .collect::<Vec<_>>(),
            "submit bare /usage with a separate Enter key: {send_keys:?}"
        );
        assert!(
            !usage_send
                .iter()
                .any(|k| k == "2" || k == "Down" || k == "BSpace"),
            "must not enter the redeem menu action: {usage_send:?}"
        );
    }

    #[test]
    pub fn codex_retries_status_until_rate_limits_render() {
        let tmux = FakeTmux {
            calls: Mutex::new(Vec::new()),
            has_session: true,
            captures: Mutex::new(vec![
                CODEX_READY_PANE.into(),
                "Usage\n› 1. Show usage\nYou have 2 usage limit resets available.\n".into(),
                "Refresh requested; run /status again shortly.\n".into(),
                "5h limit: 99% left (resets 20:12)\nWeekly limit: 9% left\n".into(),
            ]),
            codex_home_env: None,
        };
        let text = refresh_and_capture("acs", "codex", "codex", &noop_sleep, &tmux).unwrap();
        assert!(text.contains("2 usage limit resets available"));
        assert!(text.contains("5h limit: 99% left"));
        let payloads = sent_key_payloads(&tmux.calls.lock().unwrap());
        assert!(
            !payloads.iter().any(|k| k.contains("daily")),
            "typed /usage must not become /usage daily: {payloads:?}"
        );
        let calls = tmux.calls.lock().unwrap().clone();
        let expected: Vec<String> = ["send-keys", "-t", "acs:codex", "-l", "/status"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let status_sends = calls.iter().filter(|c| *c == &expected).count();
        assert_eq!(status_sends, 2);
    }

    #[test]
    pub fn codex_window_sets_selected_codex_home() {
        let sandbox = Sandbox::new();
        let bin = sandbox.home.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("codex"), "#!/bin/sh\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        let mut p = std::fs::metadata(bin.join("codex")).unwrap().permissions();
        p.set_mode(0o755);
        std::fs::set_permissions(bin.join("codex"), p).unwrap();
        let original_path = std::env::var_os("PATH");
        unsafe {
            std::env::set_var("PATH", format!("{}:/usr/bin", bin.display()));
        }
        let extra = sandbox.home.join(".codex-account-2");
        write_codex_auth(&extra);
        let tmux = FakeTmux {
            calls: Mutex::new(Vec::new()),
            has_session: false,
            captures: Mutex::new(Vec::new()),
            codex_home_env: None,
        };
        assert!(ensure_console(
            "acs",
            &["codex".into()],
            &sandbox.home,
            &tmux,
            true,
            &[CodexConsole {
                window: "codex".into(),
                home: extra.clone(),
                instance_id: Some(1),
            }],
        ));
        let calls = tmux.calls.lock().unwrap().clone();
        let creation = calls
            .iter()
            .find(|c| c.first().map(String::as_str) == Some("new-session"))
            .unwrap();
        assert!(creation
            .iter()
            .any(|arg| arg == &format!("CODEX_HOME={}", extra.display())));
        unsafe {
            match original_path {
                Some(path) => std::env::set_var("PATH", path),
                None => std::env::remove_var("PATH"),
            }
        }
    }
