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

/**
 * Centralized logging helper for the extension.
 *
 * Emits a single, prefixed, level-tagged line to the GNOME Shell journal
 * (viewable via `journalctl --user -o cat /usr/bin/gnome-shell`).
 *
 * @param {('verbose'|'debug'|'info'|'warn'|'error')} level - Severity.
 * @param {string} message - Human-readable, searchable log message.
 * @returns {void}
 */
function log(level, message) {
  if ((LOG_LEVELS[level] ?? LOG_LEVELS.info) < ACTIVE_LOG_LEVEL)
    return;
  console.log(`${LOG_PREFIX} [${level}] ${message}`);
}

/**
 * Resolve the poller's status file path honoring XDG_STATE_HOME.
 *
 * @returns {string} Absolute path to status.json.
 */
function statusFilePath() {
  const stateHome = GLib.getenv('XDG_STATE_HOME') ||
    GLib.build_filenamev([GLib.get_home_dir(), '.local', 'state']);
  return GLib.build_filenamev([stateHome, 'agentic-cli-status', 'status.json']);
}

/**
 * Read the account restrictions published by Agent Command Center.
 * Parameters: none.
 * Returns: account IDs mapped to reset epochs or null for unknown deadlines.
 */
function readCodexWeeklyRestrictions() {
  printerr('parameters=none');
  const root = GLib.getenv('CODEX_AGENT_TRACKER_STATE_DIR')?.trim() ||
    GLib.getenv('AGENT_COMMAND_CENTER_STATE_DIR')?.trim() ||
    GLib.build_filenamev([GLib.get_home_dir(), '.local', 'state', 'codex-agent-tracker']);
  let result = {};
  try {
    const path = GLib.build_filenamev([root, 'agent_status_snapshot.json']);
    const [ok, bytes] = Gio.File.new_for_path(path).load_contents(null);
    const restricted = ok ? JSON.parse(new TextDecoder().decode(bytes))?.codex_weekly_restricted : null;
    if (restricted && typeof restricted === 'object')
      result = restricted;
  } catch (_error) {
    // An Agent Command Center installation is optional.
  }
  printerr(JSON.stringify(result));
  return result;
}

/**
 * Read the routing preference published by Agent Command Center.
 * Parameters: none.
 * Returns: the preferred account id as text, or an empty string.
 */
function readCodexPriority() {
  printerr('parameters=none');
  const root = GLib.getenv('CODEX_AGENT_TRACKER_STATE_DIR')?.trim() ||
    GLib.getenv('AGENT_COMMAND_CENTER_STATE_DIR')?.trim() ||
    GLib.build_filenamev([GLib.get_home_dir(), '.local', 'state', 'codex-agent-tracker']);
  let priority = '';
  try {
    const path = GLib.build_filenamev([root, 'codex-priority']);
    const [ok, bytes] = Gio.File.new_for_path(path).load_contents(null);
    const id = ok ? new TextDecoder().decode(bytes).trim() : '';
    if (/^[1-9][0-9]*$/.test(id))
      priority = id;
  } catch (_error) {
    // An Agent Command Center installation or saved preference is optional.
  }
  printerr(priority);
  return priority;
}

/**
 * Resolve the poller's config file path honoring XDG_CONFIG_HOME.
 *
 * @returns {string} Absolute path to config.json.
 */
function configFilePath() {
  const configHome = GLib.getenv('XDG_CONFIG_HOME') ||
    GLib.build_filenamev([GLib.get_home_dir(), '.config']);
  return GLib.build_filenamev([configHome, 'agentic-cli-status', 'config.json']);
}

/**
 * Read the poller's config.json (best effort).
 *
 * Only consulted while status.json is missing; once the poller writes a
 * status file, its per-CLI `enabled` flags are authoritative.
 *
 * @returns {?object} Parsed config object, or null when unreadable.
 */
function readPollerConfig() {
  try {
    const [ok, bytes] = Gio.File.new_for_path(configFilePath())
      .load_contents(null);
    if (ok)
      return JSON.parse(new TextDecoder().decode(bytes));
  } catch (error) {
    log('debug', `config file unreadable: ${error}`);
  }
  return null;
}

/**
 * Resolve which CLIs may occupy a segment on the bar.
 *
 * @param {?object} config - Parsed config.json content, or null.
 * @param {object} defaults - Fallback enablement per CLI id.
 * @returns {object} Map of cli id to boolean enablement.
 */
function cliEnabledFromConfig(config, defaults) {
  const enabled = {};
  for (const cliId of Object.keys(defaults)) {
    const configured = config?.clis?.[cliId]?.enabled;
    enabled[cliId] = typeof configured === 'boolean'
      ? configured
      : defaults[cliId];
  }
  return enabled;
}

/**
 * Whether a window's reset moment has already elapsed.
 *
 * The poller only sees usage the CLIs record locally, so after a boot with no
 * fresh activity the newest reading can be hours old and still name a reset
 * that has since passed. Such a window has rolled over.
 *
 * @param {object} window - One window entry ({resets_at, ...}).
 * @param {number} nowEpoch - Current epoch seconds.
 * @returns {boolean} True when resets_at is present and no longer in the future.
 */
function resetPassed(window, nowEpoch) {
  return Boolean(window?.resets_at) && Number(window.resets_at) <= nowEpoch;
}

/**
 * Compute the whole percent LEFT for one rate-limit window, clamped 0-100.
 *
 * A window whose reset has already passed has replenished: the CLI resets it
 * at resets_at, so with no newer usage recorded it is fully available again.
 * Report it as 100% left rather than echoing the stale pre-reset exhaustion.
 *
 * @param {object} window - One window entry ({used_percent, ...}).
 * @param {number} [nowEpoch] - Current epoch seconds; injectable for tests.
 * @returns {number} Remaining budget in percent, rounded to an integer.
 */
function percentLeft(window, nowEpoch = GLib.get_real_time() / 1000000) {
  if (resetPassed(window, nowEpoch))
    return 100;
  const used = window?.used_percent ?? 0;
  return Math.round(Math.min(100, Math.max(0, 100 - used)));
}

/**
 * Find the short-term 5h/rolling window while it is exhausted.
 *
 * Shared by the segment renderer (red tag and reset countdown) and the
 * per-instance tile strike, so both classify a reached 5h limit the same
 * way: the window must still have budget left of zero and its reset must
 * still be in the future (a passed reset replenishes, see percentLeft).
 *
 * @param {object} snapshot - One CLI or account snapshot with windows.
 * @param {number} [nowEpoch] - Current epoch seconds; injectable for tests.
 * @returns {?object} The exhausted 5h/rolling window, or null when it has budget.
 */
function fiveHourExhaustedWindow(snapshot, nowEpoch = GLib.get_real_time() / 1000000) {
  print(`snapshot=${JSON.stringify(snapshot)} nowEpoch=${nowEpoch}`);
  const shortTerm = (snapshot?.windows ?? [])
    .filter(window => window?.label !== 'luna_reserve')
    .find(w => w.label === '5h' || w.label === 'rolling');
  const result = shortTerm && percentLeft(shortTerm, nowEpoch) === 0 ? shortTerm : null;
  print(result);
  return result;
}

/**
 * Find the short-term 5h/rolling window while the 5h failsafe is active.
 *
 * Mirrors ACC's `low_five_hour` reserve (linux_agent_command_center
 * codex_failover.py): the failover handoff engages below five percent
 * remaining (used_percent > 95) while the reset is still pending; at exactly
 * 5% the trigger waits for outgoing work, while incoming transfers (`incoming`
 * true) already stop at 5% remaining (used_percent >= 95). A passed reset
 * replenishes the window (see percentLeft).
 *
 * Parameters: snapshot - one CLI or account snapshot with windows; nowEpoch -
 *   current epoch seconds; incoming - true when checking a destination reserve.
 * Returns: the 5h/rolling window inside the failsafe reserve, or null.
 */
function fiveHourFailsafeWindow(snapshot, nowEpoch = GLib.get_real_time() / 1000000, incoming = false) {
  print(`snapshot=${JSON.stringify(snapshot)} nowEpoch=${nowEpoch} incoming=${incoming}`);
  const shortTerm = (snapshot?.windows ?? [])
    .filter(window => window?.label !== 'luna_reserve')
    .find(w => w.label === '5h' || w.label === 'rolling');
  const used = Number(shortTerm?.used_percent);
  const insideReserve = Number.isFinite(used) && (incoming ? used >= 95 : used > 95);
  const result = shortTerm && !resetPassed(shortTerm, nowEpoch) && insideReserve ? shortTerm : null;
  print(result);
  return result;
}

/**
 * Map a percent-LEFT value to its gradient color.
 *
 * 100% left is green (GRADIENT_FULL_RGB), the midpoint is yellow
 * (GRADIENT_MID_RGB), 1% left is orange (GRADIENT_LOW_RGB). Each half
 * interpolates linearly per RGB channel; routing through yellow keeps mid
 * values vivid instead of collapsing toward white. 0% left is pure red
 * (EMPTY_COLOR).
 *
 * @param {number} left - Percent remaining, 0-100.
 * @returns {string} "#rrggbb" hex color.
 */
function percentColor(left) {
  if (left < 1)
    return EMPTY_COLOR;
  const clamped = Math.min(left, 100);
  const mid = (1 + 100) / 2;
  const [from, to, t] = clamped <= mid
    ? [GRADIENT_LOW_RGB, GRADIENT_MID_RGB, (clamped - 1) / (mid - 1)]
    : [GRADIENT_MID_RGB, GRADIENT_FULL_RGB, (clamped - mid) / (100 - mid)];
  const hex = from.map((start, i) => {
    const channel = Math.round(start + (to[i] - start) * t);
    return channel.toString(16).padStart(2, '0');
  }).join('');
  return `#${hex}`;
}

/**
 * Map a Codex instance id onto the light-blue→purple identity gradient.
 *
 * ``CX1`` is light blue, the last registered id is purple, and ids in
 * between lerp the two. The compact bar uses this for the ``CXN`` tag
 * only; remaining-percent digits keep :func:`percentColor` (including red
 * when a window is exhausted).
 *
 * @param {number} id - 1-based instance id.
 * @param {number} count - How many instances are on the bar.
 * @returns {string} "#rrggbb" hex color.
 */
function instanceTagColor(id, count) {
  const n = Math.max(1, Number(count) || 1);
  const index = Math.max(1, Number(id) || 1);
  const t = n <= 1 ? 0 : Math.min(1, (index - 1) / (n - 1));
  const hex = INSTANCE_TAG_FIRST_RGB.map((start, i) => {
    const channel = Math.round(start + (INSTANCE_TAG_LAST_RGB[i] - start) * t);
    return channel.toString(16).padStart(2, '0');
  }).join('');
  return `#${hex}`;
}

/**
 * Format an exhausted weekly window's reset as a local weekday and clock.
 *
 * @param {?number} epoch - Reset time in epoch seconds.
 * Endpoint reset timestamps can jitter by a fraction of a minute, so rounding
 * to the nearest minute keeps both panel and menu clocks stable.
 *
 * @returns {string} Localized reset such as "Mon 14:30", or "0" when absent.
 */
function resetClock(epoch) {
  if (!epoch)
    return '0';
  const roundedEpoch = Math.round(Number(epoch) / 60) * 60;
  return GLib.DateTime.new_from_unix_local(roundedEpoch).format('%a %H:%M');
}

/**
 * Format an exhausted monthly window's reset as a local calendar date.
 *
 * @param {?number} epoch - Reset time in epoch seconds.
 * @returns {string} Localized date such as "8 Aug", or "0" when absent.
 */
function resetDate(epoch) {
  if (!epoch)
    return '0';
  const roundedEpoch = Math.round(Number(epoch) / 60) * 60;
  return GLib.DateTime.new_from_unix_local(roundedEpoch).format('%e %b').trim();
}

/**
 * Format the time remaining until a rolling-window reset as hours/minutes.
 *
 * @param {?number} epoch - Reset time in epoch seconds.
 * @param {number} nowEpoch - Current epoch seconds.
 * @returns {string} Compact duration such as "4h59m", clamped at "0h00m".
 */
function resetCountdown(epoch, nowEpoch) {
  if (!epoch)
    return '0';
  const minutes = Math.max(0, Math.ceil((epoch - nowEpoch) / 60));
  const hours = Math.floor(minutes / 60);
  if (hours === 0)
    return `${minutes}m`;
  return `${hours}h${String(minutes % 60).padStart(2, '0')}m`;
}

/**
 * Whether a snapshot's credit state is what is blocking the account.
 *
 * Codex reports two independent limit families per turn: the 5h/weekly
 * windows, and a pay-as-you-go credit balance. A depleted balance refuses
 * turns while every window still shows budget, so the window countdown alone
 * would claim the account is fine.
 *
 * @param {?object} credits - The `credits` object from a status snapshot.
 * @returns {boolean} True while a credit block is in force.
 */
function creditBlocked(credits) {
  return Boolean(credits && credits.blocked);
}

/**
 * Whether a reported credit balance amounts to nothing.
 *
 * Codex renders the balance as a string that may carry formatting, e.g. `"0"`,
 * `"0.00"` or `"$0.00"`, so the digits are parsed out rather than compared
 * textually.
 *
 * @param {*} balance - The `balance` field from a credit snapshot.
 * @returns {boolean} True when the balance is present and numerically zero.
 */
function zeroBalance(balance) {
  const digits = String(balance ?? '').replace(/[^0-9.-]/g, '');
  if (digits === '')
    return false;
  const amount = Number.parseFloat(digits);
  return Number.isFinite(amount) && amount === 0;
}

/**
 * Details-menu line describing a snapshot's credit state.
 *
 * @param {?object} credits - The `credits` object from a status snapshot.
 * @returns {string} Line text, or an empty string when there is nothing to say.
 */
function creditDetailText(credits) {
  if (!credits)
    return '';
  if (credits.unlimited === true)
    return 'credits: unlimited';
  const reached = String(credits.reached_type ?? '').trim();
  if (reached) {
    const phrase = reached === 'workspace_member_credits_depleted'
      ? 'team credits out'
      : 'credits out';
    return `credits: ${phrase}`;
  }
  const balance = credits.balance;
  if (balance === null || balance === undefined || balance === '')
    return '';
  // An account without a pay-as-you-go credit facility still reports a zero
  // balance. That is not "no credits left", it is "credits do not apply here",
  // so saying nothing beats a permanent `credits: 0 left` on the menu. A real
  // depletion still speaks through `reached_type` above, and an account that
  // does carry credits keeps reporting its balance even when it hits zero.
  if (credits.has_credits !== true && zeroBalance(balance))
    return '';
  return `credits: ${balance} left`;
}

/**
 * Extract the named-group prefix from a window label.
 *
 * Antigravity reports a second provider's limits next to its own as
 * "Claude/GPT 5h" / "Claude/GPT week": the text before the last space names
 * that provider's group and the trailing word is the window kind. Plain
 * labels ("5h", "week", "month", ...) belong to the primary group and yield
 * an empty prefix.
 *
 * @param {?string} label - One window's label.
 * @returns {string} The group prefix, or "" for the primary group.
 */
function windowGroupPrefix(label) {
  const match = /^(.+) (5h|rolling|week|month|day)$/.exec(String(label ?? ''));
  return match ? match[1] : '';
}

/**
 * Format the compact taskbar Pango markup for one CLI, e.g. "CX 43·57".
 *
 * Percentages shown are the limits LEFT (remaining), matching how the CLIs
 * themselves phrase it ("Weekly limit left"), not the used share. Each
 * window's number is colored by its own gradient value; the tag follows the
 * first displayed window. An exhausted weekly limit replaces all values with
 * its red local reset weekday/time; the same collapse applies to a named
 * group's weekly window (Antigravity's external "Claude/GPT" provider), so an
 * exhausted group week keeps only its red reset clock and hides the group's
 * 5h value. When only the 5h limit is exhausted, its red reset countdown
 * replaces zero and the remaining weekly values follow with hyphen
 * separators. Normal separators and the no-data dash are neutral.
 * The "%" sign is omitted to reduce clutter. A window whose reset moment has
 * already passed counts as replenished (see :func:`percentLeft`), so a stale
 * boot reading flips from a dead "0m"/reset clock back to its full value. An
 * errored snapshot is rendered as unknown instead of showing its carried
 * percentages, because a subscription or account change can invalidate them.
 *
 * @param {string} tag - Short CLI tag.
 * @param {object} snapshot - One CLI entry from status.json.
 * @param {number} [nowEpoch] - Current epoch seconds; injectable for tests.
 * @param {?string} [nameColor] - Override for the tag (Codex ``CXN`` identity).
 * @returns {string} Segment markup; a trailing "?" marks stale data.
 */
function segmentMarkup(tag, snapshot, nowEpoch = GLib.get_real_time() / 1000000, nameColor = null) {
  const windows = (snapshot?.windows ?? [])
    .filter(window => window?.label !== 'luna_reserve');
  // A credit block outlives any window reset, so it is flagged even when the
  // segment has no usable window numbers to color.
  const creditMark = creditBlocked(snapshot?.credits)
    ? `<span foreground="${EMPTY_COLOR}">$</span>`
    : '';
  if (!windows.length)
    return `<span foreground="${nameColor || NEUTRAL_COLOR}">${tag} –</span>${creditMark}`;
  if (snapshot.error) {
    const marker = snapshot.stale ? '?' : '!';
    return `<span foreground="${nameColor || NEUTRAL_COLOR}">${tag} –${marker}</span>${creditMark}`;
  }

  const weekly = windows.find(w => w.label === 'week');
  const shortTerm = fiveHourExhaustedWindow(snapshot, nowEpoch);
  const fiveHourExhausted = shortTerm !== null;
  const tagColor = fiveHourExhausted
    ? EMPTY_COLOR
    : percentColor(percentLeft(windows[0], nowEpoch));
  const labelColor = nameColor || tagColor;
  if (weekly && percentLeft(weekly, nowEpoch) === 0) {
    const staleMark = snapshot.stale ? '?' : '';
    return `<span foreground="${labelColor}">${tag} </span>` +
      `<span foreground="${EMPTY_COLOR}">` +
      `${resetClock(weekly.resets_at)}${staleMark}</span>${creditMark}`;
  }

  // A named group whose weekly window is exhausted collapses to its red reset
  // clock alone, exactly like the primary weekly window above: the group's
  // own 5h value is not shown next to it.
  const exhaustedGroups = new Set(
    windows
      .filter(w => {
        const group = windowGroupPrefix(w.label);
        return group !== '' && w.label === `${group} week` &&
          percentLeft(w, nowEpoch) === 0;
      })
      .map(w => windowGroupPrefix(w.label)),
  );
  const separator = fiveHourExhausted ? '-' : '·';
  const parts = windows
    .filter(w => {
      const group = windowGroupPrefix(w.label);
      return group === '' || !exhaustedGroups.has(group) ||
        w.label === `${group} week`;
    })
    .map(w => {
      const left = percentLeft(w, nowEpoch);
      // Estimated windows (OpenCode free tier) carry a "~" prefix on the
      // remaining percent: the reading is derived from local session data,
      // not reported by the provider.
      const estimateMark = w.estimated === true ? '~' : '';
      if (w === shortTerm && fiveHourExhausted) {
        return `<span foreground="${EMPTY_COLOR}">` +
          `${resetCountdown(w.resets_at, nowEpoch)}</span>`;
      }
      if (w !== weekly && left === 0) {
        const reset = w.label === 'month'
          ? resetDate(w.resets_at)
          : resetClock(w.resets_at);
        return `<span foreground="${EMPTY_COLOR}">` +
          `${reset}</span>`;
      }
      return `<span foreground="${percentColor(left)}">${estimateMark}${left}</span>`;
    })
    .join(`<span foreground="${NEUTRAL_COLOR}">${separator}</span>`);
  const staleMark = snapshot.stale
    ? `<span foreground="${labelColor}">?</span>`
    : '';
  return `<span foreground="${labelColor}">${tag} </span>${parts}${staleMark}${creditMark}`;
}

/**
 * Format the OpenCode Free segment: estimated remaining percent plus the
 * reset wall-clock time alongside it.
 *
 * The free tier's allowance is a daily (24h) request window, so its reset is
 * a clock time rather than a rolling countdown; the compact tile always
 * shows that reset time next to the `~NN` estimate. When the window is
 * exhausted, the red reset countdown takes over exactly like other CLIs.
 *
 * @param {string} tag - Display tag, always ``OC``.
 * @param {object} snapshot - One CLI entry from status.json.
 * @param {number} [nowEpoch] - Current epoch seconds; injectable for tests.
 * @returns {string} Segment markup.
 */
function opencodeFreeBarMarkup(tag, snapshot, nowEpoch = GLib.get_real_time() / 1000000) {
  print(`tag=${tag}, snapshot=${JSON.stringify(snapshot)}, nowEpoch=${nowEpoch}`);
  const windows = (snapshot?.windows ?? [])
    .filter(window => window?.label !== 'luna_reserve');
  if (!windows.length || snapshot.error)
    return segmentMarkup(tag, snapshot, nowEpoch);
  const first = windows[0];
  const left = percentLeft(first, nowEpoch);
  const color = percentColor(left);
  const estimateMark = first.estimated === true ? '~' : '';
  if (left === 0 && Number(first.resets_at) > nowEpoch) {
    const result = `<span foreground="${EMPTY_COLOR}">${tag} </span>` +
      `<span foreground="${EMPTY_COLOR}">${resetCountdown(first.resets_at, nowEpoch)}</span>`;
    print(result);
    return result;
  }
  const reset = Number(first.resets_at) > nowEpoch ? resetClock(first.resets_at) : '';
  const resetPart = reset
    ? `<span foreground="${NEUTRAL_COLOR}"> ${reset}</span>`
    : '';
  const staleMark = snapshot.stale
    ? `<span foreground="${color}">?</span>`
    : '';
  const result = `<span foreground="${color}">${tag} </span>` +
    `<span foreground="${color}">${estimateMark}${left}</span>${resetPart}${staleMark}`;
  print(result);
  return result;
}

/**
 * Find a Codex snapshot's Luna reserve window.
 *
 * The poller keeps Luna as a named window on the account whose pane exposed
 * it. The helper is kept separate from the ordinary window list so the
 * compact bar can place the reserve next to that account without replacing a
 * real account's weekly limit.
 *
 * @param {?object} snapshot - Codex CLI or account snapshot.
 * @returns {?object} Luna reserve window, or null when absent.
 */
function lunaReserveWindow(snapshot) {
  return (snapshot?.windows ?? [])
    .find(window => window?.label === 'luna_reserve') ?? null;
}

/**
 * Find the Luna reserve window belonging to one Codex account.
 *
 * @param {?object} snapshot - Combined or selected-account Codex snapshot.
 * @param {number|string} instanceId - Account id for the compact segment.
 * @returns {?object} This account's Luna reserve window, or null.
 */
function codexLunaReserveWindow(snapshot, instanceId) {
  const instance = (snapshot?.instances ?? [])
    .find(candidate => String(candidate?.id ?? '') === String(instanceId));
  const fromInstance = lunaReserveWindow(instance);
  if (fromInstance)
    return fromInstance;
  return String(snapshot?.selected ?? 1) === String(instanceId)
    ? lunaReserveWindow(snapshot)
    : null;
}

/**
 * Render the compact Luna reserve percentage for the taskbar.
 *
 * Depleted reserves stay available to the details menu but are omitted from
 * the compact bar, where a red zero would otherwise obscure the primary
 * account windows.
 *
 * @param {?object} reserve - Luna reserve window.
 * @param {number} nowEpoch - Current epoch seconds.
 * @returns {string} Compact markup, or an empty string when depleted/absent.
 */
function lunaReserveMarkup(reserve, nowEpoch) {
  if (!reserve)
    return '';
  const left = percentLeft(reserve, nowEpoch);
  if (left === 0)
    return '';
  return `<span foreground="${percentColor(left)}">${left}</span>`;
}

/**
 * Give the details menu a readable name for Codex's special window.
 *
 * @param {?object} window - Snapshot window.
 * @returns {string} Human-readable window name.
 */
function codexWindowTitle(window) {
  return window?.label === 'luna_reserve'
    ? 'Luna Reserve'
    : String(window?.label ?? '');
}

/**
 * Whether a spending-page field is on-demand / spend-limit / pay-as-you-go.
 *
 * Those never belong on the CRS segment or its details menu.
 *
 * @param {string} text - Field label or value.
 * @returns {boolean} True when the text names an excluded surface.
 */
function isOnDemandField(text) {
  const n = String(text ?? '').toLowerCase().replace(/[^a-z0-9]/g, '');
  return n.includes('ondemand') || n.includes('spendlimit') ||
    n.includes('payasyougo');
}

/**
 * Human-readable included-usage pool name for the Cursor details menu.
 *
 * @param {?string} label - Snapshot window label.
 * @returns {string} Display name.
 */
/**
 * Extra CRS details-menu lines besides per-window remainders.
 *
 * Included-usage fields are listed; the snapshot-level usage-limit reset
 * date is never included (not ``usage limit reset — resets 14 Oct``).
 *
 * @param {object} snapshot - Cursor CLI entry from status.json.
 * @returns {string[]} Menu line texts without a leading indent.
 */
function cursorExtraDetailTexts(snapshot) {
  const lines = [];
  for (const field of snapshot?.included_fields ?? []) {
    const label = String(field?.label ?? '');
    const text = String(field?.text ?? '');
    if (!label || !text || isOnDemandField(label) || isOnDemandField(text))
      continue;
    if (/usage limit reset/i.test(label) || /usage limit reset/i.test(text))
      continue;
    lines.push(`${label}: ${text}`);
  }
  return lines;
}

function cursorWindowLabel(label) {
  switch (label) {
    case 'cursor_models':
      return 'Cursor Models';
    case 'other_models':
      return 'Other Models';
    case 'grok_bot':
      return 'Grok Bot';
    default:
      return String(label ?? '');
  }
}

/**
 * Compact CRS markup: the CRS tag and three included remainders.
 *
 * On-demand fields are never drawn. The snapshot-level usage-limit reset
 * date is not appended on the compact segment. Exhausted monthly pools
 * still show that window's own calendar date in place of 0; Grok Bot
 * (weekly) shows a weekday clock.
 *
 * @param {string} tag - Short tag, always ``CRS``.
 * @param {object} snapshot - Cursor CLI entry from status.json.
 * @param {number} [nowEpoch] - Current epoch seconds; injectable for tests.
 * @returns {string} Segment markup.
 */
function cursorBarMarkup(tag, snapshot, nowEpoch = GLib.get_real_time() / 1000000) {
  const windows = snapshot?.windows ?? [];
  if (!windows.length || snapshot.error)
    return segmentMarkup(tag, snapshot, nowEpoch);
  const tagLeft = percentLeft(windows[0], nowEpoch);
  const tagColor = percentColor(tagLeft);
  const parts = windows.map(w => {
    const left = percentLeft(w, nowEpoch);
    if (left === 0) {
      const clock = w.label === 'grok_bot'
        ? resetClock(w.resets_at)
        : resetDate(w.resets_at);
      return `<span foreground="${EMPTY_COLOR}">${clock}</span>`;
    }
    return `<span foreground="${percentColor(left)}">${left}</span>`;
  }).join(`<span foreground="${NEUTRAL_COLOR}">·</span>`);
  const staleMark = snapshot.stale
    ? `<span foreground="${tagColor}">?</span>`
    : '';
  return `<span foreground="${tagColor}">${tag} </span>${parts}${staleMark}`;
}

/** Check that the poller is still producing current status snapshots.
 * Parameters: status - published poller document; nowEpoch - current Unix time.
 * Returns: true when its generation time and polling interval are valid.
 */
function statusIsCurrent(status, nowEpoch) {
  print(`status=${JSON.stringify(status)}, nowEpoch=${nowEpoch}`);
  const generated = status?.generated_at;
  const interval = status?.poll_interval_seconds ?? 5;
  const age = nowEpoch - generated;
  const result = typeof generated === 'number' && Number.isFinite(generated) &&
    typeof interval === 'number' && Number.isFinite(interval) &&
    age >= -30 && age <= Math.max(300, Math.min(interval, 3600) * 3);
  print(result);
  return result;
}

/** Determine whether a provider returned a usable usage reading.
 * Parameters: snapshot - provider status from the poller.
 * Returns: true when the poller verified current usage.
 */
function hasVerifiedUsage(snapshot) {
  print(`snapshot=${JSON.stringify(snapshot)}`);
  const result = snapshot?.available === true;
  print(result);
  return result;
}

/** Retain only Codex logins with independently verified usage.
 * Parameters: snapshot - Codex status with optional account rows.
 * Returns: filtered snapshot, or null when no account has usable usage.
 */
function verifiedCodexSnapshot(snapshot) {
  print(`snapshot=${JSON.stringify(snapshot)}`);
  let result = null;
  if (snapshot && snapshot.enabled !== false) {
    if (Array.isArray(snapshot.instances) && snapshot.instances.length) {
      const instances = snapshot.instances.filter(hasVerifiedUsage);
      if (instances.length)
        result = {...snapshot, instances, error: null, stale: false};
    } else if (hasVerifiedUsage(snapshot)) {
      result = snapshot;
    }
  }
  print(JSON.stringify(result));
  return result;
}

/**
 * Track whether fresh Codex reset timestamps move with their observation times.
 * Parameters: tracking - account/window history; snapshot - Codex data; nowEpoch - current epoch seconds; maxAge - maximum observation age in seconds.
 * Returns: the updated history map.
 */
function updateCodexWindowTracking(tracking, snapshot, nowEpoch, maxAge = 300) {
  print(`tracking=${JSON.stringify([...tracking])}, snapshot=${JSON.stringify(snapshot)}, nowEpoch=${nowEpoch}, maxAge=${maxAge}`);
  const instances = snapshot?.instances?.length ? snapshot.instances : [snapshot];
  const seen = new Set();
  for (const instance of instances) {
    const identity = `${instance?.id ?? snapshot?.selected ?? 1}:${instance?.home ?? ''}`;
    const authoritative = Array.isArray(instance?.timer_windows);
    const windows = authoritative ? instance.timer_windows : (instance?.windows ?? []);
    const observed = Number(authoritative ? instance.timer_observed_at : instance?.observed_at);
    const matchingHome = !authoritative || (instance.timer_home &&
      (!instance.home || instance.home === instance.timer_home));
    for (const window of windows) {
      if (!['5h', 'week'].includes(window.label))
        continue;
      const key = `${identity}:${window.label}`;
      seen.add(key);
      const reset = Number(window.resets_at);
      const prior = tracking.get(key);
      const source = authoritative ? 'codex_metadata' : (instance.source ?? null);
      // A late writer can publish an old snapshot after a newer one.
      if (snapshot?.enabled !== false && matchingHome && prior?.source === source &&
          Number.isFinite(observed) && prior.latest <= nowEpoch + 30 && observed < prior.latest)
        continue;
      if (snapshot?.enabled === false || !matchingHome ||
          (!authoritative && (instance.error || instance.stale)) ||
          !Number.isFinite(observed) || observed <= 0 || observed > nowEpoch + 30 ||
          nowEpoch - observed > maxAge) {
        tracking.delete(key);
        continue;
      }
      // A transient pane-only snapshot must not discard fresher metadata.
      // Fresh positive usage still immediately cancels an idle warning.
      if (!authoritative && prior?.source === 'codex_metadata' &&
          prior.latest <= nowEpoch + 30 && nowEpoch - prior.latest <= maxAge) {
        if (observed > prior.latest && window.used_percent > 0)
          prior.idle = false;
        continue;
      }
      if (authoritative && window.used_percent === 0 && window.resets_at === null) {
        tracking.set(key, {observed, latest: observed, reset: null, source, idle: true});
        continue;
      }
      if (!Number.isFinite(reset) || reset <= 0 ||
          typeof window.used_percent !== 'number' || !Number.isFinite(window.used_percent) ||
          window.used_percent < 0 || window.used_percent > 100) {
        tracking.delete(key);
        continue;
      }
      if (!prior || prior.source !== source || prior.reset === null ||
          prior.latest > nowEpoch + 30 || nowEpoch - prior.latest > maxAge ||
          window.used_percent > 0 || (prior.idle && observed > prior.latest &&
            reset - prior.latestReset < Math.max(1, observed - prior.latest - 65))) {
        tracking.set(key, {observed, latest: observed, reset, latestReset: reset, source, idle: false});
      } else if (observed - prior.observed >= (authoritative ? 45 : 180)) {
        const elapsed = observed - prior.observed;
        const delta = reset - prior.reset;
        // Metadata timestamps have second precision. Pane clocks are rounded
        // to minutes and need a longer observation to distinguish drift.
        const idle = authoritative
          ? delta >= 30 && Math.abs(delta - elapsed) <= 20
          : delta >= 120 && Math.abs(delta - elapsed) <= 65;
        tracking.set(key, {observed, latest: observed, reset, latestReset: reset, source, idle});
      } else if (observed > prior.latest) {
        prior.latest = observed;
        prior.latestReset = reset;
      }
    }
  }
  for (const key of tracking.keys()) {
    if (!seen.has(key) && nowEpoch - (tracking.get(key)?.latest ?? 0) > maxAge)
      tracking.delete(key);
  }
  print(JSON.stringify([...tracking]));
  return tracking;
}

/**
 * Join independent Codex account segments with a gray pipe.
 *
 * Agent Command Center registers extra ChatGPT logins as isolated
 * ``CODEX_HOME`` directories. Each account is tagged ``CX1``, ``CX2``, …
 * with a light-blue→purple identity color. Remaining-percent digits keep
 * the usual green→red usage gradient, including a red reset clock next to
 * the tag when a window is exhausted.
 *
 * @param {string} tag - Unused; kept so the call site matches other CLIs.
 * @param {object} snapshot - Codex CLI entry from status.json.
 * @param {number} [nowEpoch] - Current epoch seconds; injectable for tests.
 * @returns {string} Combined segment markup.
 */
function codexBarMarkup(tag, snapshot, nowEpoch = GLib.get_real_time() / 1000000) {
  const instances = snapshot?.instances;
  if (!Array.isArray(instances) || instances.length < 1) {
    return codexInstanceTileMarkup(snapshot, snapshot, 1, nowEpoch);
  }
  const count = instances.length;
  const sep = `<span foreground="${NEUTRAL_COLOR}"> | </span>`;
  return instances.map((instance) => codexInstanceTileMarkup(instance, snapshot, count, nowEpoch)).join(sep);
}

/**
 * Resolve a stored failover destination to its badge tag text.
 *
 * Accepts the legacy numeric form (`2` → `CX2`) and the badge tag form
 * (`CX2`, `VB1`) the poller publishes for cross-provider destinations, so a
 * tile can read `CX2 43·57→VB1` exactly like the CLI-side banner.
 *
 * @param {?number|string} target - Destination from status.json.
 * @returns {string} The badge tag, or '' when no target is scheduled.
 */
function failoverTagText(target) {
  const numeric = Number(target);
  if (Number.isInteger(numeric) && numeric > 0)
    return `CX${numeric}`;
  if (typeof target === 'string' && /^[A-Z]{2}[1-9]\d*$/.test(target))
    return target;
  return '';
}

// Destination colors match the panel's provider identifiers. Mistral uses
// the amber from the bundled full-color mark.
const FAILOVER_PROVIDER_COLORS = {
  CX: '#7ec8ff',
  VB: '#ffaf01',
  AG: '#8ab4f8',
  CC: '#d97757',
  GK: '#c4b5fd',
  OC: '#a7cf8e',
  OA: '#e7c675',
};

/**
 * Render one destination identifier, with a translucent brand tint on handoffs
 * and an optional red strikethrough when the destination is 5h-limited.
 * Parameters: target - persisted account id or badge; source - source provider badge;
 *   struck - true to draw a red strikethrough line over the unavailable target.
 * Returns: Pango markup for the arrow and destination, or an empty string.
 */
function failoverTargetMarkup(target, source = '', struck = false) {
  print(`target=${target}, source=${source}, struck=${struck}`);
  const tag = failoverTagText(target);
  const provider = tag.slice(0, 2);
  const brand = source && !source.startsWith(provider) ? FAILOVER_PROVIDER_COLORS[provider] : null;
  const background = brand ? ` background="${brand}" background_alpha="18%"` : '';
  const strike = struck ? ' strikethrough="true" strikethrough_color="#ff3c3c"' : '';
  const result = tag ? `<span foreground="${brand || NEUTRAL_COLOR}"${background}${strike}>→${tag}</span>` : '';
  print(result);
  return result;
}

/**
 * Resolve a Codex tile's effective failover destination when its scheduled
 * Codex target has reached the 5h failover limit.
 *
 * When the target Codex instance is inside the incoming 5h failsafe reserve
 * (used_percent >= 95 with reset pending) and 5h failover applies, the
 * original target is returned as `struckTarget` and an available peer Codex
 * instance (preferring `priority`, else lowest instance id) is chosen as
 * `redirect` when one exists.
 *
 * Parameters: instance - source Codex instance snapshot; snapshot - combined
 *   Codex snapshot containing `instances`; blockedAccounts - optional set of
 *   weekly-blocked account id strings; priority - optional priority account id
 *   string; nowEpoch - current epoch seconds.
 * Returns: object `{ target, struckTarget, redirect }` describing the route.
 */
function resolveCodexFailoverTarget(
  instance,
  snapshot,
  blockedAccounts = null,
  priority = '',
  nowEpoch = GLib.get_real_time() / 1000000,
) {
  print(`instance=${JSON.stringify(instance)} snapshot=${JSON.stringify(snapshot)} blockedAccounts=${blockedAccounts ? [...blockedAccounts].join(',') : 'null'} priority=${priority} nowEpoch=${nowEpoch}`);
  const rawTarget = instance?.failover_target ?? null;
  const tag = failoverTagText(rawTarget);
  if (!tag || !tag.startsWith('CX')) {
    const unchanged = {target: rawTarget, struckTarget: null, redirect: null};
    print(JSON.stringify(unchanged));
    return unchanged;
  }
  const instances = Array.isArray(snapshot?.instances) ? snapshot.instances : [];
  const sourceId = String(instance?.id ?? snapshot?.selected ?? 1);
  const targetId = tag.slice(2);
  const targetInstance = instances.find(peer => String(peer?.id) === targetId);
  const sourceOn5h = instance?.failover_on_5h === true;
  const targetOn5h = targetInstance?.failover_on_5h === true;
  const target5hLimited = Boolean(
    targetInstance &&
    (sourceOn5h || targetOn5h) &&
    fiveHourFailsafeWindow(targetInstance, nowEpoch, true) !== null
  );
  if (!target5hLimited) {
    const unchanged = {target: rawTarget, struckTarget: null, redirect: null};
    print(JSON.stringify(unchanged));
    return unchanged;
  }
  const eligible = instances.filter(peer => {
    const peerId = String(peer?.id ?? '');
    if (!peerId || peerId === sourceId || peerId === targetId)
      return false;
    if (blockedAccounts?.has(peerId))
      return false;
    if (peer?.stale === true || peer?.authenticated === false || peer?.available === false || peer?.error)
      return false;
    if (fiveHourExhaustedWindow(peer, nowEpoch) !== null)
      return false;
    const weekExhausted = (peer?.windows ?? []).some(
      w => w?.label === 'week' && percentLeft(w, nowEpoch) === 0
    );
    if (weekExhausted)
      return false;
    const peerOn5h = peer?.failover_on_5h === true;
    if ((sourceOn5h || peerOn5h) && fiveHourFailsafeWindow(peer, nowEpoch, true) !== null)
      return false;
    return true;
  });
  const priorityStr = String(priority ?? '');
  const chosen = eligible.find(peer => String(peer?.id) === priorityStr) ??
    eligible.sort((a, b) => Number(a?.id ?? 0) - Number(b?.id ?? 0))[0] ??
    null;
  const redirect = chosen ? chosen.id : null;
  const result = {target: redirect, struckTarget: rawTarget, redirect};
  print(JSON.stringify(result));
  return result;
}

/**
 * Details-menu suffix marking a route that fails over on 5h exhaustion.
 * The panel tile stays compact without the 5h marker; the sub menu where all
 * details are shown carries the indication instead.
 * Parameters: snapshot - account status including saved destination and trigger;
 *   source - the source badge (e.g. `CX2`, `AG1`) owning the menu section.
 * Returns: ` — 5h failover` for an armed 5h-enabled route, else empty text.
 */
function failover5hMenuSuffix(snapshot, source) {
  print(`snapshot=${snapshot}, source=${source}`);
  const target = failoverTagText(snapshot?.failover_target);
  const result = snapshot?.failover_on_5h === true && target && target !== source
    ? ' — 5h failover' : '';
  print(result);
  return result;
}

/**
 * Render one clickable Codex instance tile, e.g. "CX2 43·57→CX1".
 *
 * A blocked (red weekly-strike) tile is not clickable and has no live console
 * to fail over, so its failover arrow is omitted to reduce clutter. When the
 * scheduled Codex destination has reached its 5h failover limit, the original
 * target is rendered with a red strikethrough and followed by an automatic
 * redirect to another available Codex instance if one exists.
 *
 * Parameters: instance - one entry from snapshot.instances; snapshot - combined
 *   Codex entry from status.json; count - how many instances are on the bar;
 *   nowEpoch - current epoch seconds; blocked - true while the instance is
 *   weekly-blocked; blockedAccounts - optional set of weekly-blocked id strings;
 *   priority - optional priority account id string.
 * Returns: tile Pango markup.
 */
function codexInstanceTileMarkup(
  instance,
  snapshot,
  count,
  nowEpoch = GLib.get_real_time() / 1000000,
  blocked = false,
  blockedAccounts = null,
  priority = '',
) {
  print(`instance=${JSON.stringify(instance)} snapshot=${JSON.stringify(snapshot)} count=${count} nowEpoch=${nowEpoch} blocked=${blocked} blockedAccounts=${blockedAccounts ? [...blockedAccounts].join(',') : 'null'} priority=${priority}`);
  const id = instance?.id ?? snapshot?.selected ?? 1;
  const tag = `CX${id}`;
  const base = segmentMarkup(
    tag,
    instance,
    nowEpoch,
    instanceTagColor(id, count),
  );
  let failover = '';
  if (!blocked) {
    const resolved = typeof resolveCodexFailoverTarget === 'function'
      ? resolveCodexFailoverTarget(instance, snapshot, blockedAccounts, priority, nowEpoch)
      : {target: instance?.failover_target ?? null, struckTarget: null, redirect: null};
    if (resolved.struckTarget) {
      failover = failoverTargetMarkup(resolved.struckTarget, 'CX', true) +
        (resolved.redirect ? failoverTargetMarkup(resolved.redirect, 'CX') : '');
    } else if (resolved.target) {
      failover = failoverTargetMarkup(resolved.target, 'CX');
    }
  }
  const reserveMarkup = lunaReserveMarkup(
    codexLunaReserveWindow(snapshot, id),
    nowEpoch,
  );
  const result = reserveMarkup
    ? `${base}${failover}<span foreground="${NEUTRAL_COLOR}">·</span>${reserveMarkup}`
    : `${base}${failover}`;
  print(result);
  return result;
}

/**
 * Map a click x-coordinate onto a Codex instance tile.
 *
 * @param {Array<{id: string, x: number, width: number}>} tiles - Tile boxes
 *   in stage coordinates, any order.
 * @param {number} x - Click x in stage coordinates.
 * @returns {?string} The tile's instance id, or null when the click landed
 *   outside every tile (forecast prefix, gap, separator).
 */
function codexInstanceIdAtX(tiles, x) {
  const sorted = [...tiles].sort((a, b) => a.x - b.x);
  for (const tile of sorted) {
    if (x >= tile.x && x < tile.x + tile.width)
      return tile.id;
  }
  return null;
}

/**
 * Build the failover-helper argv for one taskbar click.
 * Parameters: poller - absolute helper path; instanceId - clicked instance;
 *   crossProvider - true to cycle other CLIs; on5h - allow five-hour exhaustion.
 * Returns: subprocess argv.
 */
function codexFailoverClickArgv(poller, instanceId, crossProvider, on5h = false) {
  printerr(`poller=${poller}, instanceId=${instanceId}, crossProvider=${crossProvider}, on5h=${on5h}`);
  const mode = crossProvider ? (on5h ? 'provider-5h' : 'provider') : (on5h ? 'account-5h' : 'account');
  const result = [poller, CODEX_FAILOVER_SUBCOMMAND, mode, String(instanceId)];
  printerr(JSON.stringify(result));
  return result;
}

/**
 * Apply codex-failover-click change records to an in-memory status snapshot.
 *
 * The helper prints one record per changed console as `{"from": "CXn",
 * "target": ..., "on_5h": ...}`; painting them right away makes the tile arrow change on
 * click, like the CLI-side banner, without waiting for the next poller tick.
 *
 * @param {object} status - parsed status.json the button last rendered.
 * @param {Array<{from: string, target: number|string}>} records - helper output records.
 * @returns {object} The same status object with failover_target values updated.
 */
function applyFailoverRecords(status, records) {
  print(`status=${status}, records=${JSON.stringify(records)}`);
  const codex = status?.clis?.codex;
  const instances = Array.isArray(codex?.instances) && codex.instances.length
    ? codex.instances
    : codex ? [codex] : [];
  const list = Array.isArray(records) ? records : [];
  for (const record of list) {
    const source = record?.from;
    const match = /^CX(\d+)$/.exec(String(source ?? ''));
    const target = record?.target;
    const value = failoverTagText(target) ? target : null;
    const on5h = value !== null && record?.on_5h === true;
    if (match) {
      for (const instance of instances) {
        if (String(instance?.id ?? codex.selected ?? 1) === match[1]) {
          instance.failover_target = value;
          instance.failover_on_5h = on5h;
        }
      }
    } else {
      const provider = CLI_TAGS.find(([, , badge]) => badge && badge === source);
      const snapshot = provider && status?.clis?.[provider[0]];
      if (snapshot) {
        snapshot.failover_target = value;
        snapshot.failover_on_5h = on5h;
      }
    }
  }
  print(status);
  return status;
}

/**
 * Resolve the installed poller binary that serves the failover-click subcommand.
 *
 * @returns {string} Absolute path to ~/.local/bin/agentic-cli-status.
 */
function codexFailoverPollerPath() {
  return GLib.build_filenamev([GLib.get_home_dir(), '.local', 'bin', POLLER_BIN]);
}

/**
 * Color one forecast percent with the shared remaining-budget scale.
 *
 * 100% is green (`#8ff0a4`), 0% is red (`#ff0000`) — the same
 * :func:`percentColor` mapper used by every other bar percentage. There is
 * no forecast-specific gradient.
 *
 * @param {number} percent - Rounded 0-100 consensus.
 * @returns {string} Pango span for `NN%`.
 */
function forecastPercentMarkup(percent) {
  return `<span foreground="${percentColor(percent)}">${percent}%</span>`;
}

/** Escape forecast menu text and color every displayed percentage. */
function forecastMenuMarkup(text) {
  return GLib.markup_escape_text(String(text), -1).replace(
    /(\d+(?:\.\d+)?)%/g,
    (_match, percent) => forecastPercentMarkup(Number(percent)),
  );
}

/**
 * Render compact reset forecasts immediately before Codex usage.
 * Parameters: forecast - reset source snapshot; tag - compact Codex tag;
 *   snapshot - Codex usage snapshot; nowEpoch - current epoch seconds.
 * Returns: Forecast and Codex usage Pango markup.
 */
/**
 * Render just the reset-forecast prefix of the Codex segment.
 *
 * Extracted so the per-instance tile box can paint the forecast ahead of the
 * first CXn tile without joining every instance into one label.
 *
 * @param {?object} forecast - The `codex_reset_forecast` status entry.
 * @returns {string} Pango markup for the forecast percentages, or '' when
 *   the forecast is disabled or has no consensus.
 */
function codexForecastPrefixMarkup(forecast) {
  if (forecast?.enabled !== true)
    return '';
  const roundedPercent = (value) => {
    if (typeof value !== 'number' || !Number.isFinite(value))
      return null;
    return Math.round(Math.min(100, Math.max(0, value)));
  };
  let p24 = roundedPercent(forecast.consensus_percent_24h);
  let p48 = roundedPercent(forecast.consensus_percent_48h);
  const configured = roundedPercent(forecast.consensus_percent);
  const horizon = String(forecast.horizon ?? '24h');
  if (p24 === null && horizon !== '48h')
    p24 = configured;
  if (p48 === null && horizon === '48h')
    p48 = configured;
  if (p24 === null && p48 === null)
    return '';
  let percentages = '';
  if (p24 !== null)
    percentages += forecastPercentMarkup(p24);
  if (p24 !== null && p48 !== null)
    percentages += `<span foreground="${NEUTRAL_COLOR}">-</span>`;
  if (p48 !== null)
    percentages += forecastPercentMarkup(p48);
  const staleMark = forecast.stale
    ? `<span foreground="${NEUTRAL_COLOR}">?</span>`
    : '';
  return `${CLUTTER_MARKUP_PREFIX}` +
    `<span>${percentages}${staleMark}</span>`;
}

function codexBarWithForecastMarkup(
  forecast,
  tag,
  snapshot,
  nowEpoch = GLib.get_real_time() / 1000000,
) {
  const codex = codexBarMarkup(tag, snapshot, nowEpoch);
  const resetForecast = codexForecastPrefixMarkup(forecast);
  const result = resetForecast
    ? `${resetForecast}<span foreground="${NEUTRAL_COLOR}"> | </span>${codex}`
    : codex;
  return result;
}

/**
 * Add a flash to verified inactive full Codex windows in the existing markup.
 * Parameters: forecast - reset forecast; tag - CLI label; snapshot - account data; nowEpoch - current epoch seconds; tracking - observed timer states; bright - flash phase.
 * Returns: compact Codex and forecast markup.
 */
function flashingCodexBarMarkup(forecast, tag, snapshot, nowEpoch, tracking, bright) {
  print(`forecast=${JSON.stringify(forecast)}, tag=${tag}, snapshot=${JSON.stringify(snapshot)}, nowEpoch=${nowEpoch}, tracking=${JSON.stringify([...tracking])}, bright=${bright}`);
  const base = codexBarWithForecastMarkup(forecast, tag, snapshot, nowEpoch);
  if (!bright || !snapshot || (snapshot.error && !snapshot.instances?.length)) {
    print(base);
    return base;
  }
  const instances = snapshot.instances?.length ? snapshot.instances : [snapshot];
  const separator = `<span foreground="${NEUTRAL_COLOR}"> | </span>`;
  const chunks = base.split(separator);
  const offset = chunks.length - instances.length;
  for (let index = 0; index < instances.length; index++) {
    const instance = instances[index];
    if (instance.error || offset + index < 0)
      continue;
    chunks[offset + index] = flashCodexInstanceChunk(
      chunks[offset + index], instance, snapshot, nowEpoch, tracking);
  }
  const result = chunks.join(separator);
  print(result);
  return result;
}

/**
 * Apply the idle-window flash to one instance's tile markup.
 *
 * @param {string} chunk - The instance's segment markup.
 * @param {object} instance - One entry from snapshot.instances.
 * @param {object} snapshot - Combined Codex entry from status.json.
 * @param {number} nowEpoch - Current epoch seconds.
 * @param {Map} tracking - Observed timer states keyed by `id:home:label`.
 * @returns {string} Chunk with verified inactive full windows painted white.
 */
function flashCodexInstanceChunk(chunk, instance, snapshot, nowEpoch, tracking) {
  const id = instance.id ?? snapshot.selected ?? 1;
  const windows = (instance.windows ?? []).filter(window => window?.label !== 'luna_reserve');
  const weekly = windows.find(window => window.label === 'week');
  if (weekly && percentLeft(weekly, nowEpoch) === 0)
    return chunk;
  const full = windows.filter(window => percentLeft(window, nowEpoch) === 100);
  let position = 0;
  const needle = `<span foreground="${percentColor(100)}">100</span>`;
  return chunk.replaceAll(needle, match => {
    const window = full[position++];
    const key = `${id}:${instance.home ?? ''}:${window?.label}`;
    return window?.used_percent === 0 && tracking.get(key)?.idle
      ? '<span foreground="#ffffff">100</span>' : match;
  });
}

/** Format a forecast probability for the details menu. */
function formatForecastPercent(value) {
  if (typeof value !== 'number' || !Number.isFinite(value))
    return '';
  const rounded = Math.round(Math.min(100, Math.max(0, value)) * 10) / 10;
  return `${rounded}%`;
}

/** Format a published cumulative trading volume as whole US dollars. */
function formatForecastVolume(value) {
  if (typeof value !== 'number' || !Number.isFinite(value) || value < 0)
    return '';
  return `$${value.toLocaleString('en-US', {
    maximumFractionDigits: 0,
  })}`;
}

/** Shorten a daily Polymarket date such as `September 23` to `23.9`. */
function formatPolymarketDate(label) {
  const match = /^([A-Za-z]+) (\d{1,2})$/.exec(label);
  if (!match)
    return label;
  const months = ['January', 'February', 'March', 'April', 'May', 'June',
    'July', 'August', 'September', 'October', 'November', 'December'];
  const month = months.indexOf(match[1]) + 1;
  const day = Number(match[2]);
  return month > 0 && day >= 1 && day <= 31 ? `${day}.${month}` : label;
}

/**
 * Build the reset-forecast entries shown above every CLI details section.
 *
 * Each source gets one named row containing every horizon it publishes. A
 * failed forecast source remains visible as unavailable; link-only reference
 * sources show their purpose without implying they contributed a percentage.
 *
 * Parameters: forecast - reset source snapshot.
 * Returns: Heading followed by one linked entry per source.
 */
function codexResetForecastMenuEntries(forecast) {
  if (forecast?.enabled !== true) {
    return [];
  }
  const horizon = String(forecast.horizon ?? '24h');
  const entries = [{
    kind: 'heading',
    name: 'Codex reset forecast',
    text: 'Codex reset forecast',
    url: null,
  }];
  for (const site of forecast.sites ?? []) {
    const name = String(site?.name ?? site?.id ?? 'Unknown site').trim() ||
      'Unknown site';
    // Only a freshly identified weekly market may render count outcomes.
    const sitePredictions = site?.id === 'polymarket' && site?.detail !== 'weekly-count markets · Yes price'
      ? (site?.predictions ?? []).filter(prediction => {
        const label = String(prediction?.label ?? '').trim();
        return /^\d{1,2}\.\d{1,2}$/.test(formatPolymarketDate(label));
      })
      : site?.predictions ?? [];
    const predictions = sitePredictions.flatMap(prediction => {
      const percent = formatForecastPercent(prediction?.percent);
      if (!percent)
        return [];
      const rawLabel = String(prediction?.label ?? horizon).trim() || horizon;
      const label = site?.id === 'polymarket'
        ? formatPolymarketDate(rawLabel) : rawLabel;
      const volume = formatForecastVolume(prediction?.volume_usd);
      return [`${label}: ${percent}${volume ? ` ${volume}` : ''}`];
    });
    entries.push({
      kind: 'site',
      name,
      text: site?.reference === true
        ? `${name} — ${String(site?.detail ?? 'reset history')}`
        : predictions.length
          ? `${name} — ${predictions.join(' · ')}${site?.error ? ' · last known' : ''}`
          : site?.id === 'polymarket' && site?.detail === 'no open market'
            ? `${name} — no open market`
            : `${name} — unavailable`,
      url: site?.url ?? null,
    });
  }
  return entries;
}

/**
 * Open a vetted forecast site in the desktop's default browser.
 *
 * Only HTTPS links are accepted because status.json is a local data boundary
 * and must not be able to launch arbitrary URI handlers.
 *
 * @param {*} url - Candidate site URL from status.json.
 * @param {string} name - Site name used in diagnostics.
 * @returns {boolean} Whether an asynchronous browser launch was requested.
 */
function openExternalUrl(url, name) {
  if (typeof url !== 'string' || !url.startsWith('https://')) {
    log('warn', `refusing non-HTTPS forecast link for ${name}`);
    return false;
  }
  try {
    Gio.AppInfo.launch_default_for_uri_async(
      url,
      null,
      null,
      (_source, result) => {
        try {
          Gio.AppInfo.launch_default_for_uri_finish(result);
          log('info', `opened forecast site ${name}`);
        } catch (error) {
          log('warn', `could not open forecast site ${name}: ${error}`);
        }
      },
    );
    return true;
  } catch (error) {
    log('warn', `could not request forecast site ${name}: ${error}`);
    return false;
  }
}

/**
 * Details-menu heading for one Codex account instance.
 *
 * @param {object} instance - One entry from snapshot.instances.
 * @returns {string} Heading such as "Codex [2] trial *".
 */
function codexInstanceTitle(instance) {
  const id = instance?.id ?? '?';
  const label = String(instance?.label ?? '').trim();
  const mark = instance?.selected ? ' *' : '';
  const tag = failoverTagText(instance?.failover_target);
  const failover = tag ? ` → ${tag}` : '';
  return label ? `Codex [${id}] ${label}${mark}${failover}` : `Codex [${id}]${mark}${failover}`;
}

/**
 * Format an epoch reset time for the details menu in the local timezone.
 * Parameters: epoch - reset Unix time; label - window label.
 * Returns: localized reset suffix, or an empty string when no reset is known.
 */
function resetsText(epoch, label) {
  print(`epoch=${epoch}, label=${label}`);
  let result = '';
  if (epoch) {
    const reset = label === 'month' ? resetDate(epoch) : resetClock(epoch);
    result = ` — resets ${reset}`;
  }
  print(result);
  return result;
}

/** Format Codex's optional manual-reset allowance for the details heading. */
function resetAvailabilityText(count) {
  return Number.isInteger(count) && count >= 0
    ? ` — ${count} reset${count === 1 ? '' : 's'} available`
    : '';
}

/**
 * Details-menu heading for one CLI or Codex account section.
 *
 * The heading carries the `5h failover` indication that the compact panel
 * tile no longer shows, so the sub menu keeps the armed 5h route visible.
 *
 * @param {string} name - Human-readable CLI or instance title.
 * @param {object} snapshot - One CLI or instance entry from status.json.
 * @param {string} [source] - Source badge (e.g. `CX2`, `AG1`) owning the section.
 * @returns {string} Heading such as "Codex [1] — 5h failover (team) — 2 resets available".
 */
function cliSectionHeading(name, snapshot, source = '') {
  const plan = snapshot.error ? '' : (snapshot.plan ? ` (${snapshot.plan})` : '');
  return `${name}${failover5hMenuSuffix(snapshot, source)}${plan}${resetAvailabilityText(snapshot.resets_available)}`;
}

const AgenticCliStatusButton = GObject.registerClass(
class AgenticCliStatusButton extends PanelMenu.Button {
  /** Initialize the status button.
   * Parameters: self - button instance; mistralIcon - bundled color mark.
   * Returns: None.
   */
  _init(mistralIcon = null) {
    print(`self=${this}, mistralIcon=${mistralIcon}`);
    super._init(0.5, 'Agentic CLI Status');
    // Hover selects a single CXn tile, never the whole button: the button
    // itself stops tracking hover and each tile tracks its own hover state.
    this.track_hover = false;
    this._mistralIcon = mistralIcon;
    this._codexTracking = new Map();
    this._codexFlashId = 0;
    this._codexStatus = null;
    // The Codex segment groups numbered labels; each other CLI has one tile.
    this._codexTiles = new Map();
    this._box = new St.BoxLayout({ y_align: Clutter.ActorAlign.CENTER });
    this._segments = new Map();
    for (const [cliId, tag, badge] of CLI_TAGS) {
      if (cliId === 'codex') {
        const tiles = new St.BoxLayout({ y_align: Clutter.ActorAlign.CENTER });
        tiles.visible = false;
        this._segments.set(cliId, tiles);
        this._box.add_child(tiles);
        continue;
      }
      const divider = new St.Label({
        y_align: Clutter.ActorAlign.CENTER,
      });
      divider.visible = false;
      divider.clutter_text.set_markup(PANEL_DIVIDER);
      this._box.add_child(divider);
      const label = new St.Label({
        text: `${tag} –`,
        y_align: Clutter.ActorAlign.CENTER,
        style_class: 'acs-segment acs-off',
      });
      label._divider = divider;
      this._segments.set(cliId, label);
      const tile = badge && this._mistralIcon ? this._wrapFailoverLabel(label) : label;
      this._box.add_child(tile);
    }
    this.add_child(this._box);
    print(null);
  }

  /** Add the optional Mistral mark inside the same clickable tile as its identifier.
   * Parameters: self - button instance; label - source and destination text.
   * Returns: tile actor containing the text and the initially hidden mark.
   */
  _wrapFailoverLabel(label) {
    print(`self=${this}, label=${label}`);
    const tile = new St.BoxLayout({ y_align: Clutter.ActorAlign.CENTER });
    const mark = new St.Icon({
      gicon: this._mistralIcon,
      icon_size: 15,
      y_align: Clutter.ActorAlign.CENTER,
      style_class: 'acs-failover-mark',
    });
    mark.visible = false;
    tile.add_child(label);
    tile.add_child(mark);
    label._failoverTile = tile;
    label._mistralMark = mark;
    print(tile);
    return tile;
  }

  /** Handle one stage-level click that landed on this button.
     *
     * Right-click toggles the details menu; plain left-click cycles the
     * failover target through other accounts on the clicked CLI.
     * Alt+left-click cycles weekly provider handoffs. Super+Alt also enables 5h.
     * Ctrl+Shift toggles native 5h routing. Ctrl or Shift alone toggles the clicked CX tile’s priority.
     * Called from the stage's captured-event handler (a vfunc_event override
     * on this PanelMenu.Button subclass is not reliably invoked by this Shell
     * build), so every left/right press on the button is consumed before the
     * native left-click menu can open. When no event actor is reported, the
     * click falls back to the button's own on-screen box.
     *
     * Parameters: self - button instance; event - incoming Clutter event.
     * Returns: true when the click was consumed.
     */
    handlePanelClick(event) {
      print(`self=${this}, event=${event}`);
      if (event.type() !== Clutter.EventType.BUTTON_PRESS) {
        print(false);
        return false;
      }
      const button = event.get_button();
      if (button !== 1 && button !== 3) {
        print(false);
        return false;
      }
      // Only clicks that land on this button (or one of its tiles) count.
      let actor = global.stage.get_event_actor(event);
      while (actor && actor !== this)
        actor = actor.get_parent();
      if (actor !== this) {
        // Some Shell builds report no event actor during capture; fall back
        // to the button's own on-screen box so the click still lands.
        const [bx, by] = this.get_transformed_position();
        const [ex, ey] = event.get_coords();
        if (ex < bx || ex >= bx + this.get_width() ||
            ey < by || ey >= by + this.get_height()) {
          print(false);
          return false;
        }
      }
      if (button === 3) {
        // Right-click opens the details menu; left-click never does.
        this.menu.toggle();
        print(true);
        return true;
      }
      const state = event.get_state() ?? 0;
      const crossProvider = (state & MOD1_MASK) !== 0;
      const on5h = crossProvider && (state & SUPER_MASK) !== 0;
      const [x] = event.get_coords();
      const codexVisible = this._segments.get('codex')?.visible;
      const labels = codexVisible ? [...this._codexTiles] : [];
      for (const [cliId, label] of this._segments) {
        if (cliId !== 'codex' && label.visible)
          labels.push([label.reactive ? label._failoverTag : '', label]);
        if (label._divider?.visible)
          labels.push(['', label._divider]);
      }
      const tiles = labels.map(([id, label]) => {
        const actor = label._failoverTile ?? label;
        const [tx] = actor.get_transformed_position();
        return {id, x: tx, width: actor.get_width()};
      });
      const instanceId = codexInstanceIdAtX(tiles, x);
      if (!instanceId || this._blockedCodexAccounts?.has(String(instanceId))) {
        print(true);
        return true;
      }
      const modifiers = state & (CONTROL_MASK | SHIFT_MASK);
      if (!crossProvider && modifiers === (CONTROL_MASK | SHIFT_MASK)) {
        if (/^\d+$/.test(instanceId))
          this._runCodexFailoverClick(instanceId, false, true);
        print(true);
        return true;
      }
      if (!crossProvider && modifiers !== 0) {
        if (instanceId != null && /^\d+$/.test(instanceId))
          this._runCodexPriorityClick(instanceId);
        print(true);
        return true;
      }
      if (crossProvider || (/^\d+$/.test(instanceId) &&
          [...this._codexTiles.keys()].some(id => id !== instanceId && !this._blockedCodexAccounts?.has(id))))
        this._runCodexFailoverClick(instanceId, crossProvider, on5h);
      print(true);
      return true;
    }

  /** Toggle priority through the installed ACC command and repaint on success.
   * Parameters: self - button instance; instanceId - exact clicked instance id.
   * Returns: None.
   */
  _runCodexPriorityClick(instanceId) {
    print(`self=${this}, instanceId=${instanceId}`);
    const acc = GLib.build_filenamev([GLib.get_home_dir(), '.local', 'bin', 'agent-command-center']);
    const value = String(instanceId);
    const operand = readCodexPriority() === value ? 'clear' : value;
    try {
      const proc = Gio.Subprocess.new([acc, 'cx', 'instance', 'priority', operand],
        Gio.SubprocessFlags.STDOUT_SILENCE | Gio.SubprocessFlags.STDERR_SILENCE);
      proc.wait_check_async(null, (source, result) => {
        try {
          source.wait_check_finish(result);
          this.render(this._codexStatus);
        } catch (error) {
          log('warn', `could not update CX priority: ${error}`);
        }
      });
    } catch (error) {
      log('warn', `could not launch Agent Command Center: ${error}`);
    }
    print(null);
  }

  /** Spawn the failover helper for one taskbar click (fire and forget).
   * Parameters: self - button instance; instanceId - clicked CX number or CLI badge;
   *   crossProvider - true for Alt+left-click; on5h - provider exhaustion or native low quota toggle.
   * Returns: None.
   */
  _runCodexFailoverClick(instanceId, crossProvider, on5h) {
    print(`self=${this}, instanceId=${instanceId}, crossProvider=${crossProvider}, on5h=${on5h}`);
    const argv = codexFailoverClickArgv(codexFailoverPollerPath(), instanceId, crossProvider, on5h);
    try {
      // stdout is piped and read asynchronously: the helper releases ACC's
      // registry lock before printing, so the click never blocks a launch.
      const proc = Gio.Subprocess.new(argv,
        Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE);
      proc.communicate_utf8_async(null, null, (source, res) => {
        try {
          const [ok, stdout] = source.communicate_utf8_finish(res);
          if (!ok || source.get_exit_status() !== 0)
            throw new Error(`exit status ${source.get_exit_status()}`);
          // Paint the new targets immediately instead of waiting for the
          // poller's next status.json write.
          applyFailoverRecords(this._codexStatus, JSON.parse(stdout || '[]'));
          this.render(this._codexStatus);
          log('info', `codex failover click '${argv.slice(1).join(' ')}' completed`);
        } catch (error) {
          log('warn', `codex failover click failed: ${error}`);
        }
      });
    } catch (error) {
      log('error', `could not spawn ${argv[0]}: ${error}`);
    }
    print(null);
  }

  /** Rebuild the per-instance Codex tiles and the forecast prefix in the bar.
   *
   * A tile gets the red strike over its name while it is weekly-blocked, and
   * also while its 5h window is inside the failsafe reserve (below 5%
   * remaining with the reset pending, mirroring ACC's low_five_hour) when
   * the instance supports 5h failover (``failover_on_5h``); the strike marks
   * the account as limited, not the tile as unclickable, so a 5h-struck
   * tile keeps its failover arrow.
   *
   * Parameters: self - button instance; snapshot - Codex CLI entry from
   *   status.json; forecast - the codex_reset_forecast entry; nowEpoch -
   *   current epoch seconds; bright - current flash phase.
   * Returns: None.
   */
  _renderCodexTiles(snapshot, forecast, nowEpoch, bright) {
    print(`self=${this}, snapshot=${JSON.stringify(snapshot)}, forecast=${JSON.stringify(forecast)}, nowEpoch=${nowEpoch}, bright=${bright}`);
    const box = this._segments.get('codex');
    box.remove_all_children();
    this._codexTiles.clear();
    const prefix = codexForecastPrefixMarkup(forecast);
    if (prefix) {
      const forecastLabel = new St.Label({
        y_align: Clutter.ActorAlign.CENTER,
        style_class: 'acs-segment',
      });
      forecastLabel.clutter_text.set_markup(prefix);
      box.add_child(forecastLabel);
    }
    const instances = Array.isArray(snapshot?.instances) && snapshot.instances.length
      ? snapshot.instances
      : [snapshot];
    const count = instances.length;
    const priority = readCodexPriority();
    instances.forEach((instance, index) => {
      if (index > 0 || prefix) {
        const sepLabel = new St.Label({
          y_align: Clutter.ActorAlign.CENTER,
          style_class: 'acs-segment',
        });
        sepLabel.clutter_text.set_markup(PANEL_DIVIDER);
        box.add_child(sepLabel);
      }
      const id = String(instance?.id ?? snapshot?.selected ?? 1);
      const blocked = this._blockedCodexAccounts?.has(id) ?? false;
      // The red strike over the name marks a limited account: weekly-blocked,
      // or inside the 5h failsafe reserve on an instance whose consoles fail
      // over on 5h (below 5% remaining with the reset pending, mirroring ACC's
      // low_five_hour; full exhaustion included).
      const struck = blocked ||
        (instance?.failover_on_5h === true && fiveHourFailsafeWindow(instance, nowEpoch) !== null);
      const label = new St.Label({
        y_align: Clutter.ActorAlign.CENTER,
        reactive: !blocked,
        track_hover: !blocked,
        style_class: 'acs-segment acs-tile' + (instance?.stale ? ' acs-stale' : '') +
          (id === priority && !blocked ? ' acs-cx-priority' : ''),
      });
      let markup = codexInstanceTileMarkup(
        instance, snapshot, count, nowEpoch, blocked, this._blockedCodexAccounts, priority
      );
      if (bright && !instance?.error)
        markup = flashCodexInstanceChunk(markup, instance, snapshot, nowEpoch, this._codexTracking);
      label.clutter_text.set_markup(CLUTTER_MARKUP_PREFIX + markup);
      this._codexTiles.set(id, label);
      if (struck) {
        const tile = new St.Widget({
          layout_manager: new Clutter.BinLayout(),
          y_align: Clutter.ActorAlign.CENTER,
        });
        tile.add_child(label);
        const [ink] = label.clutter_text.get_layout().get_pixel_extents();
        tile.add_child(new St.Widget({
          style_class: 'acs-cx-weekly-strike',
          height: ink.height,
          x_expand: true,
          x_align: Clutter.ActorAlign.FILL,
          y_align: Clutter.ActorAlign.CENTER,
        }));
        box.add_child(tile);
      } else if (this._mistralIcon && failoverTagText(instance.failover_target).startsWith('VB')) {
        const tile = this._wrapFailoverLabel(label);
        label._mistralMark.visible = true;
        tile.reactive = true;
        tile.track_hover = true;
        tile.style_class = label.style_class;
        label.style_class = '';
        box.add_child(tile);
      } else {
        box.add_child(label);
      }
    });
    print(null);
  }

  /**
   * Re-render the taskbar segments and the popup menu from a status object.
   *
   * Parameters: self - button instance; status - parsed poller snapshot or null;
   *   restrictions - account reset deadlines, or omitted to reuse the current snapshot.
   * Returns: None.
   */
    render(status, restrictions = null) {
    print(`self=${this}, status=${JSON.stringify(status)}, restrictions=${JSON.stringify(restrictions)}`);
    const now = GLib.get_real_time() / 1000000;
    this._codexWeeklyRestrictions = restrictions ?? this._codexWeeklyRestrictions;
    this._blockedCodexAccounts = new Set(
      Object.entries(this._codexWeeklyRestrictions ?? {})
        .filter(([, reset]) => reset === null || (Number.isFinite(reset) && reset > now))
        .map(([id]) => id));
    status = statusIsCurrent(status, now) ? status : null;
    const codex = verifiedCodexSnapshot(status?.clis?.codex);
    this._codexStatus = status ? {...status, clis: {...status.clis, codex}} : null;
    const maxAge = Math.max(300, Number(status?.poll_interval_seconds || 5) * 3);
    updateCodexWindowTracking(this._codexTracking, codex, now, maxAge);
    this._syncCodexFlash();
    this.menu.removeAll();
    if (!status) {
      // Without a reading no provider has been verified yet.
      for (const label of this._segments.values()) {
        label.visible = false;
        if (label._failoverTile)
          label._failoverTile.visible = false;
        if (label._divider)
          label._divider.visible = false;
      }
      this.menu.addMenuItem(new PopupMenu.PopupMenuItem(
        'Waiting for the agentic-cli-status poller…', { reactive: false }));
      print(null);
      return;
    }
    const codexSnapshot = codex;
    if (codexSnapshot)
      this._appendForecastSection(status.codex_reset_forecast);
    const names = {
      codex: 'Codex',
      claude_code: 'Claude Code',
      grok: 'Grok CLI',
      opencode_go: 'OpenCode Go',
      opencode_free: 'OpenCode Free',
      openrouter: 'OpenRouter',
      cursor: 'Cursor',
      vibe: 'Mistral Vibe',
      antigravity: 'Google Antigravity',
    };
    let hasVisibleSegment = false;
    for (const [cliId, tag, badge] of CLI_TAGS) {
      const snapshot = cliId === 'codex' ? codexSnapshot : status.clis?.[cliId];
      const label = this._segments.get(cliId);
      if (cliId === 'codex' ? !snapshot : !hasVerifiedUsage(snapshot)) {
        label.visible = false;
        if (label._failoverTile)
          label._failoverTile.visible = false;
        if (label._divider)
          label._divider.visible = false;
        continue;
      }
      label.visible = true;
      if (cliId === 'codex') {
        this._renderCodexTiles(snapshot, status.codex_reset_forecast,
          now, Math.floor(Date.now() / 1000) % 2 === 0);
      } else {
        const markup = cliId === 'cursor'
          ? cursorBarMarkup(tag, snapshot)
          : cliId === 'opencode_free'
            ? opencodeFreeBarMarkup(tag, snapshot, now)
            : segmentMarkup(tag, snapshot, now);
        if (label._divider)
          label._divider.visible = hasVisibleSegment;
        const eligible = Boolean(badge && snapshot.enabled === true && snapshot.available === true &&
          snapshot.authenticated !== false && !snapshot.stale && !snapshot.error);
        label._failoverTag = badge;
        label.reactive = eligible;
        label.track_hover = eligible;
        const tile = label._failoverTile ?? label;
        tile.visible = true;
        tile.reactive = eligible;
        tile.track_hover = eligible;
        tile.style_class = 'acs-segment' + (eligible ? ' acs-tile' : '') +
          (snapshot.stale ? ' acs-stale' : '');
        const target = badge && snapshot.failover_target;
        const arrow = target ? failoverTargetMarkup(target, badge) : '';
        if (label._mistralMark) {
          label.style_class = '';
          label._mistralMark.visible = !badge.startsWith('VB') && failoverTagText(target).startsWith('VB');
        }
        label.clutter_text.set_markup(CLUTTER_MARKUP_PREFIX + markup + arrow);
      }
      hasVisibleSegment = true;
      if (cliId === 'codex' && Array.isArray(snapshot.instances) &&
          snapshot.instances.length > 0) {
        const priority = typeof readCodexPriority === 'function' ? readCodexPriority() : '';
        for (const instance of snapshot.instances) {
          if (this._blockedCodexAccounts.has(String(instance.id)))
            continue;
          if (!this.menu.isEmpty())
            this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
          const targetId = String(instance.failover_target ?? '').replace(/^CX/, '');
          const resolved = typeof resolveCodexFailoverTarget === 'function'
            ? resolveCodexFailoverTarget(instance, snapshot, this._blockedCodexAccounts, priority, now)
            : {target: instance?.failover_target ?? null, struckTarget: null, redirect: null};
          const effectiveTarget = this._blockedCodexAccounts.has(targetId)
            ? null
            : (resolved.struckTarget ? resolved.redirect : instance.failover_target);
          const choice = effectiveTarget !== instance.failover_target
            ? {...instance, failover_target: effectiveTarget} : instance;
          this._appendMenuSection(codexInstanceTitle(choice), choice, `CX${choice?.id ?? snapshot.selected ?? 1}`);
        }
        continue;
      }
      if (cliId === 'codex' && this._blockedCodexAccounts.has(String(snapshot.selected ?? 1)))
        continue;
      if (!this.menu.isEmpty())
        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
      const target = badge && snapshot.failover_target ? failoverTagText(snapshot.failover_target) : '';
      this._appendMenuSection(target ? `${names[cliId]} → ${target}` : names[cliId], snapshot, badge || '');
    }
    print(null);
  }

  /** Maintain the animation timer while a known inactive window is visible.
   * Parameters: self - button instance.
   * Returns: None.
   */
    _syncCodexFlash() {
    print(`self=${this}`);
    const idle = this._codexStatus?.clis?.codex
      ? [...this._codexTracking.values()].filter(row => row.idle)
      : [];
    const active = idle.length > 0;
    if (active) {
      const status = this._codexStatus;
      const maxAge = Math.max(300, Number(status.poll_interval_seconds || 5) * 3);
      this._codexFlashUntil = Math.min(...idle.map(row => row.latest + maxAge));
    }
    if (!active && this._codexFlashId) {
      GLib.source_remove(this._codexFlashId);
      this._codexFlashId = 0;
    } else if (active && !this._codexFlashId) {
      this._codexFlashId = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 1, () => {
        const fresh = GLib.get_real_time() / 1000000 <= this._codexFlashUntil;
        const bright = fresh && Math.floor(Date.now() / 1000) % 2 === 0;
        const status = this._codexStatus;
        if (status?.clis?.codex)
          this._renderCodexTiles(status.clis.codex, status.codex_reset_forecast,
            GLib.get_real_time() / 1000000, bright);
        if (!fresh) {
          this._codexFlashId = 0;
          return GLib.SOURCE_REMOVE;
        }
        return GLib.SOURCE_CONTINUE;
      });
    }
    print(null);
  }

  /** Stop the animation before removing the button.
   * Parameters: self - button instance.
   * Returns: None.
   */
    stopCodexFlash() {
    print(`self=${this}`);
    if (this._codexFlashId) {
      GLib.source_remove(this._codexFlashId);
      this._codexFlashId = 0;
    }
    print(null);
  }

  /**
   * Append the reset consensus and every named source at the top of the menu.
   *
   * @param {?object} forecast - The `codex_reset_forecast` status entry.
   * @returns {void}
   */
  _appendForecastSection(forecast) {
    const entries = codexResetForecastMenuEntries(forecast);
    for (const entry of entries) {
      if (entry.kind === 'heading') {
        const item = new PopupMenu.PopupMenuItem('', { reactive: false });
        item.label.clutter_text.set_markup(forecastMenuMarkup(entry.text));
        this.menu.addMenuItem(item);
        continue;
      }
      const hasUrl = typeof entry.url === 'string' &&
        entry.url.startsWith('https://');
      const item = new PopupMenu.PopupMenuItem('', {
        reactive: hasUrl,
        can_focus: hasUrl,
      });
      item.label.clutter_text.set_markup(
        forecastMenuMarkup(`↗ ${entry.text}`));
      item.label.add_style_class_name('acs-forecast-site-label');
      item.label.clutter_text.set_ellipsize(Pango.EllipsizeMode.END);
      item.connect('activate', () => {
        this.menu.close();
        openExternalUrl(entry.url, entry.name);
      });
      this.menu.addMenuItem(item);
    }
  }

  /**
   * Append one CLI's detail lines to the popup menu.
   *
   * Parameters: self - button; name - CLI title; snapshot - usage data for this CLI or account;
   *   source - source badge (e.g. `CX2`, `AG1`) whose 5h failover state the heading shows.
   * Returns: None.
   */
  _appendMenuSection(name, snapshot, source = '') {
    print(`self=${this}, name=${name}, snapshot=${JSON.stringify(snapshot)}, source=${source}`);
    // A carried plan can belong to the subscription state from before an
    // endpoint error; do not present it as current while the reading is
    // unknown.
    this.menu.addMenuItem(new PopupMenu.PopupMenuItem(
      cliSectionHeading(name, snapshot, source), { reactive: false }));
    if (snapshot.error) {
      this.menu.addMenuItem(new PopupMenu.PopupMenuItem(
        `   ⚠ ${snapshot.error}`, { reactive: false }));
      print(null);
      return;
    }
    const nowEpoch = GLib.get_real_time() / 1000000;
    const creditLine = creditDetailText(snapshot.credits);
    if (creditLine) {
      const item = new PopupMenu.PopupMenuItem('', { reactive: false });
      const color = creditBlocked(snapshot.credits) ? EMPTY_COLOR : NEUTRAL_COLOR;
      item.label.clutter_text.set_markup(
        `   <span foreground="${color}">` +
        `${GLib.markup_escape_text(creditLine, -1)}</span>`);
      this.menu.addMenuItem(item);
    }
    for (const window of snapshot.windows ?? []) {
      const left = percentLeft(window, nowEpoch);
      // A window that has already rolled over reads as full; its old reset
      // time is history, so don't dangle it as if still upcoming.
      const monthLike = window.label === 'month' ||
        window.label === 'cursor_models' || window.label === 'other_models';
      const reset = resetPassed(window, nowEpoch)
        ? '' : resetsText(window.resets_at, monthLike ? 'month' : window.label);
      const title = name === 'Cursor'
        ? cursorWindowLabel(window.label)
        : codexWindowTitle(window);
      // Estimated windows (OpenCode free tier) mark the remaining percent
      // with "~" in the menu exactly as on the compact segment.
      const estimateMark = window.estimated === true ? '~' : '';
      const item = new PopupMenu.PopupMenuItem('', { reactive: false });
      item.label.clutter_text.set_markup(
        `   ${GLib.markup_escape_text(title, -1)}: ` +
        `<span foreground="${percentColor(left)}">${estimateMark}${left}% left</span>` +
        GLib.markup_escape_text(reset, -1));
      this.menu.addMenuItem(item);
    }
    // Closer stats for windows that declare their kind: the OpenCode free
    // tier is a 24h daily window, while the 5h rolling window belongs to the
    // paid OpenCode Go plan — the menu says which one applies.
    if (typeof snapshot.window_kind === 'string' && snapshot.window_kind) {
      const item = new PopupMenu.PopupMenuItem('', { reactive: false });
      item.label.clutter_text.set_markup(
        `   ${GLib.markup_escape_text(`window: ${snapshot.window_kind}`, -1)}`);
      this.menu.addMenuItem(item);
    }
    for (const line of Array.isArray(snapshot.detail_lines) ? snapshot.detail_lines : []) {
      if (typeof line !== 'string' || !line)
        continue;
      const item = new PopupMenu.PopupMenuItem('', { reactive: false });
      item.label.clutter_text.set_markup(`   ${GLib.markup_escape_text(line, -1)}`);
      this.menu.addMenuItem(item);
    }
    if (name === 'Cursor') {
      for (const line of cursorExtraDetailTexts(snapshot)) {
        this.menu.addMenuItem(new PopupMenu.PopupMenuItem(
          `   ${line}`, { reactive: false }));
      }
    }
    print(null);
  }
});

export default class AgenticCliStatusExtension extends Extension {
  enable() {
    log('info', 'enabling');
    const mistralIcon = new Gio.FileIcon({file: this.dir.get_child('mistral.svg')});
    this._button = new AgenticCliStatusButton(mistralIcon);
    Main.panel.addToStatusArea('agentic-cli-status', this._button);
    // Click routing listens at stage capture level: it fires before the
    // button's own event handler, so right-click opens the details menu and
    // left-click failover cycles never trigger the native left-click menu.
    this._stageClickSignal = global.stage.connect('captured-event', (_stage, event) => {
      if (this._button?.handlePanelClick(event))
        return Clutter.EVENT_STOP;
      return Clutter.EVENT_PROPAGATE;
    });
    this._statusFile = Gio.File.new_for_path(statusFilePath());
    try {
      this._monitor = this._statusFile.monitor_file(Gio.FileMonitorFlags.NONE, null);
      this._monitorId = this._monitor.connect('changed', () => this._refresh());
    } catch (error) {
      log('warn', `file monitor unavailable, timer only: ${error}`);
      this._monitor = null;
    }
    this._timerId = null;
    this._timerSeconds = 0;
    this._refresh();
  }

  /** Disable the extension and release its resources.
   * Parameters: self - extension instance.
   * Returns: None.
   */
  disable() {
    print(`self=${this}`);
    log('info', 'disabling');
    this._button?.stopCodexFlash();
    if (this._stageClickSignal) {
      global.stage.disconnect(this._stageClickSignal);
      this._stageClickSignal = 0;
    }
    if (this._timerId) {
      GLib.source_remove(this._timerId);
      this._timerId = null;
    }
    if (this._monitor) {
      this._monitor.disconnect(this._monitorId);
      this._monitor.cancel();
      this._monitor = null;
    }
    this._statusFile = null;
    this._button?.destroy();
    this._button = null;
    print(null);
  }

  /**
   * Read status.json, re-render the indicator, and re-arm the fallback
   * timer at the poller's configured rate (best-effort).
   *
   * Parameters: self - extension instance.
   * Returns: None.
   */
  _refresh() {
    print(`self=${this}`);
    let status = null;
    try {
      const [ok, bytes] = this._statusFile.load_contents(null);
      if (ok)
        status = JSON.parse(new TextDecoder().decode(bytes));
    } catch (error) {
      log('debug', `status file unreadable: ${error}`);
    }
    try {
      this._button.render(status, readCodexWeeklyRestrictions());
    } catch (error) {
      log('error', `render failed: ${error}`);
    }
    this._scheduleRefresh(status);
    print(null);
  }

  /** Refresh on the configured interval or when a weekly restriction expires.
   *
   * Parameters: self - extension instance; status - current poller snapshot or null.
   * Returns: None.
   */
  _scheduleRefresh(status) {
    print(`self=${this}, status=${JSON.stringify(status)}`);
    const configured = Number(status?.poll_interval_seconds);
    const seconds = Number.isFinite(configured)
      ? Math.min(MAX_REFRESH_SECONDS,
        Math.max(MIN_REFRESH_SECONDS, Math.round(configured)))
      : DEFAULT_REFRESH_SECONDS;
    if (seconds !== this._timerSeconds) {
      log('info', `fallback refresh timer set to ${seconds}s`);
      this._timerSeconds = seconds;
    }
    let delay = seconds * 1000;
    const now = GLib.get_real_time() / 1000000;
    for (const reset of Object.values(this._button?._codexWeeklyRestrictions ?? {})) {
      if (Number.isFinite(reset) && reset > now)
        delay = Math.min(delay, Math.ceil((reset - now) * 1000));
    }
    if (this._timerId)
      GLib.source_remove(this._timerId);
    this._timerId = GLib.timeout_add(
      GLib.PRIORITY_DEFAULT, delay, () => {
        this._timerId = null;
        this._refresh();
        return GLib.SOURCE_REMOVE;
      });
    print(null);
  }
}
