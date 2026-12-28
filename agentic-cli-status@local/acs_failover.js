/* acs_failover.js - Codex failover routing markup, reset-forecast markup and menu section headings.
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
import {log} from './acs_config.js';
import {CLI_TAGS, CLUTTER_MARKUP_PREFIX, CODEX_FAILOVER_SUBCOMMAND, NEUTRAL_COLOR, POLLER_BIN} from './acs_constants.js';
import {codexBarMarkup, codexLunaReserveWindow, fiveHourExhaustedWindow, fiveHourFailsafeWindow, instanceTagColor, lunaReserveMarkup, percentColor, percentLeft, resetClock, resetDate, segmentMarkup} from './acs_format.js';
import {print} from './acs_trace.js';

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
  const rawTarget = instance?.failover_target ?? null;
  const tag = failoverTagText(rawTarget);
  if (!tag || !tag.startsWith('CX'))
    return {target: rawTarget, struckTarget: null, redirect: null};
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
  if (!target5hLimited)
    return {target: rawTarget, struckTarget: null, redirect: null};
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
  return {target: redirect, struckTarget: rawTarget, redirect};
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
  return reserveMarkup
    ? `${base}${failover}<span foreground="${NEUTRAL_COLOR}">·</span>${reserveMarkup}`
    : `${base}${failover}`;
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
 * Mark verified inactive full Codex windows in the existing markup.
 * Parameters: forecast - reset forecast; tag - CLI label; snapshot - account data; nowEpoch - current epoch seconds; tracking - observed timer states; bright - whether to show the idle marker.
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
 * Apply a steady unused-window marker to one instance's tile markup.
 *
 * Parameters: chunk - tile markup; instance - account reading; snapshot - Codex
 * readings; nowEpoch - current seconds; tracking - observed timer states.
 * Returns: markup with verified idle full windows underlined.
 */
function flashCodexInstanceChunk(chunk, instance, snapshot, nowEpoch, tracking) {
  print(`chunk=${chunk}, instance=<account>, snapshot=<quotas>, nowEpoch=${nowEpoch}, tracking=<timers>`);
  const id = instance.id ?? snapshot.selected ?? 1;
  const windows = (instance.windows ?? []).filter(window => window?.label !== 'luna_reserve');
  const weekly = windows.find(window => window.label === 'week');
  if (weekly && percentLeft(weekly, nowEpoch) === 0) {
    print(chunk);
    return chunk;
  }
  const full = windows.filter(window => percentLeft(window, nowEpoch) === 100);
  let position = 0;
  const needle = `<span foreground="${percentColor(100)}">100</span>`;
  const result = chunk.replaceAll(needle, match => {
    const window = full[position++];
    const key = `${id}:${instance.home ?? ''}:${window?.label}`;
    return window?.used_percent === 0 && tracking.get(key)?.idle
      ? `<u>${match}</u>` : match;
  });
  print(result);
  return result;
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
 * Format an epoch reset time and optional AFK-style countdown for the details menu.
 * Parameters: epoch - reset Unix time; label - window label; nowEpoch - optional current Unix time.
 * Returns: localized reset suffix with countdown when nowEpoch is before epoch, or empty string.
 */
function resetsText(epoch, label, nowEpoch) {
  print(`epoch=${epoch}, label=${label}, nowEpoch=${nowEpoch}`);
  let result = '';
  if (epoch) {
    const reset = label === 'month' ? resetDate(epoch) : resetClock(epoch);
    const remaining = Number.isFinite(nowEpoch) ? Number(epoch) - nowEpoch : NaN;
    if (remaining > 0) {
      const hours = Math.floor(remaining / 3600);
      let countdown;
      if (hours >= 36) {
        countdown = `${Math.floor(hours / 24)}d${hours % 24}h`;
      } else if (hours >= 1) {
        countdown = `${hours}h${Math.floor((remaining % 3600) / 60)}m`;
      } else {
        const total = Math.min(3599, Math.ceil(remaining));
        countdown = `${String(Math.floor(total / 60)).padStart(2, '0')}:${String(total % 60).padStart(2, '0')}`;
      }
      result = ` — ${countdown} · resets ${reset}`;
    } else {
      result = ` — resets ${reset}`;
    }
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



export {failoverTagText, FAILOVER_PROVIDER_COLORS, failoverTargetMarkup, resolveCodexFailoverTarget, failover5hMenuSuffix, codexInstanceTileMarkup, codexInstanceIdAtX, codexFailoverClickArgv, applyFailoverRecords, codexFailoverPollerPath, forecastPercentMarkup, forecastMenuMarkup, codexForecastPrefixMarkup, codexBarWithForecastMarkup, flashingCodexBarMarkup, flashCodexInstanceChunk, formatForecastPercent, formatForecastVolume, formatPolymarketDate, codexResetForecastMenuEntries, openExternalUrl, codexInstanceTitle, resetsText, resetAvailabilityText, cliSectionHeading};
