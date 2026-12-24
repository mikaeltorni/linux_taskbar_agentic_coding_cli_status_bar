// Exercise actual GObject initialization without starting a desktop session.
const Gio = imports.gi.Gio;
const GObject = imports.gi.GObject;
// extension.js is a thin entry that imports its sibling modules, so load
// every top-level .js module of the extension directory (harbor.js stays
// separate below) and concatenate them in sorted order: extraction markers
// then search all modules with the same strictness as before.
const extDir = `${ARGV[0]}/agentic-cli-status@local`;
const extEnumerator = Gio.File.new_for_path(extDir).enumerate_children('standard::name', Gio.FileQueryInfoFlags.NONE, null);
const extNames = [];
let extInfo;
while ((extInfo = extEnumerator.next_file(null)) !== null) {
    const extName = extInfo.get_name();
    if (extName.endsWith('.js') && extName !== 'harbor.js')
        extNames.push(extName);
}
extNames.sort();
const source = extNames.map(extName => {
    const [, moduleBytes] = Gio.File.new_for_path(`${extDir}/${extName}`).load_contents(null);
    return new TextDecoder().decode(moduleBytes);
}).join('\n').replace(/^import .*;$/gm, '').replace('export default class', 'class').replace(/^export \{[^}]*\};$/gm, '');class Actor {
    /** Create an isolated actor.
     * Parameters: self - actor instance; options - actor properties.
     * Returns: None.
     */
    constructor(options = {}) {
        print(`self=${this}, options=${JSON.stringify(options)}`);
        Object.assign(this, options);
        this.children = [];
        this.clutter_text = {set_markup: markup => { this.markup = markup; }};
        print(null);
    }
    remove_all_children = () => { this.children = []; };
    add_child = actor => {
        this.children.push(actor);
        actor.destroy = () => { this.children = this.children.filter(child => child !== actor); };
    };
}
const Parent = GObject.registerClass(class CodexStatusNativeParent extends GObject.Object {
    /** Initialize the native button parent.
     * Parameters: self - button instance; alignment - menu alignment; name - button name.
     * Returns: None.
     */
    _init(alignment, name) {
        print(`self=${this}, alignment=${alignment}, name=${name}`);
        super._init();
        print(null);
    }
    /** Attach an actor to the native button.
     * Parameters: self - button instance; actor - child actor.
     * Returns: None.
     */
    add_child(actor) {
        print(`self=${this}, actor=${actor}`);
        this.child = actor;
        print(null);
    }
});
let clock = 2000;
let activity = {updated_at: new Date(clock * 1000).toISOString(), entries: []};
const tracker = {File: {new_for_path: path => ({load_contents: () => [
    path.endsWith('agent_status_snapshot.json'), new TextEncoder().encode(JSON.stringify(activity))]})}};
const timers = new Map();
const arm = (_priority, delay, callback) => {
    const id = timers.size + 1;
    timers.set(id, {delay, callback});
    return id;
};
const {Button, applyRecords, arrowMarkup, heading} = new Function('Gio', 'GObject', 'PanelMenu', 'Extension', 'St', 'Clutter', 'GLib',
    `${source}\nreturn {Button: AgenticCliStatusButton, applyRecords: applyFailoverRecords, arrowMarkup: failoverTargetMarkup, heading: cliSectionHeading};`)(tracker, GObject, {Button: Parent}, class {},
    {BoxLayout: Actor, Label: Actor, Icon: Actor}, {ActorAlign: {CENTER: 0}},
    {get_monotonic_time: () => clock * 1000000, get_real_time: () => clock * 1000000, timeout_add_seconds: arm, timeout_add: arm,
     getenv: () => null, get_home_dir: () => '/test', build_filenamev: parts => parts.join('/'),
     source_remove: id => timers.delete(id), SOURCE_CONTINUE: true, SOURCE_REMOVE: false,
     DateTime: {new_from_unix_local: () => ({format: f => f === '%a %H:%M' ? 'Sat 14:40' : '19 Dec'})}});
const mistralIcon = new Gio.FileIcon({file: Gio.File.new_for_path(`${ARGV[0]}/acc-model-status@local/icons/mistral.svg`)});
const button = new Button(mistralIcon);
if (!(button._codexTracking instanceof Map) || button._segments.size !== 9 || !button._segments.has('vibe') || !button._segments.has('antigravity'))
    throw Error('Codex tracking and all status labels must initialize on a native button');
button._appendMenuSection = () => {};
button.menu = {removeAll: () => {}, isEmpty: () => true};
const verified = {enabled: true, available: true, windows: [{label: '5h', used_percent: 5}]};
const snapshot = {generated_at: 2000, poll_interval_seconds: 5, clis: {
    vibe: {...verified, failover_target: 'CX1'},
    antigravity: {...verified, failover_target: 'VB1', failover_on_5h: true},
    claude_code: {...verified},
    grok: {...verified},
    opencode_go: {...verified},
    opencode_free: {enabled: true, available: true, free_tier: true, window_kind: 'daily-24h',
        windows: [{label: '24h', used_percent: 25, resets_at: 2003600, estimated: true}]},
    openrouter: {...verified},
    cursor: verified,
}};
button.render(snapshot);
const providers = [
    ['vibe', 'VB1'], ['antigravity', 'AG1'], ['claude_code', 'CC1'],
    ['grok', 'GK1'], ['opencode_go', 'OC1'], ['openrouter', 'OA1'],
];
for (const [provider, badge] of providers) {
    const tile = button._segments.get(provider);
    const target = snapshot.clis[provider].failover_target;
    if (!tile.visible || !tile.track_hover || !tile.reactive || tile._failoverTag !== badge ||
        (target && !tile.markup.includes(`→${target}`)))
        throw Error(`${provider} must be an individually hoverable tile with its persisted destination`);
}
const oc = button._segments.get('opencode_free');
if (!oc.visible || !oc.markup.includes('~75') || !oc.markup.includes('Sat 14:40'))
    throw Error(`OpenCode Free tile must show the estimate marker and reset clock: ${oc.markup}`);
const ag = button._segments.get('antigravity');
if (ag.markup.includes('>5h<'))
    throw Error('tile must hide the 5h marker; the details-menu heading carries it');
const agHeading = heading('Antigravity → VB1', snapshot.clis.antigravity, 'AG1');
if (!agHeading.includes('— 5h failover'))
    throw Error(`details-menu heading must show the 5h failover indication: ${agHeading}`);
const Pango = imports.gi.Pango;
const [parsed, , text] = Pango.parse_markup(ag.markup, -1, '');
if (!parsed || !text.includes('→VB1') || !ag._failoverTile.track_hover ||
    arrowMarkup(2, 'CX1') !== '<span foreground="#9a9996">→CX2</span>')
    throw Error('branded markup parses and native CX destinations stay neutral');
if (!ag.markup.includes('foreground="#ffaf01"') ||
    !ag.markup.includes('background="#ffaf01"') ||
    !ag.markup.includes('background_alpha="18%"') || !ag._mistralMark?.visible)
    throw Error('AG to Vibe shows a translucent amber identifier and the Mistral mark');
if (!button._segments.get('vibe').markup.includes('foreground="#7ec8ff"') ||
    button._segments.get('vibe')._mistralMark?.visible)
    throw Error('Vibe to CX destination uses the Codex palette');
applyRecords(snapshot, [{from: 'VB1', target: 'AG1'}, {from: 'AG1', target: 0}]);
button.render(snapshot);
if (!button._segments.get('vibe').markup.includes('→AG1') ||
    ag.markup.includes('→') || ag.markup.includes('>5h<') || ag._mistralMark?.visible)
    throw Error('provider arrows must update and clear immediately from click records');
if (button._segments.get('cursor').reactive)
    throw Error('Cursor has no ACC transfer source');
// CX1 has a full, unstarted quota window and no live turn.
const idle = {...verified, selected: 1, timer_home: '/one', timer_observed_at: 2000,
    timer_windows: [{label: '5h', used_percent: 0, resets_at: null}],
    windows: [{label: '5h', used_percent: 0, resets_at: 20000}, {label: 'week', used_percent: 94}]};
const idleFrames = [];
for (const second of [2000, 2001]) {
    Date.now = () => second * 1000;
    button.render({...snapshot, clis: {codex: idle}});
    idleFrames.push(button._codexTiles.get('1').markup);
}
if (!idleFrames[0].includes('>100<') || idleFrames[0] !== idleFrames[1] || timers.size)
    throw Error(`idle CX1 must stay steady with no animation timer: ${timers.size}, ${idleFrames}`);
activity.entries = [{kind: 'codex', codex_instance: '1', phase: 'RUNNING', run_active: true}];
button.render({...snapshot, clis: {codex: idle}});
if (!button._sessionFlashId)
    throw Error('a fresh CX1 turn must animate');
clock += 30;
button.refreshActivity();
if (timers.size || button._codexTiles.get('1').markup !== idleFrames[0])
    throw Error('expired tracker snapshot must clear the activity before the next quota poll');
print('PASS: Codex status button initializes on a real GObject parent.');

// Exercise the real render path, including labels wrapped for failover clicks.
const harnesses = [
    ['claude', 'CC', ['claude_code']], ['codex', 'CX2', ['2']],
    ['grok', 'GK', ['grok']], ['openrouter', 'OR', ['openrouter']],
    ['opencode', 'OC', ['opencode_go', 'opencode_free']],
    ['antigravity', 'AG', ['antigravity']], ['vibe', 'VB', ['vibe']],
    ['api', 'AP', []], ['cline', 'CL', []], ['nvidia', 'NA', []], ['qwen', 'QA', []],
];
const quotas = {...snapshot, clis: {...snapshot.clis, codex: {...verified, instances: [
    {...verified, id: 1}, {...verified, id: 2}]},
    claude_code: {...verified, windows: [{label: '5h', used_percent: 47}, {label: 'week', used_percent: 77}]}}};
const running = kind => ({kind, phase: 'RUNNING', run_active: true, codex_instance: '2'});
const publish = entries => {
    activity = {updated_at: new Date(clock * 1000).toISOString(), entries};
    button.refreshActivity();
};
const labels = () => [...button._segments,
    ...(button._segments.get('codex').visible ? button._codexTiles : [])]
    .filter(([id, actor]) => id !== 'codex' && actor.visible !== false && actor.markup);
const extras = () => button.child.children.filter(actor =>
    actor.visible !== false && actor.markup &&
    ![...button._segments.values()].some(segment => segment === actor || segment._divider === actor));
for (const [kind, tag, tiles] of harnesses) {
    for (const available of tiles.length ? [true, false] : [false]) {
        const name = `${kind}, quotas=${available}`;
        button.render(available ? quotas : {...snapshot, clis: {}});
        const base = new Map(labels().map(([id, actor]) => [id, actor.markup]));
        publish([running(kind), running(kind), {...running(kind), phase: 'DONE'}]);
        if (timers.size !== 1)
            throw Error(`${name}: expected one pulse timer, got ${timers.size}`);
        const extra = extras();
        if (available ? extra.length : extra.length !== 1 ||
            Pango.parse_markup(extra[0].markup, -1, '')[2].trim() !== tag || extra[0].reactive)
            throw Error(`${name}: expected one non-clickable tag only when quota is missing`);
        const initial = extra[0]?.markup;
        clock += 2.5;
        timers.get(button._sessionFlashId).callback();
        if (available) {
            if (tiles.some(id => !base.has(id)))
                throw Error(`${name}: expected visible quota labels for ${tiles}`);
            for (const [id, actor] of labels()) {
                const expected = tiles.includes(id);
                if ((actor.markup !== base.get(id)) !== expected ||
                    (expected && actor._acsFlashMix !== 0.6))
                    throw Error(`${name}: unexpected pulse on ${id}: ${actor.markup}`);
            }
            if (kind === 'claude' && !button._segments.get('claude_code').markup.includes('#faf5bf'))
                throw Error('CC 53 must visibly lighten from #f3e560 to #faf5bf');
        } else if (extra[0].markup === initial || extra[0]._acsFlashMix !== 0.6) {
            throw Error(`${name}: missing tag pulse`);
        }
        publish(['DONE', 'STOPPED', 'DRAFT', 'ATTN'].map(phase => ({...running(kind), phase}))
            .concat([{...running(kind), run_active: false}]));
        if (timers.size || extras().length || labels().some(([id, actor]) => actor.markup !== base.get(id)))
            throw Error(`${name}: inactive sessions must restore every tile and clear temporary tags`);
    }
}
print('PASS: all ACC harnesses pulse and clear independently.');

// A quota refresh must hand off a running label without resetting the pulse.
button.render(quotas);
publish([running('claude'), running('cline')]);
clock += 2.5;
button.render({...quotas, clis: {}});
if (extras().length !== 2 || extras().some(actor => actor._acsFlashMix !== 0.6))
    throw Error('missing usage must preserve both simultaneous pulses');
button.render(quotas);
if (extras().length !== 1 || button._segments.get('claude_code')._acsFlashMix !== 0.6)
    throw Error('CC must return to the quota tile without a second copy or a color jump');
publish([running('claude_code')]);
if (extras().length || button._segments.get('claude_code')._acsFlashMix !== 0.6)
    throw Error('the Claude Code provider name must map to the same live turn');
for (const invalid of [true, null, '', '2.0', '0', -1, ['1']]) {
    publish([{...running('codex'), codex_instance: invalid}, running('codex:1'), running('unknown')]);
    if (timers.size || extras().length || button._segments.get('claude_code')._acsFlashMix !== 0)
        throw Error(`invalid account ${invalid} or unknown harness must leave the panel steady`);
}
print('PASS: activity survives changes in quota coverage and rejects invalid identities.');
