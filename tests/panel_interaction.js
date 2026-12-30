// Exercise the extension's public event dispatch without a live desktop.
const Gio = imports.gi.Gio;
const root = ARGV[0] || '.';
// extension.js is a thin entry that imports its sibling modules, so load
// every top-level .js module of the extension directory (harbor.js stays
// separate below) and concatenate them in sorted order: extraction markers
// then search all modules with the same strictness as before.
const extDir = `${root}/acc-model-status@local`;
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
}).join('\n').replace(/^import .*;\n/gm, '')
    .replace('export default class', 'class').replace(/^export \{[^}]*\};$/gm, '');const Clutter = {EVENT_STOP: 1, EVENT_PROPAGATE: 0,
    EventType: {BUTTON_PRESS: 1, BUTTON_RELEASE: 2, TOUCH_BEGIN: 3, KEY_PRESS: 4, SCROLL: 5, LEAVE: 6},
    get_default_backend: () => ({get_default_seat: () => ({warp_pointer: (x, y) => activations.push([x, y])})})};
class NativePanelButton {
    /** Initialize native parent defaults without desktop effects.
     * Parameters: this - isolated panel button; alignment - native menu alignment; name - accessible menu name.
     * Returns: undefined after installing the simulated native hover/menu properties.
     */
    _init(alignment, name) {
        print(`this=${this} alignment=${alignment} name=${name}`);
        this.track_hover = true;
        this.style = '';
        this.menu = {
            connect: () => 1,
            open: animation => { this.menu.openedWith = animation; this.menu.isOpen = this.menu.hasRows; },
            toggle: () => this.menu.open('full'),
        };
        print(undefined);
    }
    add_child = child => { this.child = child; };

    /** Match GNOME PanelMenu.Button's existing pointer dispatch for the baseline.
     * Parameters: this - isolated panel button; event - incoming Clutter event.
     * Returns: the native event propagation value.
     */
    vfunc_event(event) {
        print(`this=${this} event=${event}`);
        if (this.menu && (event.type() === Clutter.EventType.TOUCH_BEGIN ||
            event.type() === Clutter.EventType.BUTTON_PRESS))
            this.menu.toggle();
        print(Clutter.EVENT_PROPAGATE);
        return Clutter.EVENT_PROPAGATE;
    }
}
const makeButton = new Function('Clutter', 'GObject', 'PanelMenu', 'Extension', 'print', 'Main', 'St', 'file', 'global', 'GLib', 'Gio', 'log',
    `${source}\npayloadFile = () => file; readUnreadStates = () => new Map(); readRateHistory = () => new Map(); return AccModelStatusButton;`);
const startupTrace = [];
const activations = [];
const shellWindows = [11, 12, 13, 14].map(sequence => ({meta_window: {
    get_stable_sequence: () => sequence,
    get_workspace: () => sequence === 14 ? null : {},
    get_frame_rect: () => ({x: sequence * 100, y: 120, width: 100, height: 80}),
}}));
const shell = {get_window_actors: () => shellWindows};
const Button = makeButton(Clutter, {registerClass: value => value},
    {Button: NativePanelButton}, class {}, value => { startupTrace.push(String(value)); print(value); },
    {panel: {menuManager: {_grabParams: {actionMode: 1}}},
        activateWindow: win => activations.push(win.get_stable_sequence())},
    {BoxLayout: class {}}, {get_parent: () => ({get_child: () => ({})})}, shell,
    {get_home_dir: () => '/isolated', build_filenamev: path => path.join('/')},
    {SubprocessFlags: {NONE: 0}, Subprocess: {new: argv => {
        activations.push(argv);
        return {wait_check_async: () => {}};
    }}}, value => startupTrace.push(String(value)));
const button = new Button();
let menuOpen = false;
let toggles = 0;
button.menu = {toggle: () => { menuOpen = !menuOpen; toggles++; }};
const check = (condition, message) => { if (!condition) throw Error(message); };
const event = (type, mouseButton = 1) => ({type: () => type, get_button: () => mouseButton});
// The enclosing panel receives clicks on provider icons, labels, gaps and blank areas.
for (const mouseButton of [1, 2, 8]) {
    const before = toggles;
    button.vfunc_event(event(Clutter.EventType.BUTTON_PRESS, mouseButton));
    check(toggles === before && !menuOpen, 'only right-click opens the detailed submenu');
}
check(button.vfunc_event(event(Clutter.EventType.BUTTON_PRESS, 3)) === Clutter.EVENT_STOP,
    'right-click opens details and consumes the event');
check(menuOpen && toggles === 1, 'right-click exposes the existing menu');
for (const type of [Clutter.EventType.BUTTON_RELEASE, Clutter.EventType.SCROLL, Clutter.EventType.KEY_PRESS]) {
    check(button.vfunc_event(event(type, 3)) === Clutter.EVENT_PROPAGATE, 'non-press events preserve native propagation');
    check(menuOpen && toggles === 1, 'release and unrelated events do not close details');
}
button.vfunc_event(event(Clutter.EventType.BUTTON_PRESS, 3));
check(!menuOpen && toggles === 2, 'second right-click closes the same details menu');
button.vfunc_event(event(Clutter.EventType.TOUCH_BEGIN));
check(!menuOpen && toggles === 2, 'touch on the enclosing panel does not open details');
print('PASS: right-click details, left/middle/extra-button rejection, toggle and unrelated-event propagation.');

// Run the real initialization owner so whole-panel hover cannot be hidden by a CSS-only assertion.
const hoverButton = new Button();
hoverButton._startWatching = () => {};
hoverButton._startWindowWatching = () => {};
hoverButton._refresh = () => {};
hoverButton._init({dir: {get_child: () => ({})}});
let builds = 0;
hoverButton._prepareMenu = () => { builds++; hoverButton.menu.hasRows = true; };
hoverButton.vfunc_event(event(Clutter.EventType.BUTTON_PRESS, 3));
check(hoverButton.menu.isOpen && hoverButton.menu.openedWith === 'full' && builds === 1,
    'prepare rows before the native menu checks whether it is empty');
hoverButton.menu.open('full');
check(builds === 1, 'opening an already visible menu keeps its existing click targets');
check(startupTrace.includes('acc-model-status: confirmed-close native session routing loaded'),
    'initialization identifies the actual loaded completion handler in the Shell journal');
check(hoverButton.track_hover === false, 'enclosing panel never tracks whole-bar hover');
check(hoverButton.style.includes('background-color: transparent') && hoverButton.style.includes('box-shadow: none'),
    'native active/focus/menu theme cannot highlight the entire indicator');
const [, cssBytes] = Gio.File.new_for_path(`${root}/acc-model-status@local/stylesheet.css`).load_contents(null);
const css = new TextDecoder().decode(cssBytes);
const localHoverRule = css.match(/\.ams-panel-task-cell:hover[^{]*\{([^}]+)\}/);
check(localHoverRule && /background-color:\s*rgba\(/.test(localHoverRule[1]), 'hover background is scoped to the individual instance cell');
check(!/\.ams-panel-progress:hover|\.ams-panel-workspace:hover|\.ams-box:hover/.test(css),
    'hover styling does not cover neighboring instances or workspace labels');
print('PASS: actual panel initialization disables aggregate hover/active paint and CSS highlights only task cells.');

let leaveRefreshes = 0;
button._queueRefresh = () => { leaveRefreshes++; };
check(button.vfunc_event(event(Clutter.EventType.LEAVE)) === Clutter.EVENT_PROPAGATE && leaveRefreshes === 1,
    'pointer leave queues deferred summary updates without consuming the hover transition');
check(!menuOpen && toggles === 2, 'pointer leave cannot open or close detailed menu');
print('PASS: pointer leave refreshes deferred summaries while preserving menu and native propagation.');

button.menu.close = () => { activations.push('close'); };
button._focusAgent(11);
button._focusAgent(13);
check(JSON.stringify(activations) === '["close",11,[1150,160],"close",13,[1350,160]]',
    `focus and pointer must use windows 11 and 13 from their rendered identities: ${JSON.stringify(activations)}`);
shellWindows.splice(2, 1);
button._focusAgent(13);
button._focusAgent(undefined);
button._focusAgent(14);
check(activations.length === 6, 'unmanaged or missing windows do not focus a neighbor or move the pointer');
