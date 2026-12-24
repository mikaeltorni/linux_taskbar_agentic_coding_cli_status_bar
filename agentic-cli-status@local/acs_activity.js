/* Associate live ACC turns with quota labels or a temporary harness tag. */
import St from 'gi://St';
import Clutter from 'gi://Clutter';
import {CLI_TAGS, CLUTTER_MARKUP_PREFIX} from './acs_constants.js';
import {print} from './acs_trace.js';

/** Normalize the tracker kind or quota provider to a shared activity key.
 * Parameters: cliId - provider or harness name; instanceId - Codex login number or null.
 * Returns: account-specific Codex key, other harness kind, or null for malformed input.
 */
function cliActivityKey(cliId, instanceId = null) {
  print(`cliId=${cliId}, instanceId=${instanceId}`);
  let key = null;
  if (cliId === 'codex') {
    if ((typeof instanceId === 'string' || typeof instanceId === 'number') &&
        /^[1-9]\d*$/.test(instanceId) && Number.isSafeInteger(Number(instanceId)))
      key = `codex:${instanceId}`;
  } else if (typeof cliId === 'string' && /^[a-z_]+$/.test(cliId)) {
    const aliases = {claude_code: 'claude', opencode_go: 'opencode', opencode_free: 'opencode'};
    key = Object.hasOwn(aliases, cliId) ? aliases[cliId] : cliId;
  }
  print(key);
  return key;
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

/** Find the short label for a running harness without a visible quota.
 * Parameters: key - normalized activity key.
 * Returns: a known display tag or null.
 */
function activityTag(key) {
  print(`key=${key}`);
  // The last OpenCode entry supplies the generic OC tag.
  const tags = new Map(CLI_TAGS.map(([id, tag]) => [cliActivityKey(id), tag]));
  const local = new Map([['api', 'AP'], ['cline', 'CL'], ['nvidia', 'NA'], ['qwen', 'QA']]);
  const result = key.startsWith('codex:') ? `CX${key.slice(6)}` :
    tags.get(key) ?? local.get(key) ?? null;
  print(result);
  return result;
}

/** Match visible labels once per status change and reconcile temporary tags.
 * Parameters: segments - provider actors; accounts - Codex account labels;
 * active - fresh running keys; extras - temporary labels by key; box - panel container.
 * Returns: visible text actors mapped to activity keys, including those to restore.
 */
function activityTiles(segments, accounts, active, extras, box) {
  print(`segments=${segments.size}, accounts=${accounts.size}, active=${[...active]}, extras=${extras.size}, box=${box}`);
  const tiles = new Map();
  if (segments.get('codex')?.visible) {
    for (const [id, label] of accounts)
      tiles.set(label, cliActivityKey('codex', id));
  }
  for (const [id, label] of segments) {
    if (id !== 'codex' && label.visible)
      tiles.set(label, cliActivityKey(id));
  }

  const missing = new Set(active);
  for (const key of tiles.values())
    missing.delete(key);
  for (const [key, label] of extras) {
    if (!missing.has(key)) {
      label.destroy();
      extras.delete(key);
    }
  }
  for (const key of missing) {
    if (!extras.has(key)) {
      const tag = activityTag(key);
      if (!tag)
        continue;
      const label = new St.Label({
        style_class: 'acs-segment', y_align: Clutter.ActorAlign.CENTER, reactive: false,
      });
      setTileMarkup(label, `<span foreground="#7ec8ff">${tag}</span>`);
      box.add_child(label);
      extras.set(key, label);
    }
    tiles.set(extras.get(key), key);
  }
  print(JSON.stringify([...tiles.values()]));
  return tiles;
}

export {activityTiles, cliActivityKey, setTileMarkup};
