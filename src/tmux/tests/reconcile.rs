//! Tests: reconcile.
#![allow(unused_imports)]
use super::*;
use crate::tmux::*;
use crate::test_support::{write_codex_auth, Sandbox};
use std::sync::Mutex;

    #[test]
    pub fn instance_two_gets_its_own_console_window() {
        assert_eq!(codex_console_window(1), "codex");
        assert_eq!(codex_console_window(2), "codex-2");
        assert_eq!(codex_console_window(3), "codex-3");
    }

    #[test]
    pub fn every_registered_account_gets_a_console_of_its_own() {
        // The reboot case: neither login has a rollout newer than the boot, so
        // both need their own /status console to report a 5h limit.
        let sandbox = Sandbox::new();
        let original_path = install_fake_codex(&sandbox.home);
        let first = sandbox.home.join(".codex");
        let second = sandbox.home.join(".codex-account-2");
        write_codex_auth(&first);
        write_codex_auth(&second);
        let tmux = MultiWindowTmux {
            pane_age_seconds: None,
            calls: Mutex::new(Vec::new()),
            windows: vec!["codex".into()],
            homes: std::collections::HashMap::from([(
                "codex".to_string(),
                first.display().to_string(),
            )]),
            cmdlines: std::collections::HashMap::new(),
        };
        assert!(ensure_console(
            "acs",
            &["codex".into()],
            &sandbox.home,
            &tmux,
            true,
            &[
                CodexConsole {
                    window: "codex".into(),
                    home: first.clone(),
                    instance_id: Some(1),
                },
                CodexConsole {
                    window: "codex-2".into(),
                    home: second.clone(),
                    instance_id: Some(2),
                },
            ],
        ));
        let calls = tmux.calls.lock().unwrap().clone();
        let created: Vec<&Vec<String>> = calls
            .iter()
            .filter(|c| c.first().map(String::as_str) == Some("new-window"))
            .collect();
        assert_eq!(created.len(), 1, "only the missing account is created");
        let joined = created[0].join(" ");
        assert!(joined.contains("-n codex-2"), "{joined}");
        assert!(
            joined.contains(&format!("CODEX_HOME={}", second.display())),
            "{joined}"
        );
        assert!(
            !calls
                .iter()
                .any(|c| c.first().map(String::as_str) == Some("kill-window")),
            "a console already on its own account is left running"
        );
        // The launcher re-exports CODEX_HOME for the selected account, so the
        // window has to name the account it belongs to or it comes back logged
        // into the other one and is torn down on the next tick.
        assert!(joined.contains("ACC_CODEX_INSTANCE=2"), "{joined}");
        restore_path(original_path);
    }

    #[test]
    pub fn a_starting_console_is_left_to_settle_instead_of_recreated() {
        // A pane that is still walking its launcher exec chain reports the
        // pre-exec CODEX_HOME. Killing it then restarts that wait every tick,
        // so the account never lives long enough to answer /status.
        let sandbox = Sandbox::new();
        let original_path = install_fake_codex(&sandbox.home);
        let second = sandbox.home.join(".codex-account-2");
        write_codex_auth(&second);
        let tmux = MultiWindowTmux {
            pane_age_seconds: Some(3.0),
            calls: Mutex::new(Vec::new()),
            windows: vec!["codex-2".into()],
            homes: std::collections::HashMap::from([(
                "codex-2".to_string(),
                sandbox.home.join(".codex").display().to_string(),
            )]),
            cmdlines: std::collections::HashMap::new(),
        };
        assert!(ensure_console(
            "acs",
            &["codex".into()],
            &sandbox.home,
            &tmux,
            true,
            &[CodexConsole {
                window: "codex-2".into(),
                home: second,
                instance_id: Some(2),
            }],
        ));
        let calls = tmux.calls.lock().unwrap().clone();
        assert!(
            !calls
                .iter()
                .any(|c| c.first().map(String::as_str) == Some("kill-window")),
            "a console younger than the settle window is left alone"
        );
        restore_path(original_path);
    }

    #[test]
    pub fn a_settled_console_on_the_wrong_account_is_recreated() {
        let sandbox = Sandbox::new();
        let original_path = install_fake_codex(&sandbox.home);
        let second = sandbox.home.join(".codex-account-2");
        write_codex_auth(&second);
        let tmux = MultiWindowTmux {
            pane_age_seconds: Some(CONSOLE_SETTLE_SECONDS + 1.0),
            calls: Mutex::new(Vec::new()),
            windows: vec!["codex-2".into()],
            homes: std::collections::HashMap::from([(
                "codex-2".to_string(),
                sandbox.home.join(".codex").display().to_string(),
            )]),
            cmdlines: std::collections::HashMap::new(),
        };
        assert!(ensure_console(
            "acs",
            &["codex".into()],
            &sandbox.home,
            &tmux,
            true,
            &[CodexConsole {
                window: "codex-2".into(),
                home: second,
                instance_id: Some(2),
            }],
        ));
        let calls = tmux.calls.lock().unwrap().clone();
        let killed: Vec<&Vec<String>> = calls
            .iter()
            .filter(|c| c.first().map(String::as_str) == Some("kill-window"))
            .collect();
        assert_eq!(killed.len(), 1, "the stale login is rebuilt once settled");
        assert_eq!(killed[0][2], "acs:codex-2");
        restore_path(original_path);
    }

    /// Keep an authenticated console alive after the managed launcher execs its native payload.
    /// Parameters: none.
    /// Returns: None after repeated public console reconciliation preserves the pane.
    #[test]
    pub fn managed_native_console_survives_repeated_reconciliation() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        let managed = sandbox
            .home
            .join(".local/share/linux_codex_claude_code_setup/npm/bin/codex");
        std::fs::create_dir_all(managed.parent().unwrap()).unwrap();
        std::fs::write(&managed, "#!/bin/sh\n").unwrap();
        let native = managed.with_file_name("codex-native");
        let vendor = managed.parent().unwrap().join("vendor-codex");
        std::fs::write(&vendor, "native payload fixture").unwrap();
        std::os::unix::fs::symlink(&vendor, &native).unwrap();
        let first = sandbox.home.join(".codex");
        write_codex_auth(&first);
        let consoles = [CodexConsole {
            window: "codex".into(),
            home: first.clone(),
            instance_id: Some(1),
        }];
        for executable in [&managed, &native, &vendor] {
            let tmux = MultiWindowTmux {
                pane_age_seconds: None,
                calls: Mutex::new(Vec::new()),
                windows: vec!["codex".into()],
                homes: std::collections::HashMap::from([("codex".into(), first.display().to_string())]),
                cmdlines: std::collections::HashMap::from([(
                    "codex".into(),
                    format!("{}\0--no-daemon\0", executable.display()),
                )]),
            };
            for tick in 0..3 {
                assert!(ensure_console("acs", &["codex".into()], &sandbox.home, &tmux, true, &consoles));
                let calls = tmux.calls.lock().unwrap();
                assert!(!calls.iter().any(|args| matches!(args[0].as_str(), "kill-window" | "new-window" | "new-session")),
                    "{} tick {tick}: healthy console was restarted: {calls:?}", executable.display());
            }
        }
        println!("None");
    }

    #[test]
    pub fn a_console_on_an_old_codex_binary_is_recreated() {
        let sandbox = Sandbox::new();
        let original_path = install_fake_codex(&sandbox.home);
        let first = sandbox.home.join(".codex");
        write_codex_auth(&first);
        let wanted = sandbox.home.join("bin").join("codex");
        let tmux = MultiWindowTmux {
            pane_age_seconds: Some(CONSOLE_SETTLE_SECONDS + 1.0),
            calls: Mutex::new(Vec::new()),
            windows: vec!["codex".into()],
            homes: std::collections::HashMap::from([(
                "codex".to_string(),
                first.display().to_string(),
            )]),
            cmdlines: std::collections::HashMap::from([(
                "codex".to_string(),
                "node\0/usr/local/bin/codex".into(),
            )]),
        };
        assert!(ensure_console(
            "acs",
            &["codex".into()],
            &sandbox.home,
            &tmux,
            true,
            &[CodexConsole {
                window: "codex".into(),
                home: first,
                instance_id: Some(1),
            }],
        ));
        let calls = tmux.calls.lock().unwrap().clone();
        assert!(
            calls
                .iter()
                .any(|c| c.first().map(String::as_str) == Some("kill-window")),
            "a console still running /usr/local/bin/codex is rebuilt onto {}",
            wanted.display()
        );
        restore_path(original_path);
    }

    #[test]
    pub fn console_of_an_unregistered_account_is_closed() {
        let sandbox = Sandbox::new();
        let original_path = install_fake_codex(&sandbox.home);
        let first = sandbox.home.join(".codex");
        write_codex_auth(&first);
        let tmux = MultiWindowTmux {
            pane_age_seconds: None,
            calls: Mutex::new(Vec::new()),
            windows: vec!["codex".into(), "codex-3".into()],
            homes: std::collections::HashMap::from([
                ("codex".to_string(), first.display().to_string()),
                (
                    "codex-3".to_string(),
                    sandbox.home.join(".codex-account-3").display().to_string(),
                ),
            ]),
            cmdlines: std::collections::HashMap::new(),
        };
        assert!(ensure_console(
            "acs",
            &["codex".into()],
            &sandbox.home,
            &tmux,
            true,
            &[CodexConsole {
                window: "codex".into(),
                home: first,
                instance_id: Some(1),
            }],
        ));
        let calls = tmux.calls.lock().unwrap().clone();
        let killed: Vec<&Vec<String>> = calls
            .iter()
            .filter(|c| c.first().map(String::as_str) == Some("kill-window"))
            .collect();
        assert_eq!(killed.len(), 1);
        assert_eq!(killed[0][2], "acs:codex-3");
        restore_path(original_path);
    }

    #[test]
    pub fn stale_codex_console_is_recreated_for_the_selected_home() {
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
            has_session: true,
            captures: Mutex::new(Vec::new()),
            codex_home_env: Some(sandbox.home.join(".codex").display().to_string()),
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
        assert!(calls
            .iter()
            .any(|c| c.first().map(String::as_str) == Some("kill-window")));
        let creation = calls
            .iter()
            .find(|c| c.first().map(String::as_str) == Some("new-window"))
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

    #[test]
    pub fn matching_pane_codex_home_does_not_recreate_console() {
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
            has_session: true,
            captures: Mutex::new(Vec::new()),
            codex_home_env: Some(extra.display().to_string()),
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
        assert!(calls
            .iter()
            .any(|c| c.first().map(String::as_str) == Some("list-panes")));
        assert!(calls
            .iter()
            .all(|c| c.first().map(String::as_str) != Some("kill-window")));
        unsafe {
            match original_path {
                Some(path) => std::env::set_var("PATH", path),
                None => std::env::remove_var("PATH"),
            }
        }
    }

    #[test]
    pub fn unauthenticated_account_does_not_start_a_console() {
        let sandbox = Sandbox::new();
        let original_path = install_fake_codex(&sandbox.home);
        let extra = sandbox.home.join(".codex-account-3");
        std::fs::create_dir_all(&extra).unwrap();
        let tmux = MultiWindowTmux {
            pane_age_seconds: None,
            calls: Mutex::new(Vec::new()),
            windows: vec!["codex".into()],
            homes: std::collections::HashMap::from([(
                "codex".to_string(),
                sandbox.home.join(".codex").display().to_string(),
            )]),
            cmdlines: std::collections::HashMap::new(),
        };
        write_codex_auth(&sandbox.home.join(".codex"));
        assert!(ensure_console(
            "acs",
            &["codex".into()],
            &sandbox.home,
            &tmux,
            true,
            &[
                CodexConsole {
                    window: "codex".into(),
                    home: sandbox.home.join(".codex"),
                    instance_id: Some(1),
                },
                CodexConsole {
                    window: "codex-3".into(),
                    home: extra,
                    instance_id: Some(3),
                },
            ],
        ));
        let calls = tmux.calls.lock().unwrap().clone();
        assert!(
            !calls.iter().any(|c| {
                c.first().map(String::as_str) == Some("new-window")
                    && c.join(" ").contains("-n codex-3")
            }),
            "an account still waiting on login must not start a codex TUI"
        );
        restore_path(original_path);
    }

    #[test]
    pub fn unauthenticated_console_is_closed() {
        let sandbox = Sandbox::new();
        let original_path = install_fake_codex(&sandbox.home);
        let extra = sandbox.home.join(".codex-account-3");
        std::fs::create_dir_all(&extra).unwrap();
        write_codex_auth(&sandbox.home.join(".codex"));
        let tmux = MultiWindowTmux {
            pane_age_seconds: None,
            calls: Mutex::new(Vec::new()),
            windows: vec!["codex".into(), "codex-3".into()],
            homes: std::collections::HashMap::from([
                (
                    "codex".to_string(),
                    sandbox.home.join(".codex").display().to_string(),
                ),
                ("codex-3".to_string(), extra.display().to_string()),
            ]),
            cmdlines: std::collections::HashMap::new(),
        };
        assert!(ensure_console(
            "acs",
            &["codex".into()],
            &sandbox.home,
            &tmux,
            true,
            &[
                CodexConsole {
                    window: "codex".into(),
                    home: sandbox.home.join(".codex"),
                    instance_id: Some(1),
                },
                CodexConsole {
                    window: "codex-3".into(),
                    home: extra,
                    instance_id: Some(3),
                },
            ],
        ));
        let calls = tmux.calls.lock().unwrap().clone();
        let killed: Vec<&Vec<String>> = calls
            .iter()
            .filter(|c| c.first().map(String::as_str) == Some("kill-window"))
            .collect();
        assert_eq!(killed.len(), 1);
        assert_eq!(killed[0][2], "acs:codex-3");
        restore_path(original_path);
    }

    #[test]
    pub fn console_started_before_auth_is_recreated() {
        let sandbox = Sandbox::new();
        let original_path = install_fake_codex(&sandbox.home);
        let extra = sandbox.home.join(".codex-account-3");
        write_codex_auth(&extra);
        let tmux = MultiWindowTmux {
            pane_age_seconds: Some(120.0),
            calls: Mutex::new(Vec::new()),
            windows: vec!["codex-3".into()],
            homes: std::collections::HashMap::from([(
                "codex-3".to_string(),
                extra.display().to_string(),
            )]),
            cmdlines: std::collections::HashMap::new(),
        };
        assert!(ensure_console(
            "acs",
            &["codex".into()],
            &sandbox.home,
            &tmux,
            true,
            &[CodexConsole {
                window: "codex-3".into(),
                home: extra,
                instance_id: Some(3),
            }],
        ));
        let calls = tmux.calls.lock().unwrap().clone();
        assert!(
            calls
                .iter()
                .any(|c| c.first().map(String::as_str) == Some("kill-window")),
            "a login-loop pane that started before auth.json must be rebuilt"
        );
        restore_path(original_path);
    }
