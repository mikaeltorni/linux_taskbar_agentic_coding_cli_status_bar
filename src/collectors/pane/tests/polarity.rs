//! Tests: polarity.
#![allow(unused_imports)]
use super::*;
use crate::collectors::pane::*;
use chrono::Local;

    #[test]
    pub fn left_qualifier_wrapped_onto_the_next_line_still_inverts() {
        // The reported jump: right after a reset the pane shows `100% left`,
        // but a narrow render wraps the qualifier onto the following line. The
        // window is fully available and must not read as fully consumed.
        let text = concat!(
            "│  5h limit:             [████████████████████] 100%   │\n",
            "│  left (resets 20:12)                                 │\n",
        );
        assert_eq!(
            percents(&parse_pane("codex", text, Some(5.0))),
            vec![("5h".into(), 0.0)]
        );
    }

    #[test]
    pub fn left_qualifier_two_lines_below_the_keyword_still_inverts() {
        let text = concat!(
            "│  5h limit:                                           │\n",
            "│                        [████████████████████] 100%   │\n",
            "│                        left (resets 20:12)           │\n",
        );
        assert_eq!(
            percents(&parse_pane("codex", text, Some(5.0))),
            vec![("5h".into(), 0.0)]
        );
    }

    #[test]
    pub fn unqualified_window_adopts_the_dialect_of_its_siblings() {
        // The 5h qualifier wrapped out of reach entirely; the weekly line in
        // the same render still proves this pane speaks `left`.
        let text = concat!(
            "│  5h limit:             [████████████████████] 97%    │\n",
            "│                                                      │\n",
            "│                                                      │\n",
            "│  ... left (resets 20:12)                             │\n",
            "│  Weekly limit:         [██████████░░░░░░░░░░] 62% left│\n",
        );
        assert_eq!(
            percents(&parse_pane("codex", text, Some(5.0))),
            vec![("5h".into(), 3.0), ("week".into(), 38.0)]
        );
    }

    #[test]
    pub fn a_window_never_borrows_the_next_windows_qualifier() {
        // `5h` is bare and `week` says `left`, but a `used` elsewhere makes the
        // render's dialect ambiguous, so no pane-level fallback applies. The
        // stop keyword must then keep the bare 5h reading from reaching across
        // into the weekly line's `left`.
        let text = concat!(
            "│  Token usage: 32,950 total (12% used)                │\n",
            "│  5h limit:             [████████████████████] 40%    │\n",
            "│  Weekly limit:         [██████████░░░░░░░░░░] 62% left│\n",
        );
        assert_eq!(
            percents(&parse_pane("codex", text, Some(5.0))),
            vec![("5h".into(), 40.0), ("week".into(), 38.0)]
        );
    }

    #[test]
    pub fn mixed_dialect_render_does_not_infer_a_pane_wide_polarity() {
        assert_eq!(pane_text_polarity("30% used\n40% left\n"), None);
        assert_eq!(pane_text_polarity("30% used\n"), Some(PanePolarity::Used));
        assert_eq!(pane_text_polarity("40% left\n"), Some(PanePolarity::Left));
        assert_eq!(pane_text_polarity("40%\n"), None);
    }
