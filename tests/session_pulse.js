// Exercise the panel timer with a second turn joining halfway through a cycle.
const timers = new Map();
let next = 1;
let clock = 1121;
Date.now = () => clock * 1000;
const GLib = {PRIORITY_DEFAULT: 0, SOURCE_REMOVE: false, SOURCE_CONTINUE: true,
  timeout_add: (_p, _ms, cb) => { const id = next++; timers.set(id, {cb, ms: _ms}); return id; },
  timeout_add_seconds: (_p, _s, cb) => { const id = next++; timers.set(id, {cb, ms: _s * 1000}); return id; },
  source_remove: id => timers.delete(id),
  get_monotonic_time: () => clock * 1000000,
  get_real_time: () => clock * 1000000,
  getenv: () => null,
  get_home_dir: () => '/home/tester',
  build_filenamev: parts => parts.join('/')};
const snapshotText = JSON.stringify({updated_at: new Date(clock * 1000).toISOString(), entries: [
  {kind: 'codex', codex_instance: 1, phase: 'RUNNING', run_active: true},
  {kind: 'codex', codex_instance: 2, phase: 'DONE', run_active: false},
  {kind: 'vibe', phase: 'RUNNING', run_active: true},
  {kind: 'antigravity', phase: 'RUNNING', run_active: true},
  {kind: 'opencode', phase: 'RUNNING', run_active: true},
  {kind: 'grok', phase: 'DRAFT', run_active: false}
]});
const Gio = {File: {new_for_path: () => ({load_contents: () => [true, new TextEncoder().encode(snapshotText)]})}};

const button = new Button();
button._activityLabels = new Map();
const label = () => {
  const text = {markup: '', set_markup: markup => { text.markup = markup; }};
  return {visible: true, clutter_text: text};
};
button._segments = new Map([['codex', {visible: true}],
  ['vibe', label()], ['antigravity', label()], ['opencode_free', label()], ['grok', label()]]);
button._codexTiles = new Map([['1', label()], ['2', label()]]);
const base = '<span foreground="#8ff0a4">TAG</span> <span foreground="#9a9996">43</span>';
for (const [, l] of button._segments) if (l.clutter_text) setTileMarkup(l, base);
for (const [, l] of button._codexTiles) setTileMarkup(l, base);
button._activeSessions = readActiveAgentSessions(clock);
const keys = [...button._activeSessions].sort().join(',');
button._sessionFlashId = 0;
button._syncSessionFlash();
const timerCount = timers.size;
const tickMs = timers.get(button._sessionFlashId).ms;
const activeTile = () => button._codexTiles.get('1');
const inactiveTile = () => button._codexTiles.get('2');
const mixes = [activeTile()._acsFlashMix];
const conts = [];
let peakMarkup = '';
let prior = 0;
for (let frame = 1; frame <= 100; frame++) {
  clock = 1121 + frame / 20;
  const continued = timers.get(button._sessionFlashId).cb();
  const current = activeTile()._acsFlashMix;
  if (!continued || Math.abs(current - prior) > 0.0201 ||
      (frame <= 50 ? current < prior : current > prior))
    throw Error(`unexpected step at frame ${frame}: ${prior} to ${current}`);
  prior = current;
  if (frame % 25)
    continue;
  conts.push(continued);
  mixes.push(activeTile()._acsFlashMix);
  if (mixes.length === 3) {
    peakMarkup = activeTile().clutter_text.markup;
    button._activeSessions.add('grok');
    button._syncSessionFlash();
    if (button._segments.get('grok')._acsFlashMix !== 0 ||
        activeTile().clutter_text.markup !== peakMarkup || timers.size !== 1)
      throw Error('a second turn must start at its base color without resetting the first');
  }
}
const inactiveMix = inactiveTile()._acsFlashMix;
const inactiveMarkup = inactiveTile().clutter_text.markup;
const flashTags = peakMarkup.match(/foreground="#[0-9a-fA-F]{6}"/g) || [];
const baseTags = base.match(/foreground="#[0-9a-fA-F]{6}"/g) || [];
const nonePureWhite = !flashTags.includes('foreground="#ffffff"');
const lighter = (a, b) => {
  for (let o = 0; o < 6; o += 2) {
    if (parseInt(a.slice(o, o + 2), 16) <= parseInt(b.slice(o, o + 2), 16)) return false;
  }
  return true;
};
const allLighter = flashTags.length === baseTags.length &&
  flashTags.every((tag, i) => lighter(tag.slice(13, 19), baseTags[i].slice(13, 19)));
const peakChanged = peakMarkup !== CLUTTER_MARKUP_PREFIX + base;
const restoredMarkup = activeTile().clutter_text.markup;
if (restoredMarkup !== CLUTTER_MARKUP_PREFIX + base || inactiveMarkup !== restoredMarkup ||
    button._segments.get('grok')._acsFlashMix !== 0.6)
  throw Error('expected the first turn at base color and the later turn at peak');
button._activeSessions = new Set();
button._syncSessionFlash();
const stopped = timers.size;
button.stopSessionFlash();
clock = 1120 + 3600;
const staleKeys = [...readActiveAgentSessions(clock)].join(',');
print(JSON.stringify({keys, timerCount, tickMs, mixes, conts, inactiveMix, inactiveMarkup,
  nonePureWhite, allLighter, peakChanged, restoredMarkup, stopped, staleKeys,
  flashId: button._sessionFlashId, peak: SESSION_FLASH_WHITE_MIX, period: SESSION_FLASH_PERIOD_MS}));
