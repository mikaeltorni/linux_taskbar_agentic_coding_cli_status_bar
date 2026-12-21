/* acs_constants.js - Shared constants: refresh bounds, CLI tags and enable defaults, gradient colors, key masks, poller subcommands.
 *
 * Sibling module of extension.js (agentic-cli-status@local): GNOME Shell loads
 * extension.js as the entry, which imports this module. Declarations keep
 * their original form; public names are re-exported at the bottom.
 */

import St from 'gi://St';
import Gio from 'gi://Gio';
import GObject from 'gi://GObject';
import GLib from 'gi://GLib';
import Clutter from 'gi://Clutter';
import Pango from 'gi://Pango';
import { Extension } from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import {AgenticCliStatusButton} from './acs_button.js';
import {log} from './acs_config.js';

// extension.js — agentic-cli-status@local
//
// Top-bar indicator showing the rate-limit usage of the major agentic coding
// CLIs (Codex, Claude Code, Grok CLI, OpenCode Go, OpenRouter) plus the
// Cursor spending-page scrape (CRS). The extension renders
// ONLY: all data
// collection happens in the agentic-cli-status poller service, which writes
// ~/.local/state/agentic-cli-status/status.json. The extension watches that
// file with a Gio file monitor plus a fallback timer paced at the poller's
// own configured rate (poll_interval_seconds, set by the installer's
// polling_rate component and echoed into status.json), and never talks to
// any CLI or network itself, so it can never consume plan limits.
//
// Components:
//   - log()                  Centralized, level-aware journal logging helper.
//   - AgenticCliStatusButton Panel button: per-CLI colored segments + details
//     menu opened by right-click; each Codex instance is its own tile —
//     hovering a tile selects only that instance, left-click cycles the
//     tile's same-provider destination, while Alt+left-click cycles other
//     providers through the poller's codex-failover-click subcommand. Ctrl-click
//     sets or clears the routing priority through Agent Command Center.
//   - AgenticCliStatusExtension  Lifecycle: enable/disable, file monitor, timer.

// Fallback-timer bounds mirror the poller's poll_interval_seconds validation
// (5-3600 s); the default matches the poller's default rate so the bar keeps
// the configured cadence even when file-monitor events are missed or the
// status file does not exist yet.
const MIN_REFRESH_SECONDS = 5;

const MAX_REFRESH_SECONDS = 3600;

const DEFAULT_REFRESH_SECONDS = 5;

const LOG_PREFIX = '[agentic-cli-status]';


// Display tag and, where supported, ACC's failover badge for each provider.
const CLI_TAGS = [
  ['codex', 'CX'],
  ['claude_code', 'CC', 'CC1'],
  ['grok', 'GK', 'GK1'],
  ['opencode_go', 'OG', 'OC1'],
  ['opencode_free', 'OC'],
  ['openrouter', 'OR', 'OA1'],
  ['cursor', 'CRS'],
  ['vibe', 'VB', 'VB1'],
  ['antigravity', 'AG', 'AG1'],
];


// Poller-side default enablement, mirroring `default_config()` in src/config.rs.
// Grok, Claude Code, OpenCode Go, OpenRouter, and Cursor are opt-in: their
// segments must stay off the bar until the user enables them, including
// before the first status.json write. OpenCode Free is default-on because it
// only reads a local file Agent Command Center publishes.
const DEFAULT_CLI_ENABLED = {
  codex: true,
  claude_code: false,
  grok: false,
  opencode_go: false,
  opencode_free: true,
  openrouter: false,
  cursor: false,
  vibe: false,
  antigravity: true,
};


// Percent-LEFT gradient stops. Every rendered percentage gets its own
// color: 100% left is green, ~50% left is yellow, 1% left is orange.
// Interpolation is linear per RGB channel (full 8-bit precision) within each
// half, routed through the yellow midpoint so mid values read as a warm
// yellow instead of the washed-out near-white a straight green→orange lerp
// produces. 0% left snaps to pure red. Dashes/separators use neutral gray.
const GRADIENT_FULL_RGB = [0x8f, 0xf0, 0xa4];

const GRADIENT_MID_RGB = [0xf8, 0xe4, 0x5c];

const GRADIENT_LOW_RGB = [0xff, 0x7b, 0x63];

const INSTANCE_TAG_FIRST_RGB = [0x7e, 0xc8, 0xff];

const INSTANCE_TAG_LAST_RGB = [0xa8, 0x56, 0xe8];

const EMPTY_COLOR = '#ff0000';

const NEUTRAL_COLOR = '#9a9996';

const PANEL_DIVIDER = `<span foreground="${NEUTRAL_COLOR}"> | </span>`;

// ClutterText ignores `foreground` at the start of the label (mutter#1324).
// A hair space lets the first colored span start after the first glyph.
const CLUTTER_MARKUP_PREFIX = '\u200A';


// Ordered log levels; everything at or above ACTIVE_LOG_LEVEL is emitted.
const LOG_LEVELS = { verbose: 0, debug: 1, info: 2, warn: 3, error: 4 };

const ACTIVE_LOG_LEVEL = LOG_LEVELS.info;


// Modifier mask for the Codex failover click (Clutter.ModifierType value,
// spelled out so the routing stays testable without a live Clutter): plain
// left-click cycles accounts on the same CLI, while Alt (Mod1) + left-click
// cycles other providers for the clicked tile. Right-click opens the
// details menu; plain left-click never does.
// Clutter can expose Super as the virtual modifier or the physical Mod4.
const SUPER_MASK = (1 << 26) | (1 << 6);

const MOD1_MASK = 8;

const SHIFT_MASK = 1;

const CONTROL_MASK = 4;

// The installed poller binary carries the failover-click subcommand; it
// persists the target through Agent Command Center's own registry.
const POLLER_BIN = 'agentic-cli-status';

const CODEX_FAILOVER_SUBCOMMAND = 'codex-failover-click';

// Maximum age of the tracker's running-state evidence before a session counts
// as no longer active (mirrors FORECAST_ACTIVITY_MAX_AGE in src/poller/forecast.rs).
const ACTIVE_SESSION_MAX_AGE_SECONDS = 30;

// Peak of the active-session flash: how far a tile's text lightens toward
// white at the wave's crest (0 keeps the color, 1 is pure white); 0.35 keeps
// the hue while raising the whiteness clearly but not blindingly.
const SESSION_FLASH_WHITE_MIX = 0.35;

// The flash pulses smoothly: a full 0→peak→0 cosine cycle every 2 s, repainted
// every 50 ms, so the lighten fades in and out instead of switching instantly.
const SESSION_FLASH_PERIOD_MS = 2000;

const SESSION_FLASH_TICK_MS = 50;



export {MIN_REFRESH_SECONDS, MAX_REFRESH_SECONDS, DEFAULT_REFRESH_SECONDS, LOG_PREFIX, CLI_TAGS, DEFAULT_CLI_ENABLED, GRADIENT_FULL_RGB, GRADIENT_MID_RGB, GRADIENT_LOW_RGB, INSTANCE_TAG_FIRST_RGB, INSTANCE_TAG_LAST_RGB, EMPTY_COLOR, NEUTRAL_COLOR, PANEL_DIVIDER, CLUTTER_MARKUP_PREFIX, LOG_LEVELS, ACTIVE_LOG_LEVEL, SUPER_MASK, MOD1_MASK, SHIFT_MASK, CONTROL_MASK, POLLER_BIN, CODEX_FAILOVER_SUBCOMMAND, ACTIVE_SESSION_MAX_AGE_SECONDS, SESSION_FLASH_WHITE_MIX, SESSION_FLASH_PERIOD_MS, SESSION_FLASH_TICK_MS};
