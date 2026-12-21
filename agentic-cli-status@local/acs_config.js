/* acs_config.js - Logging plus status/config file IO: status.json path, weekly restrictions, priority, poller config and per-CLI enablement.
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
import {ACTIVE_LOG_LEVEL, ACTIVE_SESSION_MAX_AGE_SECONDS, LOG_LEVELS, LOG_PREFIX} from './acs_constants.js';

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
 * Read the agent sessions currently running, as published by Agent Command Center.
 *
 * A row counts as active only while the tracker's snapshot is fresh (same
 * freshness window the poller's forecast uses) and the row is a live RUNNING
 * turn. Codex rows key on their account instance; every other kind keys on
 * the kind itself.
 *
 * Parameters: nowEpoch - current epoch seconds, injectable for tests.
 * Returns: set of active keys — `codex:<instance id>` for Codex rows, otherwise the session kind.
 */
function readActiveAgentSessions(nowEpoch = GLib.get_real_time() / 1000000) {
  printerr(`nowEpoch=${nowEpoch}`);
  let result = new Set();
  try {
    const root = GLib.getenv('ACC_TRACKER_STATE_DIR')?.trim() ||
      GLib.getenv('ACC_STATE_DIR')?.trim() ||
      GLib.getenv('CODEX_AGENT_TRACKER_STATE_DIR')?.trim() ||
      GLib.build_filenamev([GLib.get_home_dir(), '.local', 'state', 'codex-agent-tracker']);
    const path = GLib.build_filenamev([root, 'agent_status_snapshot.json']);
    const [ok, bytes] = Gio.File.new_for_path(path).load_contents(null);
    const payload = ok ? JSON.parse(new TextDecoder().decode(bytes)) : null;
    const updated = Date.parse(String(payload?.updated_at || ''));
    const updatedSeconds = updated / 1000;
    if (Number.isFinite(updated) &&
        nowEpoch < updatedSeconds + ACTIVE_SESSION_MAX_AGE_SECONDS &&
        updatedSeconds <= nowEpoch + 5) {
      for (const row of payload?.entries || []) {
        if (row?.phase !== 'RUNNING' || row?.run_active !== true)
          continue;
        const kind = String(row?.kind || '');
        if (kind === 'codex') {
          const id = Number(row?.codex_instance);
          if (Number.isSafeInteger(id) && id > 0)
            result.add(`codex:${id}`);
        } else if (kind) {
          result.add(kind);
        }
      }
    }
  } catch (_error) {
    // An Agent Command Center installation is optional.
  }
  printerr(JSON.stringify([...result]));
  return result;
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



export {log, statusFilePath, readCodexWeeklyRestrictions, readCodexPriority, readActiveAgentSessions, configFilePath, readPollerConfig, cliEnabledFromConfig};
