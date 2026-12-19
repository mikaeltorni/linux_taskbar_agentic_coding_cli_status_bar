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
    add_child = actor => this.children.push(actor);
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
const {Button, applyRecords, arrowMarkup, heading} = new Function('GObject', 'PanelMenu', 'Extension', 'St', 'Clutter', 'GLib',
    `${source}\nreturn {Button: AgenticCliStatusButton, applyRecords: applyFailoverRecords, arrowMarkup: failoverTargetMarkup, heading: cliSectionHeading};`)(GObject, {Button: Parent}, class {},
    {BoxLayout: Actor, Label: Actor, Icon: Actor}, {ActorAlign: {CENTER: 0}},
    {get_real_time: () => 2000000000,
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
print('PASS: Codex status button initializes on a real GObject parent.');
