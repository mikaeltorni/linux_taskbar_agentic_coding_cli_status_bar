//! Tests: keys.
#![allow(unused_imports)]
use super::*;
use crate::tmux::*;
use crate::test_support::{write_codex_auth, Sandbox};
use std::sync::Mutex;

    /// A Codex console on the ChatGPT sign-in screen receives no keys.
    ///
    /// Enter would choose "Sign in with ChatGPT" and open a browser tab, and the
    /// next Escape would cancel that login's localhost callback.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn codex_sign_in_screen_receives_no_keys() {
        println!("parameters=none");
        let tmux = fake_with_captures(&[CODEX_SIGN_IN_PANE]);
        let text = refresh_and_capture("acs", "codex", "codex-3", &noop_sleep, &tmux);
        assert!(text.is_none(), "a sign-in screen has no rate limits to report");
        assert_eq!(send_keys_calls(&tmux), Vec::<Vec<String>>::new());
        println!("None");
    }

    /// A Codex console waiting on a browser login receives no keys.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn codex_login_in_progress_receives_no_keys() {
        println!("parameters=none");
        let tmux = fake_with_captures(&[CODEX_LOGIN_IN_PROGRESS_PANE]);
        let text = refresh_and_capture("acs", "codex", "codex-3", &noop_sleep, &tmux);
        assert!(text.is_none());
        assert_eq!(send_keys_calls(&tmux), Vec::<Vec<String>>::new());
        println!("None");
    }

    /// A Codex console that has not rendered anything yet receives no keys.
    ///
    /// Keys typed before the TUI draws are read by whichever screen appears
    /// first, which is the sign-in screen for a signed-out account.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn blank_codex_console_receives_no_keys() {
        println!("parameters=none");
        for blank in ["", "\n\n   \n"] {
            let tmux = fake_with_captures(&[blank]);
            let text = refresh_and_capture("acs", "codex", "codex-2", &noop_sleep, &tmux);
            assert!(text.is_none(), "blank pane {blank:?} must not be driven");
            assert_eq!(send_keys_calls(&tmux), Vec::<Vec<String>>::new());
        }
        println!("None");
    }

    /// A sign-in screen that appears after `/usage` stops all further keys.
    ///
    /// Neither `/status` nor the closing Escape may reach it, so a login that
    /// the user started stays alive.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn codex_sign_in_after_usage_stops_further_keys() {
        println!("parameters=none");
        let tmux = fake_with_captures(&[CODEX_READY_PANE, CODEX_SIGN_IN_PANE]);
        let text = refresh_and_capture("acs", "codex", "codex-3", &noop_sleep, &tmux);
        assert!(text.is_none());
        let payloads: Vec<String> = send_keys_calls(&tmux)
            .iter()
            .filter_map(|c| c.get(3).cloned())
            .collect();
        assert_eq!(payloads, ["Escape", "Escape", "C-u", "-l", "Enter"]);
        assert!(!send_keys_calls(&tmux)
            .iter()
            .any(|c| c.last().map(String::as_str) == Some("/status")));
        println!("None");
    }

    /// Manually opened and signed-in provider consoles still accept usage commands.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn signed_in_manual_consoles_still_refresh_usage() {
        println!("parameters=none");
        for provider in ["grok", "claude_code"] {
            let tmux = fake_with_captures(&["Ready > ", "Usage: 10% used\n"]);
            let text = refresh_and_capture("acs", provider, provider, &noop_sleep, &tmux).unwrap();
            assert!(text.contains("10% used"));
            assert!(send_keys_calls(&tmux)
                .iter()
                .any(|c| c.last().map(String::as_str) == Some("Enter")));
        }
        println!("None");
    }

    /// Do not type into a blank or signed-out provider pane from an older poller.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn manual_provider_login_panes_receive_no_keys() {
        println!("parameters=none");
        for (provider, pane) in [
            ("grok", "Continue in your browser to sign in"),
            ("grok", ""),
            ("claude_code", "Select login method"),
            ("claude_code", " "),
        ] {
            let tmux = fake_with_captures(&[pane]);
            assert!(
                refresh_and_capture("acs", provider, provider, &noop_sleep, &tmux).is_none(),
                "{provider}: {pane:?}"
            );
            assert!(send_keys_calls(&tmux).is_empty(), "{provider}: {pane:?}");
        }
        let tmux = fake_with_captures(&["Ready > ", "Continue in your browser to sign in"]);
        assert!(refresh_and_capture("acs", "grok", "grok", &noop_sleep, &tmux).is_none());
        let calls = tmux.calls.lock().unwrap();
        let last_capture = calls.iter().rposition(|args| args[0] == "capture-pane").unwrap();
        assert!(!calls[last_capture + 1..].iter().any(|args| args[0] == "send-keys"));
        println!("None");
    }
