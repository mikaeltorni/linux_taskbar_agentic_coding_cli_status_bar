/* acs_button.js - AgenticCliStatusButton GObject class: panel tiles, click routing, codex flash and segment rendering.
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
import {log, readActiveAgentSessions, readCodexPriority} from './acs_config.js';
import {CLI_TAGS, CLUTTER_MARKUP_PREFIX, CONTROL_MASK, EMPTY_COLOR, MOD1_MASK, NEUTRAL_COLOR, PANEL_DIVIDER, SESSION_FLASH_PERIOD_MS, SESSION_FLASH_TICK_MS, SESSION_FLASH_WHITE_MIX, SHIFT_MASK, SUPER_MASK} from './acs_constants.js';
import {applyFailoverRecords, cliSectionHeading, codexFailoverClickArgv, codexFailoverPollerPath, codexForecastPrefixMarkup, codexInstanceIdAtX, codexInstanceTileMarkup, codexInstanceTitle, codexResetForecastMenuEntries, failoverTagText, failoverTargetMarkup, flashCodexInstanceChunk, forecastMenuMarkup, openExternalUrl, resetsText, resolveCodexFailoverTarget} from './acs_failover.js';
import {codexWindowTitle, creditBlocked, creditDetailText, cursorBarMarkup, cursorExtraDetailTexts, cursorWindowLabel, fiveHourFailsafeWindow, hasVerifiedUsage, needsSignIn, opencodeFreeBarMarkup, percentColor, percentLeft, resetPassed, segmentMarkup, statusIsCurrent, updateCodexWindowTracking, verifiedCodexSnapshot} from './acs_format.js';
import {print} from './acs_trace.js';

/** Compute the Codex account ids blocked by an active weekly restriction.
 * Parameters: restrictions - weekly reset map by account id; now - current epoch seconds.
 * Returns: set of blocked account id strings.
 */
function blockedCodexAccountSet(restrictions, now) {
  return new Set(
    Object.entries(restrictions ?? {})
      .filter(([, reset]) => reset === null || (Number.isFinite(reset) && reset > now))
      .map(([id]) => id));
}

/** Map a bar CLI id (plus Codex account) to its tracker session-kind key.
 * Parameters: cliId - status.json CLI id; instanceId - Codex account id or null.
 * Returns: the activity key used by readActiveAgentSessions (`codex:<id>` or the kind).
 */
function cliActivityKey(cliId, instanceId = null) {
  print(`cliId=${cliId}, instanceId=${instanceId}`);
  if (cliId === 'codex') {
    const result = `codex:${instanceId ?? ''}`;
    print(result);
    return result;
  }
  const kinds = {
    claude_code: 'claude',
    grok: 'grok',
    opencode_go: 'opencode',
    opencode_free: 'opencode',
    openrouter: 'openrouter',
    cursor: 'cursor',
    vibe: 'vibe',
    antigravity: 'antigravity',
  };
  const result = kinds[cliId] || cliId;
  print(result);
  return result;
}

/** Store a tile's base markup and paint it; the session flash recolors from the stored base.
 * Parameters: label - tile text actor; markup - Pango markup without the clutter prefix.
 * Returns: undefined.
 */
function setTileMarkup(label, markup) {
  print(`label=${label}, markup=${markup}`);
  label._acsBaseMarkup = markup;
  label._acsFlashMix = 0;
  label.clutter_text.set_markup(CLUTTER_MARKUP_PREFIX + markup);
  print(undefined);
}

/** Smooth 0→peak→0 white-mix for the session flash at a moment in time.
 * Parameters: nowMs - epoch milliseconds; periodMs - full cosine cycle length.
 * Returns: mix in [0, SESSION_FLASH_WHITE_MIX], cosine-shaped so the flash fades in and out.
 */
function sessionFlashMix(nowMs, periodMs = SESSION_FLASH_PERIOD_MS) {
  print(`nowMs=${nowMs}, periodMs=${periodMs}`);
  const wave = (1 - Math.cos(2 * Math.PI * (nowMs % periodMs) / periodMs)) / 2;
  const result = SESSION_FLASH_WHITE_MIX * wave;
  print(result);
  return result;
}

/** Lighten every span of a tile's markup toward white, keeping each span's hue.
 * Parameters: markup - stored base Pango markup; mix - blend toward 255 in [0, 1].
 * Returns: markup whose every foreground channel is blended by mix toward 255.
 */
function lightenFlashMarkup(markup, mix) {
  print(`markup=${markup}, mix=${mix}`);
  const result = String(markup).replace(
    /foreground="#([0-9a-fA-F]{6})"/g, (_match, hex) => {
      const blended = [0, 2, 4].map(offset => {
        const channel = parseInt(hex.slice(offset, offset + 2), 16);
        return Math.round(channel + (255 - channel) * mix)
          .toString(16).padStart(2, '0');
      });
      return `foreground="#${blended.join('')}"`;
    });
  print(result);
  return result;
}

/** Hide every segment tile and divider while no reading is verified yet.
 * Parameters: button - status button instance.
 * Returns: undefined.
 */
function hideAllSegments(button) {
  for (const label of button._segments.values()) {
    label.visible = false;
    if (label._failoverTile)
      label._failoverTile.visible = false;
    if (label._divider)
      label._divider.visible = false;
  }
}

/** Render one non-Codex CLI segment tile with its failover arrow.
 * Parameters: button - status button instance; cliId - CLI id; tag - panel tag;
 * badge - failover badge or empty; snapshot - CLI entry; hasVisibleSegment -
 * whether an earlier segment is already visible; now - current epoch seconds.
 * Returns: undefined.
 */
function renderNonCodexSegment(button, cliId, tag, badge, snapshot, hasVisibleSegment, now) {
  const label = button._segments.get(cliId);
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
  setTileMarkup(label, markup + arrow);
}

/** Append one menu section per Codex instance, skipping blocked accounts.
 * Parameters: button - status button instance; snapshot - codex snapshot with
 * instances; blocked - blocked account id set; priority - priority id string;
 * now - current epoch seconds.
 * Returns: undefined.
 */
function appendCodexInstanceMenuSections(button, snapshot, blocked, priority, now) {
  for (const instance of snapshot.instances) {
    if (blocked.has(String(instance.id)))
      continue;
    if (!button.menu.isEmpty())
      button.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
    const targetId = String(instance.failover_target ?? '').replace(/^CX/, '');
    const resolved = typeof resolveCodexFailoverTarget === 'function'
      ? resolveCodexFailoverTarget(instance, snapshot, blocked, priority, now)
      : {target: instance?.failover_target ?? null, struckTarget: null, redirect: null};
    const effectiveTarget = blocked.has(targetId)
      ? null
      : (resolved.struckTarget ? resolved.redirect : instance.failover_target);
    const choice = effectiveTarget !== instance.failover_target
      ? {...instance, failover_target: effectiveTarget} : instance;
    button._appendMenuSection(codexInstanceTitle(choice), choice, `CX${choice?.id ?? snapshot.selected ?? 1}`);
  }
}

/** Menu section title for one non-Codex CLI, with its failover target if any.
 * Parameters: names - display name map; cliId - CLI id; snapshot - CLI entry;
 * badge - failover badge or empty.
 * Returns: the section title string.
 */
function cliMenuTitle(names, cliId, snapshot, badge) {
  const target = badge && snapshot.failover_target ? failoverTagText(snapshot.failover_target) : '';
  return target ? `${names[cliId]} → ${target}` : names[cliId];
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
    this._activeSessions = new Set();
    this._sessionFlashId = 0;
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
   * remaining with the reset pending, mirroring ACC's low_five_hour) regardless
   * of whether 5h failover is enabled on that instance; the strike marks
   * the account as limited, not the tile as unclickable, so a 5h-struck
   * tile keeps its failover arrow.
   *
   * Parameters: self - button instance; snapshot - Codex CLI entry from
   *   status.json; forecast - the codex_reset_forecast entry; nowEpoch -
   *   current epoch seconds; bright - current flash phase.
   * Returns: None.
   */
  _renderCodexTiles(snapshot, forecast, nowEpoch, bright) {
    print(`self=${this}, snapshot=<quotas>, forecast=${JSON.stringify(forecast)}, nowEpoch=${nowEpoch}, bright=${bright}`);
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
      // or inside the 5h failsafe reserve (below 5% remaining with the reset
      // pending, mirroring ACC's low_five_hour; full exhaustion included).
      const struck = blocked ||
        (typeof fiveHourFailsafeWindow === 'function' && fiveHourFailsafeWindow(instance, nowEpoch) !== null);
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
      setTileMarkup(label, markup);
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
    print(`self=${this}, status=${status ? "<quotas>" : null}, restrictions=${JSON.stringify(restrictions)}`);
    const now = GLib.get_real_time() / 1000000;
    this._codexWeeklyRestrictions = restrictions ?? this._codexWeeklyRestrictions;
    this._blockedCodexAccounts = blockedCodexAccountSet(this._codexWeeklyRestrictions, now);
    this._activeSessions = readActiveAgentSessions(now);
    status = statusIsCurrent(status, now) ? status : null;
    const codex = verifiedCodexSnapshot(status?.clis?.codex);
    this._codexStatus = status ? {...status, clis: {...status.clis, codex}} : null;
    const maxAge = Math.max(300, Number(status?.poll_interval_seconds || 5) * 3);
    updateCodexWindowTracking(this._codexTracking, codex, now, maxAge);
    this._syncCodexFlash();
    this.menu.removeAll();
    if (!status) {
      // Without a reading no provider has been verified yet.
      hideAllSegments(this);
      this._syncSessionFlash();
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
      if (cliId === 'codex' ? !snapshot : !hasVerifiedUsage(snapshot) && !needsSignIn(snapshot)) {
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
        renderNonCodexSegment(this, cliId, tag, badge, snapshot, hasVisibleSegment, now);
      }
      hasVisibleSegment = true;
      if (cliId === 'codex' && Array.isArray(snapshot.instances) &&
          snapshot.instances.length > 0) {
        const priority = typeof readCodexPriority === 'function' ? readCodexPriority() : '';
        appendCodexInstanceMenuSections(this, snapshot, this._blockedCodexAccounts, priority, now);
        continue;
      }
      if (cliId === 'codex' && this._blockedCodexAccounts.has(String(snapshot.selected ?? 1)))
        continue;
      if (!this.menu.isEmpty())
        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
      this._appendMenuSection(cliMenuTitle(names, cliId, snapshot, badge), snapshot, badge || '');
    }
    this._syncSessionFlash();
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

  /** True while a visible tile belongs to a currently running agent session.
   * Parameters: self - button instance.
   * Returns: whether the active-session text flash should animate.
   */
    _hasActiveSessionTile() {
    print(`self=${this}`);
    const active = this._activeSessions;
    if (!active || active.size === 0) {
      print(false);
      return false;
    }
    if (this._segments.get('codex')?.visible)
      for (const id of this._codexTiles.keys())
        if (active.has(`codex:${id}`)) {
          print(true);
          return true;
        }
    for (const [cliId, label] of this._segments)
      if (cliId !== 'codex' && label.visible && active.has(cliActivityKey(cliId))) {
        print(true);
        return true;
      }
    print(false);
    return false;
  }

  /** Paint the session text flash at a pulse level: only active tiles' text lightens.
   * Parameters: self - button instance; mix - current white-mix level in [0, SESSION_FLASH_WHITE_MIX].
   * Returns: None.
   */
    _applySessionFlash(mix) {
    print(`self=${this}, mix=${mix}`);
    const active = this._activeSessions || new Set();
    const paint = (label, isActive) => {
      const base = label._acsBaseMarkup;
      if (base == null)
        return;
      const target = Math.round((isActive ? mix : 0) * 1000) / 1000;
      if (label._acsFlashMix === target)
        return;
      label._acsFlashMix = target;
      label.clutter_text.set_markup(CLUTTER_MARKUP_PREFIX +
        (target > 0 ? lightenFlashMarkup(base, target) : base));
    };
    for (const [id, label] of this._codexTiles)
      paint(label, active.has(`codex:${id}`));
    for (const [cliId, label] of this._segments) {
      if (cliId === 'codex')
        continue;
      paint(label, label.visible && active.has(cliActivityKey(cliId)));
    }
    print(null);
  }

  /** Keep the smooth pulse running while an active session owns a visible tile.
   * Parameters: self - button instance.
   * Returns: None.
   */
    _syncSessionFlash() {
    print(`self=${this}`);
    const active = this._hasActiveSessionTile();
    if (!active && this._sessionFlashId) {
      GLib.source_remove(this._sessionFlashId);
      this._sessionFlashId = 0;
    } else if (active && !this._sessionFlashId) {
      this._sessionFlashId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, SESSION_FLASH_TICK_MS, () => {
        this._applySessionFlash(sessionFlashMix(Date.now()));
        if (!this._hasActiveSessionTile()) {
          this._sessionFlashId = 0;
          return GLib.SOURCE_REMOVE;
        }
        return GLib.SOURCE_CONTINUE;
      });
    }
    this._applySessionFlash(active ? sessionFlashMix(Date.now()) : 0);
    print(null);
  }

  /** Stop the active-session flash before removing the button.
   * Parameters: self - button instance.
   * Returns: None.
   */
    stopSessionFlash() {
    print(`self=${this}`);
    if (this._sessionFlashId) {
      GLib.source_remove(this._sessionFlashId);
      this._sessionFlashId = 0;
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

export {AgenticCliStatusButton};
