//! Tests: commands.
#![allow(unused_imports)]
use super::*;
use crate::tmux::*;
use crate::test_support::{write_codex_auth, Sandbox};
use std::sync::Mutex;

    #[test]
    pub fn codex_monitor_uses_usage_command() {
        assert_eq!(slash_command("codex"), Some("/usage"));
    }

    #[test]
    pub fn opencode_go_monitor_uses_ogc_usage_command() {
        assert_eq!(slash_command("opencode_go"), Some("/ogc-usage"));
    }

    #[test]
    pub fn openrouter_enabled_does_not_keyerror() {
        let sandbox = Sandbox::new();
        let tmux = FakeTmux {
            calls: Mutex::new(Vec::new()),
            has_session: true,
            captures: Mutex::new(Vec::new()),
            codex_home_env: None,
        };
        let ids = vec!["codex".into(), "openrouter".into()];
        assert!(ensure_console("acs", &ids, &sandbox.home, &tmux, true, &[],));
        assert_eq!(
            tmux_console_cli_ids(&["codex".into(), "openrouter".into(), "grok".into()]),
            vec!["codex".to_string(), "grok".to_string()]
        );
    }

    #[test]
    pub fn new_session_and_window_set_suppression_env() {
        let sandbox = Sandbox::new();
        let bin = sandbox.home.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for name in ["opencode", "codex"] {
            std::fs::write(bin.join(name), "#!/bin/sh\n").unwrap();
            use std::os::unix::fs::PermissionsExt;
            let mut p = std::fs::metadata(bin.join(name)).unwrap().permissions();
            p.set_mode(0o755);
            std::fs::set_permissions(bin.join(name), p).unwrap();
        }
        let original_path = std::env::var_os("PATH");
        unsafe {
            std::env::set_var("PATH", format!("{}:/usr/bin", bin.display()));
        }
        write_codex_auth(&sandbox.home.join(".codex"));
        let tmux = FakeTmux {
            calls: Mutex::new(Vec::new()),
            has_session: false,
            captures: Mutex::new(Vec::new()),
            codex_home_env: None,
        };
        assert!(ensure_console(
            "acs",
            &["opencode_go".into(), "codex".into()],
            &sandbox.home,
            &tmux,
            true,
            &[],
        ));
        let calls = tmux.calls.lock().unwrap().clone();
        let creations: Vec<_> = calls
            .iter()
            .filter(|c| {
                c.first().map(String::as_str) == Some("new-session")
                    || c.first().map(String::as_str) == Some("new-window")
            })
            .cloned()
            .collect();
        assert_eq!(creations[0][0], "new-session");
        assert_eq!(creations[1][0], "new-window");
        for args in &creations {
            let joined = args.join(" ");
            assert!(joined.contains("-e ATTS_SUPPRESS_ANNOUNCEMENTS=1"));
            assert!(joined.contains("-e CODEX_AGENT_SKIP_TRACKER=1"));
        }
        unsafe {
            match original_path {
                Some(p) => std::env::set_var("PATH", p),
                None => std::env::remove_var("PATH"),
            }
        }
    }

    #[test]
    pub fn prefers_managed_codex_over_service_path() {
        let sandbox = Sandbox::new();
        let managed = sandbox
            .home
            .join(".local/share/linux_codex_claude_code_setup/npm/bin/codex");
        std::fs::create_dir_all(managed.parent().unwrap()).unwrap();
        std::fs::write(&managed, "#!/bin/sh\n").unwrap();
        assert_eq!(resolve_cli_binary("codex", &sandbox.home), Some(managed));
    }

    #[test]
    pub fn codex_console_uses_no_daemon_when_installed_cli_supports_it() {
        let sandbox = Sandbox::new();
        let bin = sandbox
            .home
            .join(".local/share/linux_codex_claude_code_setup/npm/bin/codex");
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        std::fs::write(&bin, "#!/bin/sh\nprintf '%s\\n' '  --no-daemon'\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(&bin).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&bin, permissions).unwrap();
        let codex_home = sandbox.home.join(".codex-account-2");
        write_codex_auth(&codex_home);
        let tmux = FakeTmux {
            calls: Mutex::new(Vec::new()),
            has_session: true,
            captures: Mutex::new(Vec::new()),
            codex_home_env: None,
        };
        ensure_console(
            "acs",
            &["codex".into()],
            &sandbox.home,
            &tmux,
            true,
            &[CodexConsole {
                window: "codex-2".into(),
                home: codex_home,
                instance_id: Some(2),
            }],
        );
        let calls = tmux.calls.lock().unwrap();
        let created = calls
            .iter()
            .find(|args| args.first().map(String::as_str) == Some("new-window"))
            .unwrap();
        assert_eq!(
            created[created.len() - 2..],
            [bin.display().to_string(), "--no-daemon".into()]
        );
    }

    #[test]
    pub fn slash_commands_submit_with_enter_not_literal_newline() {
        let tmux = FakeTmux {
            calls: Mutex::new(Vec::new()),
            has_session: true,
            captures: Mutex::new(Vec::new()),
            codex_home_env: None,
        };
        let delays = std::cell::RefCell::new(Vec::new());
        assert!(send_codex_usage_menu(&tmux, "acs:codex", &|seconds| {
            delays.borrow_mut().push(seconds);
        }));
        assert_eq!(*delays.borrow(), vec![0.1, 0.1, 0.3]);
        assert!(send_slash(&tmux, "acs:codex", "/status", &noop_sleep));
        let calls = tmux.calls.lock().unwrap();
        for command in ["/usage", "/status"] {
            let index = calls
                .iter()
                .position(|call| call.last().map(String::as_str) == Some(command))
                .unwrap();
            assert_eq!(calls[index + 1].last().unwrap(), "Enter");
        }
        assert!(!calls.iter().flatten().any(|arg| arg.contains('\n')));
    }

    #[test]
    pub fn falls_back_to_known_install_dirs() {
        let sandbox = Sandbox::new();
        let grok = sandbox.home.join(".grok").join("bin").join("grok");
        std::fs::create_dir_all(grok.parent().unwrap()).unwrap();
        std::fs::write(&grok, "#!/bin/sh\n").unwrap();
        let original_path = std::env::var_os("PATH");
        unsafe { std::env::set_var("PATH", "") };
        assert_eq!(resolve_cli_binary("grok", &sandbox.home), Some(grok));
        unsafe {
            match original_path {
                Some(p) => std::env::set_var("PATH", p),
                None => std::env::remove_var("PATH"),
            }
        }
    }

    #[test]
    pub fn missing_binary_returns_none() {
        let sandbox = Sandbox::new();
        let original_path = std::env::var_os("PATH");
        unsafe { std::env::set_var("PATH", "") };
        assert!(resolve_cli_binary("claude_code", &sandbox.home).is_none());
        unsafe {
            match original_path {
                Some(p) => std::env::set_var("PATH", p),
                None => std::env::remove_var("PATH"),
            }
        }
    }

    pub fn sent_key_payloads(calls: &[Vec<String>]) -> Vec<String> {
        calls
            .iter()
            .filter(|c| c.first().map(String::as_str) == Some("send-keys"))
            .filter_map(|c| c.get(3).cloned())
            .collect()
    }

    #[test]
    pub fn reads_codex_home_from_proc_environ() {
        let pid = std::process::id().to_string();
        let path = read_proc_environ_var(&pid, "PATH");
        assert!(
            path.as_deref().is_some_and(|value| !value.is_empty()),
            "current process should expose PATH in /proc/pid/environ"
        );
        assert!(read_proc_environ_var("not-a-pid", "PATH").is_none());
    }
