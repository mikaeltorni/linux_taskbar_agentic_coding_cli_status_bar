/* acs_format.js - Pure markup/formatting owners: percent colors, reset clocks, credit text and per-CLI segment markup.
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
import {EMPTY_COLOR, GRADIENT_FULL_RGB, GRADIENT_LOW_RGB, GRADIENT_MID_RGB, INSTANCE_TAG_FIRST_RGB, INSTANCE_TAG_LAST_RGB, NEUTRAL_COLOR} from './acs_constants.js';
import {codexInstanceTileMarkup} from './acs_failover.js';
import {print} from './acs_trace.js';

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
/** Window groups whose weekly window is exhausted (they collapse to a reset clock).
 * Parameters: windows - segment windows; nowEpoch - current epoch seconds.
 * Returns: set of group prefixes to collapse.
 */
function exhaustedWindowGroups(windows, nowEpoch) {
  return new Set(
    windows
      .filter(w => {
        const group = windowGroupPrefix(w.label);
        return group !== '' && w.label === `${group} week` &&
          percentLeft(w, nowEpoch) === 0;
      })
      .map(w => windowGroupPrefix(w.label)),
  );
}

/** Markup for one window inside a segment: estimated/normal percent, or its
 * red reset clock/countdown when exhausted.
 * Parameters: window - one window entry; left - remaining percent; weekly -
 * the weekly window; shortTerm - the exhausted 5h window or null;
 * fiveHourExhausted - whether the 5h window is exhausted; nowEpoch - current
 * epoch seconds.
 * Returns: markup span for the window.
 */
function segmentWindowPart(window, left, weekly, shortTerm, fiveHourExhausted, nowEpoch) {
  // Estimated windows (OpenCode free tier) carry a "~" prefix on the
  // remaining percent: the reading is derived from local session data,
  // not reported by the provider.
  const estimateMark = window.estimated === true ? '~' : '';
  if (window === shortTerm && fiveHourExhausted) {
    return `<span foreground="${EMPTY_COLOR}">` +
      `${estimateMark}${resetCountdown(window.resets_at, nowEpoch)}</span>`;
  }
  if (window !== weekly && left === 0) {
    const reset = window.label === 'month'
      ? resetDate(window.resets_at)
      : resetClock(window.resets_at);
    return `<span foreground="${EMPTY_COLOR}">` +
      `${estimateMark}${reset}</span>`;
  }
  return `<span foreground="${percentColor(left)}">${estimateMark}${left}</span>`;
}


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
  const exhaustedGroups = exhaustedWindowGroups(windows, nowEpoch);
  const separator = fiveHourExhausted ? '-' : '·';
  const parts = windows
    .filter(w => {
      const group = windowGroupPrefix(w.label);
      return group === '' || !exhaustedGroups.has(group) ||
        w.label === `${group} week`;
    })
    .map(w => segmentWindowPart(w, percentLeft(w, nowEpoch), weekly, shortTerm,
      fiveHourExhausted, nowEpoch))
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
 * exhausted, the red reset countdown takes over exactly like other CLIs,
 * still prefixed with `~` because the reading is estimated (`~1h02m`).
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
      `<span foreground="${EMPTY_COLOR}">${estimateMark}${resetCountdown(first.resets_at, nowEpoch)}</span>`;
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


/** Determine whether an enabled provider is waiting for the user to sign in.
 * Parameters: snapshot - provider status from the poller.
 * Returns: true when the poller reported a missing or expired sign-in.
 */
function needsSignIn(snapshot) {
  print(`snapshot=${JSON.stringify(snapshot)}`);
  const result = snapshot?.enabled === true && snapshot.authenticated === false;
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
/**
 * Collect one tracking candidate per 5h/week window of every Codex instance.
 * Parameters: snapshot - codex CLI entry from status.json.
 * Returns: candidate descriptors with key, window, observed, source,
 * authoritative, matchingHome and paneInvalid flags.
 */
function codexWindowCandidates(snapshot) {
  const instances = snapshot?.instances?.length ? snapshot.instances : [snapshot];
  const candidates = [];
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
      candidates.push({
        key: `${identity}:${window.label}`,
        window,
        observed,
        source: authoritative ? 'codex_metadata' : (instance.source ?? null),
        authoritative,
        matchingHome,
        paneInvalid: !authoritative && Boolean(instance.error || instance.stale),
      });
    }
  }
  return candidates;
}

/**
 * Apply one candidate window to the tracking map, honoring prior observations.
 * Parameters: tracking - live tracking map; candidate - one candidate from
 * codexWindowCandidates; enabled - whether the CLI is enabled;
 * nowEpoch - current epoch seconds; maxAge - staleness bound in seconds.
 * Returns: undefined; mutates tracking.
 */
function applyCodexWindowCandidate(tracking, candidate, enabled, nowEpoch, maxAge) {
  const {key, window} = candidate;
  const prior = tracking.get(key);
  const reset = Number(window.resets_at);
  // A late writer can publish an old snapshot after a newer one.
  if (enabled !== false && candidate.matchingHome && prior?.source === candidate.source &&
      Number.isFinite(candidate.observed) && prior.latest <= nowEpoch + 30 &&
      candidate.observed < prior.latest)
    return;
  if (enabled === false || !candidate.matchingHome || candidate.paneInvalid ||
      !Number.isFinite(candidate.observed) || candidate.observed <= 0 ||
      candidate.observed > nowEpoch + 30 || nowEpoch - candidate.observed > maxAge) {
    tracking.delete(key);
    return;
  }
  // A transient pane-only snapshot must not discard fresher metadata.
  // Fresh positive usage still immediately cancels an idle warning.
  if (!candidate.authoritative && prior?.source === 'codex_metadata' &&
      prior.latest <= nowEpoch + 30 && nowEpoch - prior.latest <= maxAge) {
    if (candidate.observed > prior.latest && window.used_percent > 0)
      prior.idle = false;
    return;
  }
  if (candidate.authoritative && window.used_percent === 0 && window.resets_at === null) {
    tracking.set(key, {observed: candidate.observed, latest: candidate.observed, reset: null, source: candidate.source, idle: true});
    return;
  }
  if (!Number.isFinite(reset) || reset <= 0 ||
      typeof window.used_percent !== 'number' || !Number.isFinite(window.used_percent) ||
      window.used_percent < 0 || window.used_percent > 100) {
    tracking.delete(key);
    return;
  }
  if (!prior || prior.source !== candidate.source || prior.reset === null ||
      prior.latest > nowEpoch + 30 || nowEpoch - prior.latest > maxAge ||
      window.used_percent > 0 || (prior.idle && candidate.observed > prior.latest &&
        reset - prior.latestReset < Math.max(1, candidate.observed - prior.latest - 65))) {
    tracking.set(key, {observed: candidate.observed, latest: candidate.observed, reset, latestReset: reset, source: candidate.source, idle: false});
  } else if (candidate.observed - prior.observed >= (candidate.authoritative ? 45 : 180)) {
    const elapsed = candidate.observed - prior.observed;
    const delta = reset - prior.reset;
    // Metadata timestamps have second precision. Pane clocks are rounded
    // to minutes and need a longer observation to distinguish drift.
    const idle = candidate.authoritative
      ? delta >= 30 && Math.abs(delta - elapsed) <= 20
      : delta >= 120 && Math.abs(delta - elapsed) <= 65;
    tracking.set(key, {observed: candidate.observed, latest: candidate.observed, reset, latestReset: reset, source: candidate.source, idle});
  } else if (candidate.observed > prior.latest) {
    prior.latest = candidate.observed;
    prior.latestReset = reset;
  }
}

/** Drop tracking keys that were not seen and have gone stale.
 * Parameters: tracking - live tracking map; seen - keys seen this round;
 * nowEpoch - current epoch seconds; maxAge - staleness bound in seconds.
 * Returns: undefined; mutates tracking.
 */
function pruneCodexTracking(tracking, seen, nowEpoch, maxAge) {
  for (const key of tracking.keys()) {
    if (!seen.has(key) && nowEpoch - (tracking.get(key)?.latest ?? 0) > maxAge)
      tracking.delete(key);
  }
}

function updateCodexWindowTracking(tracking, snapshot, nowEpoch, maxAge = 300) {
  print(`tracking=${JSON.stringify([...tracking])}, snapshot=${JSON.stringify(snapshot)}, nowEpoch=${nowEpoch}, maxAge=${maxAge}`);
  const candidates = codexWindowCandidates(snapshot);
  const seen = new Set();
  for (const candidate of candidates) {
    seen.add(candidate.key);
    applyCodexWindowCandidate(tracking, candidate, snapshot?.enabled, nowEpoch, maxAge);
  }
  pruneCodexTracking(tracking, seen, nowEpoch, maxAge);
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



export {exhaustedWindowGroups, segmentWindowPart, codexWindowCandidates, applyCodexWindowCandidate, pruneCodexTracking, resetPassed, percentLeft, fiveHourExhaustedWindow, fiveHourFailsafeWindow, percentColor, instanceTagColor, resetClock, resetDate, resetCountdown, creditBlocked, zeroBalance, creditDetailText, windowGroupPrefix, segmentMarkup, opencodeFreeBarMarkup, lunaReserveWindow, codexLunaReserveWindow, lunaReserveMarkup, codexWindowTitle, isOnDemandField, cursorExtraDetailTexts, cursorWindowLabel, cursorBarMarkup, statusIsCurrent, hasVerifiedUsage, needsSignIn, verifiedCodexSnapshot, updateCodexWindowTracking, codexBarMarkup};
