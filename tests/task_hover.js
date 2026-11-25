// Run the real hover owner against isolated Shell actors, without user state.
const Gio = imports.gi.Gio;
const root = ARGV[0] || '.';
const [, bytes] = Gio.File.new_for_path(`${root}/acc-model-status@local/extension.js`).load_contents(null);
const source = new TextDecoder().decode(bytes).replace(/^import .*;\n/gm, '')
    .replace('export default class', 'class');
const check = (condition, message) => { if (!condition) throw Error(message); };
const popups = [];
class Pointer {
    /** Construct a simulated anchored Shell popup.
     * Parameters: this - popup; side - arrow direction; options - actor options.
     * Returns: undefined.
     */
    constructor(side, options) {
        print(`this=${this} side=${side} options=${JSON.stringify(options)}`);
        this.side = side;
        this.visible = false;
        this.bin = {set_child: child => { this.child = child; }, get_child: () => this.child};
        popups.push(this);
        print(undefined);
    }
    setPosition = (actor, alignment) => { this.anchor = actor; this.alignment = alignment; };
    open = () => { this.visible = true; };
    destroy = () => { this.destroyed = true; this.visible = false; };
    add_style_class_name = () => {};
}
const actions = new Map(), stageSignals = new Map(), grabs = new Set();
const launches = [], errors = [];
let action = 0, focused = null, exitOk = true;
const display = {
    grab_accelerator: key => { check(key === 'F2', 'grab only F2'); return ++action; },
    ungrab_accelerator: id => { actions.delete(id); },
    connect: (signal, callback) => { actions.set(action, callback); return action; },
    disconnect: id => actions.delete(id),
};
const stage = {
    connect: (signal, callback) => { stageSignals.set(signal, callback); return signal; },
    disconnect: signal => stageSignals.delete(signal),
};
class Entry {
    /** Simulate a text entry and its keyboard focus.
     * Parameters: this - entry actor; options - starting text and styles.
     * Returns: undefined.
     */
    constructor(options) {
        print(`this=${this} options=${JSON.stringify(options)}`);
        Object.assign(this, options);
        this.clutter_text = {
            grab_key_focus: () => { focused = this; },
            set_selection: (start, end) => { this.selection = [start, end]; },
        };
        print(undefined);
    }
    get_text = () => this.text;
    destroy = () => { this.destroyed = true; };
}
const main = {
    layoutManager: {addChrome: actor => { actor.chrome = true; }},
    wm: {allowKeybinding: () => {}},
    pushModal: () => { const grab = {get_seat_state: () => 2}; grabs.add(grab); return grab; },
    popModal: grab => grabs.delete(grab),
    notifyError: (title, error) => errors.push([title, error]),
};
const clutter = {ActorAlign: {CENTER: 0}, GrabState: {KEYBOARD: 2},
    EventType: {KEY_PRESS: 1, BUTTON_PRESS: 2}, KEY_Escape: 27, KEY_Return: 13,
    KEY_KP_Enter: 14, EVENT_STOP: true, EVENT_PROPAGATE: false};
const spawn = {SubprocessFlags: {STDOUT_SILENCE: 8, STDERR_PIPE: 16}, SubprocessLauncher: class {
    setenv = (key, value, overwrite) => { this.state = [key, value, overwrite]; };
    spawnv = argv => {
        launches.push({argv, state: this.state});
        return {communicate_utf8_async: (_stdin, _cancellable, callback) => callback({
            get_successful: () => exitOk,
            communicate_utf8_finish: () => [true, '', 'Unknown session'],
        }, {})};
    };
}};
const [Button, scopePayloadToWindows] = new Function('GObject', 'PanelMenu', 'Extension', 'BoxPointer', 'St', 'Main', 'print',
    'global', 'Meta', 'Shell', 'Clutter', 'Gio', 'GLib', `${source}\nreturn [AccModelStatusButton, scopePayloadToWindows];`)(
    {registerClass: value => value}, {Button: class {}}, class {},
    {BoxPointer: Pointer, PopupAnimation: {NONE: 0}}, {Side: {BOTTOM: 3}, Entry}, main, print,
    {stage, display}, {KeyBindingFlags: {IGNORE_AUTOREPEAT: 16}, external_binding_name_for_action: String},
    {ActionMode: {NONE: 0, NORMAL: 1, POPUP: 128}}, clutter, spawn, imports.gi.GLib);
const button = new Button();
button.menu = {isOpen: false};
button._file = Gio.File.new_for_path('/isolated/state/model_status_bar.json');
button._queueRefresh = () => {};
button._agentMenuItem = (agent, provider, count, track) => {
    const label = {text: agent.title, visible: true, width: 150};
    const actors = ['phase', label, 'branch'];
    const row = {
        insert_child_at_index: (entry, index) => actors.splice(index, 0, entry),
        get_children: () => actors,
    };
    label.get_parent = () => row;
    return {agent, provider, count, track, reactive: true, add_style_class_name: () => {},
        _amsTitle: label, actors, destroy: () => {}};
};
const cell = {hover: true};
const agent = {title: 'Monitor task placement', project_tag: 'ACC', branch: 'master', phase: 'DONE', note_id: '123'};
const provider = {kind: 'codex'};
button._syncTaskHover(cell, agent, provider, 3);
check(popups.length === 1 && popups[0].visible, 'hover opens a separate box');
check(popups[0].anchor === cell && popups[0].alignment === 0.5, 'box anchors to the task cell, independent of cursor');
check(popups[0].side === 3 && popups[0].chrome, 'bottom arrow puts box above taskbar using Shell chrome');
check(popups[0].child.agent === agent && popups[0].child.provider === provider, 'hover uses the same colored task details');
check(popups[0].child.track === false && popups[0].child.reactive === false, 'preview does not register interactive menu rows');
cell.hover = false;
button._syncTaskHover(cell, agent, provider, 3);
check(popups[0].destroyed, 'leaving removes the hover box');
button.menu.isOpen = true;
cell.hover = true;
button._syncTaskHover(cell, agent, provider, 3);
check(popups.length === 1, 'open detail menu suppresses hover');
button.menu.isOpen = false;
button._syncTaskHover(cell, agent, provider, 3);
const next = {hover: true};
button._syncTaskHover(next, {...agent, title: 'Other task'}, provider, 3);
check(popups[1].destroyed && popups[2].anchor === next, 'switching tasks removes the previous box');
cell.hover = false;
button._syncTaskHover(cell, agent, provider, 3);
check(popups[2].visible, 'late leave from old task does not close the new preview');
button._hideTaskHover();
button._hideTaskHover();
check(popups[2].destroyed, 'cleanup is safe with and without an active preview');
check(source.includes("cell.connect('notify::hover'") && source.includes("cell.connect('destroy'"),
    'real task actors wire hover and destruction cleanup');
print('PASS: anchored hover, task details, leave, task switch, menu suppression and cleanup.');
const [, cssBytes] = Gio.File.new_for_path(`${root}/acc-model-status@local/stylesheet.css`).load_contents(null);
const css = new TextDecoder().decode(cssBytes);
check(/\.ams-task-hover-content\s*\{[^}]*background-color:[^}]*border:[^}]*padding:/s.test(css),
    'hover preview has an explicit separate box background, border and padding');
check(source.includes("item.add_style_class_name('ams-task-hover-content')"), 'preview applies the separate box style');

// Drive the real hover owner's accelerator and modal key handlers.
const registered = {...agent, session_id: 'exact-session', windowSequence: 21};
cell.hover = true;
button._syncTaskHover(cell, registered, provider, 3);
check(actions.size === 1, 'a registered hover owns an F2 accelerator');
const f2 = () => actions.get(action)(display, action);
const key = symbol => stageSignals.get('captured-event')(stage,
    {type: () => clutter.EventType.KEY_PRESS, get_key_symbol: () => symbol});
const firstAction = action;
button._syncTaskHover(cell, {...registered, title: 'Refreshed title'}, provider, 3);
check(action === firstAction, 'refreshing the same hover reuses the F2 accelerator');
const sessionWindow = {sequence: 21, title: 'Refreshed title', workspace: 1};
const otherWindow = {sequence: 22, title: 'Other title', workspace: 1};
const scopedRows = (title, windows) => scopePayloadToWindows(
    {providers: [{...provider, agents: [{...registered, title},
        {...registered, session_id: 'other-session', title: 'Other title'}]}]},
    windows, button._taskRenameWindows).providers.flatMap(group => group.agents);
check(scopedRows('Refreshed title', [sessionWindow, otherWindow]).length === 2,
    'both matching task windows are visible before the rename');
const hover = popups.at(-1);
f2();
check(popups.at(-1) === hover && hover.anchor === cell, 'F2 edits the existing anchored hover');
check(hover.child.actors[0] === 'phase' && hover.child.actors[1] === focused &&
    hover.child.actors.at(-1) === 'branch' && !hover.child._amsTitle.visible,
    'entry occupies the title slot and keeps the surrounding details');
check(focused.text === 'Refreshed title' && grabs.size === 1, 'entry is focused and prefilled');
focused.text = '- Renamed café';
cell.hover = false;
button._syncTaskHover(cell, registered, provider, 3);
check(!hover.destroyed && focused.text === '- Renamed café', 'leaving the tile preserves the live draft');
cell.hover = true;
check(key(clutter.KEY_Return) === clutter.EVENT_STOP, 'Enter is consumed');
check(launches[0]?.argv[0].endsWith('/.local/bin/agent-command-center') &&
    JSON.stringify(launches[0].argv.slice(1)) === JSON.stringify(['sessions', 'rename', '--', 'exact-session', '- Renamed café']) &&
    JSON.stringify(launches[0].state) === JSON.stringify(['CODEX_AGENT_TRACKER_STATE_DIR', '/isolated/state', true]),
    'save forwards the exact hovered session and draft to the public rename command with the matching state directory');
check(!hover.destroyed && hover.visible && hover.child._amsTitle.visible &&
    focused.destroyed && grabs.size === 0 && stageSignals.size === 0,
    'Enter restores the title in the still-visible hover card and releases the modal');
const nextTitle = '- Renamed café';
for (const [publishedTitle, windowTitle] of [['Refreshed title', nextTitle], [nextTitle, 'Refreshed title']]) {
    const interim = scopedRows(publishedTitle, [{...sessionWindow, title: windowTitle}, otherWindow]);
    check(interim.length === 2 && interim.find(row => row.session_id === 'exact-session')?.windowSequence === 21,
        'the exact tile stays visible when the window title and published title update in either order');
    button._syncTaskHover(cell, interim.find(row => row.session_id === 'exact-session'), provider, 3);
    check(!hover.destroyed && popups.at(-1) === hover, 'title refresh keeps the same hover actor');
}
const settled = scopedRows(nextTitle, [{...sessionWindow, title: nextTitle}, otherWindow]);
check(settled.length === 2 && button._taskRenameWindows.size === 0,
    'normal matching resumes after both title sources catch up');
button._syncTaskHover(cell, settled.find(row => row.session_id === 'exact-session'), provider, 3);
check(hover.child._amsTitle.text === nextTitle && !hover.destroyed, 'the saved title appears in place');

f2();
focused.text = 'Window closes';
key(clutter.KEY_Return);
check(scopedRows(nextTitle, [otherWindow]).every(row => row.session_id !== 'exact-session'),
    'a rename cannot keep a closed window visible');

cell.hover = true;
for (const [value, symbol] of [['Discard me', clutter.KEY_Escape], ['  ', clutter.KEY_Return]]) {
    button._syncTaskHover(cell, registered, provider, 3);
    f2();
    focused.text = value;
    key(symbol);
    check(launches.length === 2 && !hover.destroyed && grabs.size === 0, 'cancel and blank drafts do not mutate');
}
button._syncTaskHover(cell, registered, provider, 3);
f2();
exitOk = false;
focused.text = 'Stale session';
key(clutter.KEY_KP_Enter);
check(launches.length === 3 && errors.length === 1 && !hover.destroyed && button._taskRenameWindows.size === 0, 'native rejection is reported to the user');
button._syncTaskHover(cell, registered, provider, 3);
f2();
button._hideTaskHover();
check(actions.size + stageSignals.size + grabs.size === 0, 'teardown releases the editor and keys');

button._syncTaskHover(cell, agent, provider, 3);
check(actions.size === 0 && launches.length === 3, 'unregistered tiles do not intercept F2');
print('PASS: hover F2, inline title slot, save, cancellation, rejection and cleanup.');
