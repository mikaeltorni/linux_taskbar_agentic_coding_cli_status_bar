// Run the real hover owner against isolated Shell actors, without user state.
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
    .replace('export default class', 'class').replace(/^export \{[^}]*\};$/gm, '');const check = (condition, message) => { if (!condition) throw Error(message); };
const popups = [];
class Pointer {
    /** Construct a simulated anchored Shell popup.
     * Parameters: this - popup; side - arrow direction; options - actor options.
     * Returns: undefined.
     */
    constructor(side, options) {
        print(`this=${this} side=${side} options=${JSON.stringify(options)}`);
        this.side = side;
        Object.assign(this, options);
        this.visible = false;
        this.hover = false;
        this.signals = {};
        this.bin = {set_child: child => { this.child = child; child.parent = this; }, get_child: () => this.child};
        popups.push(this);
        print(undefined);
    }
    setPosition = (actor, alignment) => { this.anchor = actor; this.alignment = alignment; };
    open = () => { this.visible = true; };
    destroy = () => { this.destroyed = true; this.visible = false; };
    add_style_class_name = () => {};
    connect = (signal, callback) => { this.signals[signal] = callback; return signal; };
    emit = signal => this.signals[signal]?.();
    contains = other => {
        let actor = other;
        while (actor) {
            if (actor === this)
                return true;
            actor = actor.parent;
        }
        return false;
    };
}
const accelerators = new Map();
const actions = new Map(), stageSignals = new Map(), grabs = new Set();
const launches = [], errors = [], history = [], timers = new Map();
let modifiers = 0, timerId = 0;
const glib = Object.create(imports.gi.GLib);
Object.assign(glib, {
    timeout_add: (_priority, _interval, tick) => { timers.set(++timerId, tick); return timerId; },
    source_remove: id => timers.delete(id),
});
/** Run every pending timer once, dropping the ones that return SOURCE_REMOVE. */
function runTimers() {
    for (const [id, callback] of [...timers]) {
        if (callback() === false)
            timers.delete(id);
    }
}
class Stack {
    children = [];
    add_child = child => { child.parent = this; this.children.push(child); };
    insert_child_at_index = (child, index) => { child.parent = this; this.children.splice(index, 0, child); };
    get_children = () => this.children;
    destroy = () => { this.destroyed = true; if (this.parent) this.parent.children = this.parent.children.filter(child => child !== this); };
}
class Scroll {
    /** Construct a simulated scrollable prompt card.
     * Parameters: this - scroll actor; options - initial actor properties.
     * Returns: undefined.
     */
    constructor(options = {}) {
        print(`this=${this} options=${JSON.stringify(options)}`);
        Object.assign(this, options);
        this.hover = false;
        this.signals = {};
        print(undefined);
    }
    set_child = child => { this.child = child; child.parent = this; };
    connect = (signal, callback) => { this.signals[signal] = callback; return signal; };
    emit = signal => this.signals[signal]?.();
    get_preferred_height = () => [0, 720];
    set_position = (x, y) => { this.position = [x, y]; };
    contains = other => {
        let actor = other;
        while (actor) {
            if (actor === this)
                return true;
            actor = actor.parent;
        }
        return false;
    };
    destroy = () => {
        this.destroyed = true;
        if (this.parent)
            this.parent.children = this.parent.children.filter(child => child !== this);
    };
}
class Label {
    /** Represent a Shell label with style and wrapping settings.
     * Parameters: this - test actor; properties - initial label properties.
     * Returns: undefined.
     */
    constructor(properties = {}) {
        print(`this=${this} properties=${properties}`);
        Object.assign(this, properties);
        this.clutter_text = {};
        this.classes = new Set(String(this.style_class || '').split(' ').filter(Boolean));
        print(undefined);
    }
    set_style = style => { this.style = style; };
    add_style_class_name = name => { this.classes.add(name); };
    remove_style_class_name = name => { this.classes.delete(name); };
    destroy = () => { this.destroyed = true; if (this.parent) this.parent.children = this.parent.children.filter(child => child !== this); };
}
class ImageButton extends Label {
    signals = {};
    connect = (signal, callback) => { this.signals[signal] = callback; return signal; };
}
let action = 0, focused = null, exitOk = true;
const display = {
    grab_accelerator: key => { accelerators.set(key, ++action); return action; },
    ungrab_accelerator: id => { actions.delete(id); },
    connect: (signal, callback) => { actions.set(signal, callback); return signal; },
    disconnect: id => actions.delete(id),
};
const stage = {
    connect: (signal, callback) => { stageSignals.set(signal, callback); return signal; },
    disconnect: signal => stageSignals.delete(signal),
    get_event_actor: event => event.actor,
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
const topChrome = [];
const main = {
    layoutManager: {
        addChrome: actor => { actor.chrome = true; },
        addTopChrome: (actor, options) => { actor.topChrome = options ?? true; topChrome.push(actor); },
        primaryIndex: 1,
        primaryMonitor: {x: 100, y: 50, width: 2000, height: 1000},
        findMonitorForActor: () => ({index: 0}),
        getWorkAreaForMonitor: index => index === 1
            ? {x: 100, y: 80, width: 2000, height: 970}
            : {x: 0, y: 0, width: 1200, height: 800},
    },
    wm: {allowKeybinding: () => {}},
    pushModal: () => { const grab = {get_seat_state: () => 2}; grabs.add(grab); return grab; },
    popModal: grab => grabs.delete(grab),
    notifyError: (title, error) => errors.push([title, error]),
};
const clutter = {ModifierType: {SHIFT_MASK: 1, CONTROL_MASK: 4, MOD4_MASK: 64, SUPER_MASK: 1 << 26, MOD1_MASK: 8}, ActorAlign: {CENTER: 0}, GrabState: {KEYBOARD: 2},
    EventType: {KEY_PRESS: 1, BUTTON_PRESS: 2}, KEY_Escape: 27, KEY_Return: 13,
    KEY_KP_Enter: 14, KEY_1: 49, KEY_2: 50, KEY_3: 51, KEY_4: 52, KEY_5: 53,
    KEY_6: 54, KEY_7: 55, KEY_8: 56, KEY_9: 57, EVENT_STOP: true, EVENT_PROPAGATE: false};
const kittyGuides = [];
const spawn = {SubprocessFlags: {STDOUT_PIPE: 4, STDOUT_SILENCE: 8, STDERR_PIPE: 16, STDERR_SILENCE: 32}, SubprocessLauncher: class {
    setenv = (key, value, overwrite) => { this.state = [key, value, overwrite]; };
    spawnv = argv => {
        if (argv[1] === 'prompt-history')
            return {communicate_utf8_async: (_stdin, _cancel, callback) => history.push({argv, complete: callback})};
        if (argv[1] === 'kitty-guide')
            return {communicate_utf8_async: (_stdin, _cancel, callback) => kittyGuides.push({argv, complete: callback})};
        launches.push({argv, state: this.state});
        return {communicate_utf8_async: (_stdin, _cancellable, callback) => callback({
            get_successful: () => exitOk,
            communicate_utf8_finish: () => [true,
                argv.includes('--category')
                    ? `category=${argv[argv.indexOf('--category') + 1]}\ncategory_source=manual\n`
                    : String(argv.at(-1)).includes('bugfix')
                        ? 'category=bugfix\ncategory_source=title\n'
                        : 'category=feature\ncategory_source=ai\n',
                exitOk ? '' : 'Unknown session'],
        }, {})};
    };
}};
const [Button, scopePayloadToWindows, readWindowDisplayIds, shortcutGuide, Guide, SuperPrompt] = new Function('GObject', 'PanelMenu', 'Extension', 'BoxPointer', 'St', 'Main', 'print',
    'global', 'Meta', 'Shell', 'Clutter', 'Gio', 'GLib', 'Pango', `${source}\nreturn [AccModelStatusButton, scopePayloadToWindows, readWindowDisplayIds, shortcutGuide, AccModelStatusExtension, SuperPromptPreview];`)(
    {registerClass: value => value}, {Button: class {}}, class {},
    {BoxPointer: Pointer, PopupAnimation: {NONE: 0}}, {Side: {BOTTOM: 3}, Entry, BoxLayout: Stack, ScrollView: Scroll, Label, Button: ImageButton,
        ThemeContext: {get_for_stage: () => ({scale_factor: 1})}, PolicyType: {NEVER: 0, AUTOMATIC: 1}}, main, print,
    {stage, display, create_app_launch_context: () => null, get_window_actors: () => [...stage.windows], get_pointer: () => [0, 0, modifiers]}, {KeyBindingFlags: {IGNORE_AUTOREPEAT: 16}, external_binding_name_for_action: String},
    {ActionMode: {NONE: 0, NORMAL: 1, POPUP: 128}}, clutter, spawn, glib, {WrapMode: {WORD_CHAR: 2}, EllipsizeMode: {NONE: 0}});
const button = new Button();
button.menu = {isOpen: false};
button._file = Gio.File.new_for_path('/isolated/state/model_status_bar.json');
button._queueRefresh = () => {};
const inputMessages = [];
button._sendTaskbarInput = message => inputMessages.push(message);
button._agentMenuItem = (agent, provider, count, track) => {
    const label = {text: agent.title, visible: true, width: 150};
    const actors = ['phase', label, 'branch'];
    const content = new Stack();
    const row = {
        insert_child_at_index: (entry, index) => actors.splice(index, 0, entry),
        get_children: () => actors,
        get_parent: () => content,
    };
    content.add_child(row);
    label.get_parent = () => row;
    return {agent, provider, count, track, reactive: true, add_style_class_name: () => {},
        _amsTitle: label, actors, destroy() { this.parent.children = this.parent.children.filter(child => child !== this); }};
};
const cell = {hover: true, connect: () => 1, disconnect: () => {}};
const agent = {title: 'Monitor task placement', project_tag: 'ACC', branch: 'master', phase: 'DONE', note_id: '123'};
const provider = {kind: 'codex'};
button._syncTaskHover(cell, agent, provider, 3);
check(popups.length === 1 && popups[0].visible, 'hover opens a separate box');
check(popups[0].anchor === cell && popups[0].alignment === 0.5, 'box anchors to the task cell, independent of cursor');
check(popups[0].side === 3 && popups[0].chrome, 'bottom arrow puts box above taskbar using Shell chrome');
check((popups[0].child.children?.at(-1) ?? popups[0].child).agent === agent && (popups[0].child.children?.at(-1) ?? popups[0].child).provider === provider, 'hover uses the same colored task details');
check((popups[0].child.children?.at(-1) ?? popups[0].child).track === false && (popups[0].child.children?.at(-1) ?? popups[0].child).reactive === false, 'preview does not register interactive menu rows');
cell.hover = false;
button._syncTaskHover(cell, agent, provider, 3);
runTimers();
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
const registered = {...agent, session_id: 'exact-session', tmux_name: 'acc-exact', windowSequence: 21};
const previousFile = button._file;
const documents = {
    'session_review_stats.json': {
        'acc-other': {paths: ['/task'], commits: 99},
    },
    'agent_status_snapshot.json': {by_tmux: {
        'acc-other': {worktree_unpushed: 99},
        'acc-exact': {worktree_unpushed: 7, review_worktrees: ['/task']},
    }},
};
const pendingReads = [];
let deferReads = false;
button._file = {get_parent: () => ({get_child: name => ({
    load_contents_async: (_, done) => {
        const finish = () => done({
            load_contents_finish: () => [true, new TextEncoder().encode(JSON.stringify(documents[name]))],
        }, {});
        if (deferReads)
            pendingReads.push(finish);
        else
            finish();
    },
})})};
cell.hover = true;
for (const [summary, expected, unpushed = 7] of [
    [null, undefined, 0],
    [{paths: ['/task'], commits: 1, additions: 2, deletions: 0}, '+2 -0', 0],
    [{paths: ['/task'], commits: 3, additions: 42, deletions: 8}, '↑7 · +42 -8'],
    [{paths: ['/task'], commits: 1}, '↑7'],
    [{paths: ['/task'], commits: 0, additions: 0, deletions: 0}, '↑7'],
    [{paths: ['/task'], commits: 0, additions: 0, deletions: 0}, undefined, 0],
    [{paths: ['/task'], commits: 0, additions: -1, deletions: 2}, '↑7'],
    [{paths: ['/previous'], commits: 5, additions: 9, deletions: 1}, '↑7'],
]) {
    documents['agent_status_snapshot.json'].by_tmux['acc-exact'] = {
        worktree_unpushed: unpushed, review_worktrees: summary ? ['/task'] : [],
    };
    documents['session_review_stats.json']['acc-exact'] = summary;
    button._syncTaskHover(cell, registered, provider, 3);
    const detailRows = button._taskHoverItem._amsTitle.get_parent().get_parent().children;
    const statsLabel = detailRows.at(-1);
    const shown = statsLabel.visible === false ? (statsLabel.text || undefined) : statsLabel.text;
    check(shown === expected, `window review with ${unpushed} outgoing should show ${expected}`);
}
deferReads = true;
const hoverStats = () => button._taskHoverItem._amsTitle.get_parent().get_parent().children.at(-1).text;
documents['session_review_stats.json']['acc-exact'] = {paths: ['/task'], additions: 42, deletions: 8};
button._syncTaskHover(cell, registered, provider, 3);
pendingReads.shift()();
pendingReads.shift()();
check(hoverStats() === '↑7 · +42 -8', 'complete delayed hover');
documents['session_review_stats.json']['acc-exact'] = {paths: ['/task'], additions: 0, deletions: 0};
button._syncTaskHover(cell, registered, provider, 3);
check(hoverStats() === '↑7 · +42 -8', 'refresh must not collapse the stats row');
pendingReads.shift()();
check(hoverStats() === '↑7 · +42 -8', 'refresh must not flash an arrow alone');
pendingReads.shift()();
check(hoverStats() === '↑7', 'replace totals together after review');
button._syncTaskHover(cell, registered, provider, 3);
pendingReads.shift()();
button._syncTaskHover(cell, {...registered, tmux_name: 'acc-other'}, provider, 3);
check(!hoverStats(), 'a different terminal never inherits the prior totals');
pendingReads.shift()();
check(!hoverStats(), 'a late review result cannot populate a different terminal');
pendingReads.shift()();
check(hoverStats() === '↑99', 'new terminal displays its own count');
button._file = previousFile;
check(actions.size === 1, 'a registered hover owns one accelerator handler');
const trigger = shortcut => actions.get('accelerator-activated')(display, accelerators.get(shortcut));
const f2 = () => trigger('F2');
check([...accelerators.keys()].includes('<Super>F2') && [...accelerators.keys()].includes('F3'),
    'the hovered tile owns Super+F2 and committed review F3');
const key = (symbol, state = 0) => stageSignals.get('captured-event')(stage,
    {type: () => clutter.EventType.KEY_PRESS, get_key_symbol: () => symbol, get_state: () => state});
const altKey = symbol => key(symbol, clutter.ModifierType.MOD1_MASK);
check(JSON.parse(inputMessages.at(-1).split('\n')[1]).session_id === 'exact-session',
    'Phrase Automation receives the exact hovered session regardless of window focus');
trigger('F3');
check(inputMessages.at(-1) === '123', 'F3 requests committed review of the hovered task');
trigger('<Super><Shift>F2');
check(focused.text === '', 'Super+Shift+F2 opens an empty rename draft');
key(clutter.KEY_Escape);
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
check((hover.child.children?.at(-1) ?? hover.child).actors[0] === 'phase' && (hover.child.children?.at(-1) ?? hover.child).actors[1] === focused &&
    (hover.child.children?.at(-1) ?? hover.child).actors.at(-1) === 'branch' && !(hover.child.children?.at(-1) ?? hover.child)._amsTitle.visible,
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
    JSON.stringify(launches[0].state) === JSON.stringify(['ACC_TRACKER_STATE_DIR', '/isolated/state', true]),
    'save forwards the exact hovered session and draft to the public rename command with the matching state directory');
check(!hover.destroyed && hover.visible && (hover.child.children?.at(-1) ?? hover.child)._amsTitle.visible &&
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
check((hover.child.children?.at(-1) ?? hover.child)._amsTitle.text === nextTitle && !hover.destroyed, 'the saved title appears in place');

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
check(inputMessages.at(-1) === 'hover\nnull', 'teardown clears Phrase Automation targeting');

button._syncTaskHover(cell, agent, provider, 3);
check(actions.size === 0 && launches.length === 3, 'unregistered tiles do not intercept F2');

// Category reconfiguration: Alt+1..9 row below the rename entry, pick
// forwarded as --category, chosen category flashed at the popup top-left.
cell.hover = true;
exitOk = true;
button._syncTaskHover(cell, registered, provider, 3);
f2();
const titleLabel = popups.at(-1).child.children.at(-1)._amsTitle;
const renameRow = titleLabel.get_parent();
const renameContent = renameRow.get_parent();
const categoryBox = renameContent.children.at(-1);
check(categoryBox !== renameRow && categoryBox.children.length === 2,
    'the category row and AI hint sit below the rename entry');
const [pickerRow, categoryHint] = categoryBox.children;
check(pickerRow.children.length === 10 && pickerRow.children[0].text === 'Alt+1 feature' &&
    pickerRow.children[1].text === 'Alt+2 bugfix' && pickerRow.children[8].text === 'Alt+9 other' &&
    pickerRow.children[9].text === 'performance',
    'all ten categories are listed; the first nine carry their Alt+number hotkey and the tenth renders bare');
check(pickerRow.children[1].style.includes('#f87171'), 'category hotkeys use the shared palette colors');
check(categoryHint.text.includes('AI picks'), 'the hint says the AI picks the category when none is selected');
check(altKey(clutter.KEY_2) === clutter.EVENT_STOP, 'Alt+2 is consumed by the category picker');
check(pickerRow.children[1].classes.has('ams-task-category-selected') &&
    !pickerRow.children[0].classes.has('ams-task-category-selected'), 'the picked hotkey is highlighted');
check(altKey(clutter.KEY_2) === clutter.EVENT_STOP && !pickerRow.children[1].classes.has('ams-task-category-selected'),
    'pressing the same Alt+number again clears the pick');
altKey(clutter.KEY_2);
focused.text = '- Categorized café';
key(clutter.KEY_Return);
check(JSON.stringify(launches.at(-1).argv.slice(1)) === JSON.stringify(
    ['sessions', 'rename', '--category', 'bugfix', '--', 'exact-session', '- Categorized café']),
    'the Alt+2 pick is forwarded to the rename command as --category bugfix');
const pickedNotice = popups.at(-1).child.children[0];
check(pickedNotice?.classes?.has('ams-task-category-notice') && pickedNotice.text === 'Category: bugfix',
    'the picked category flashes at the popup top-left');
runTimers();
check(pickedNotice.destroyed, 'the category notice disappears after a moment');
check(renameContent.children.at(-1) !== categoryBox || categoryBox.destroyed, 'the category row leaves with the editor');

f2();
focused.text = 'Plain rename';
key(clutter.KEY_Return);
check(!launches.at(-1).argv.includes('--category'), 'no Alt+number sends no --category (the AI classifies)');
const aiNotice = popups.at(-1).child.children[0];
check(aiNotice?.classes?.has('ams-task-category-notice') && aiNotice.text === 'AI picked: feature',
    'the AI-chosen category reported on stdout flashes at the popup top-left');
runTimers();
check(aiNotice.destroyed, 'the AI notice disappears after a moment');

f2();
focused.text = 'largest bugfix ever';
key(clutter.KEY_Return);
check(!launches.at(-1).argv.includes('--category'), 'a title naming a category still sends no --category');
const titleNotice = popups.at(-1).child.children[0];
check(titleNotice?.classes?.has('ams-task-category-notice') &&
    titleNotice.text === 'Category: bugfix (from the new title)',
    'a category word in the new title flashes as a title pick, not an AI guess');
runTimers();
check(titleNotice.destroyed, 'the title-source notice disappears after a moment');
button._hideTaskHover();
check(actions.size + stageSignals.size + grabs.size === 0, 'category editor teardown releases keys and modal');
print('PASS: hover F2, inline title slot, save, cancellation, rejection and cleanup.');

const detail = button._agentMenuItem(registered, provider, 3, false);
const inlineCell = {...cell, hover: true, _amsRecoveryDetail: detail};
const popupCount = popups.length;
const recoveryHost = {reactive: true};
button._panelRecoveryPopup = recoveryHost;
button._syncTaskHover(inlineCell, registered, provider, 3);
check(popups.length === popupCount && actions.size === 1,
    'hovering hidden details retains the existing workspace popup and exposes F2');
f2();
check(!detail._amsTitle.visible && focused.text === registered.title,
    'F2 edits the visible recovery row itself');
key(clutter.KEY_Escape);
check(detail._amsTitle.visible && recoveryHost.reactive && grabs.size === 0,
    'cancelling an inline rename restores the title and keeps the recovery popup interactive');
button._hideTaskHover();
check(actions.size === 0, 'leaving the recovery row releases the rename accelerator');

// Exercise entry, modifier transitions, history responses and session replacement.
const fullPrompt = 'First line with <markup> and    spacing\n' + 'Long second line '.repeat(200) + 'END';
const tick = runTimers;
const reply = (request, prompts, images) => request.complete({
    get_successful: () => true,
    communicate_utf8_finish: () => [true, JSON.stringify({
        prompts, prompt_images: images, turns: [{role: 'agent', text: 'Assistant reply'}],
    })],
}, {});
const first = {...cell, hover: true};
const second = {...cell, hover: true};
button._syncTaskHover(first, registered, provider, 3);
check(timers.size === 1 && history.length === 0, 'ordinary hover does not read prompt history');
modifiers = clutter.ModifierType.MOD4_MASK;
tick();
check(history[0]?.argv.slice(1).join(' ') === 'prompt-history --session-id exact-session --json',
    'Super queries console history by hovered session id');
reply(history[0], ['First\n  prompt', 'Middle one', 'Middle two', fullPrompt]);
const expanded = popups.at(-1).child;
const [earliest, separator, latest] = expanded.children[0].child.children;
check(earliest.text === 'First\n  prompt' && latest?.text === fullPrompt &&
    expanded.children.at(-1).agent === registered, 'full prompts surround a separate label above ordinary details');
check(separator.text === '... 2 ...' && separator.style_class === 'ams-task-hover-prompt-separator',
    'multiple intervening prompts use the compact count label');
check(/\.ams-task-hover-prompt-separator\s*\{[^}]*color:\s*#aaa;[^}]*font-size:\s*0\.9em;/s.test(css),
    'the count label is grey and one tenth smaller than the prompt text');
const promptView = expanded.children[0];
button._syncTaskHover(first, {...registered, title: 'Updated'}, provider, 3);
check(expanded.children[0] === promptView && history.length === 1,
    'status refresh preserves the shown prompt and its scroll position');
modifiers = 0;
tick();
check(promptView.destroyed, 'releasing Super removes the prompt');

modifiers = clutter.ModifierType.SUPER_MASK;
tick();
button._syncTaskHover(second, {...registered, session_id: 'other-id'}, provider, 3);
check(history.at(-1)?.argv[3] === 'other-id', 'hovering another session with Super held loads its history');
reply(history[1], ['stale result']);
reply(history.at(-1), ['First for second session', 'Skipped', 'Current session']);
check(popups.at(-1).child.children[0].child.children.map(label => label.text).join('\n') ===
    'First for second session\n... 1 ...\nCurrent session',
    'a late history response cannot populate another session');
modifiers = 0;
tick();
modifiers = clutter.ModifierType.MOD4_MASK;
tick();
reply(history.at(-1), ['First', 'Latest']);
check(popups.at(-1).child.children[0].child.children.map(label => label.text).join('\n') === 'First\n...\nLatest',
    'two adjacent prompts use a plain ellipsis');
modifiers = 0;
tick();
modifiers = clutter.ModifierType.MOD4_MASK;
tick();
reply(history.at(-1), [fullPrompt]);
const onePrompt = popups.at(-1).child.children[0].child.children;
check(onePrompt.length === 1 && onePrompt[0].text === fullPrompt, 'a one-prompt session shows its full text once');
const historyBeforeShift = history.length;
modifiers = clutter.ModifierType.MOD4_MASK | clutter.ModifierType.SHIFT_MASK;
tick();
check(!button._taskPromptPreview.held, 'adding Shift hides the prompt preview');
modifiers = clutter.ModifierType.SUPER_MASK | clutter.ModifierType.SHIFT_MASK;
tick();
check(history.length === historyBeforeShift, 'Super with Shift never requests prompt history');
modifiers = clutter.ModifierType.MOD4_MASK;
tick();
check(history.length === historyBeforeShift + 1, 'releasing Shift restores the Super preview');
// Images follow their own prompt, and a click opens the file; missing files are skipped.
const openedImages = [];
globalThis.GdkPixbuf = {Pixbuf: {get_file_info: path => path === '/gone.png' ? [null, 0, 0] : [{}, 800, 400]}};
spawn.File = {new_for_path: path => ({get_uri: () => `file://${path}`, read_async: () => {}})};
spawn.AppInfo = {launch_default_for_uri_async: uri => openedImages.push(uri)};
modifiers = 0;
tick();
modifiers = clutter.ModifierType.MOD4_MASK;
tick();
reply(history.at(-1), ['Look', 'Middle', 'Again'], [['/a.png', '/gone.png'], ['/middle.png'], ['/b.png']]);
const imageRows = popups.at(-1).child.children[0].child.children;
check(imageRows.length === 6 && imageRows[1].children.length === 1 && imageRows[3].children.length === 1 &&
    imageRows[5].children.length === 1,
    'end prompts and the skipped middle prompt each show their readable images');
imageRows[3].children[0].signals.clicked();
imageRows[5].children[0].signals.clicked();
check(openedImages.join() === 'file:///middle.png,file:///b.png', 'clicking a tile preview image opens it');
// Holding Ctrl with Super expands the tile preview to ~90% of the primary monitor without re-fetching history.
const historyBeforeCtrl = history.length;
topChrome.length = 0;
modifiers = clutter.ModifierType.MOD4_MASK | clutter.ModifierType.CONTROL_MASK;
tick();
check(history.length === historyBeforeCtrl, 'adding Ctrl while Super is held reuses the loaded prompt excerpt');
const expandedCard = topChrome.at(-1);
check(Boolean(expandedCard && !expandedCard.destroyed && expandedCard.width === 1800),
    'Ctrl+Super expands the tile preview to 90% of the primary monitor width');
check(expandedCard.style === 'max-height: 900px;',
    'Ctrl+Super caps the tile preview height at 90% of the primary monitor');
const expandedImage = expandedCard.child.children[1].children[0];
check(expandedImage.height > 200 && expandedImage.width === Math.round(expandedImage.height * 2),
    `Ctrl+Super scales prompt images past the 200px thumbnail cap while keeping aspect ratio (${expandedImage.width}x${expandedImage.height})`);
check(expandedCard.position[0] === 200 && expandedCard.position[1] >= 80,
    `Ctrl+Super centers the overlay on the primary monitor work area (${JSON.stringify(expandedCard.position)})`);
// Clicking inside the expanded overlay keeps hover open and opens the image.
const stageHandler = stageSignals.get('captured-event');
check(stageHandler(stage, {type: () => clutter.EventType.BUTTON_PRESS, actor: expandedImage}) === clutter.EVENT_PROPAGATE &&
    !expandedCard.destroyed, 'clicking an image in the expanded Ctrl+Super overlay keeps it open');
// Releasing Ctrl while keeping Super held returns to the compact tile preview.
modifiers = clutter.ModifierType.MOD4_MASK;
tick();
check(expandedCard.destroyed && !button._taskPromptPreview.expanded,
    'releasing Ctrl while Super stays held collapses back to the compact tile preview');
// Ctrl+Super+Shift hides the preview completely.
modifiers = clutter.ModifierType.MOD4_MASK | clutter.ModifierType.CONTROL_MASK | clutter.ModifierType.SHIFT_MASK;
tick();
check(!button._taskPromptPreview.held && !button._taskPromptPreview.overlay,
    'Ctrl+Super+Shift suppresses the expanded preview');
button._hideTaskHover();
check(timers.size === 0, 'leaving the tile removes its modifier poll');
modifiers = 0;
print('PASS: full latest user prompt, Super press/release, refresh and exact-session cleanup.');

// The journal and live outline index showed two Vibe windows in W5 with this exact title.
const sharedTitle = 'Fix workflow resize cap - agent_command_center_fix-workflow-resize-cap';
const sameTitleAgents = [
    {title: 'Fix workflow resize cap', kind: 'vibe', session_id: 'one', note_id: 'note-one'},
    {title: 'Fix workflow resize cap', kind: 'vibe', session_id: 'two', note_id: 'note-two'},
];
const sameTitleWindows = [
    {title: sharedTitle, workspace: 5, sequence: 10, x11Id: 0x920000b},
    {title: sharedTitle, workspace: 5, sequence: 6, x11Id: 0x880000b},
];
const outline = readWindowDisplayIds({load_contents: () => [true, new TextEncoder().encode(JSON.stringify({
    windows: [
        {note_id: 'note-one', number: 10, desktop: 4, x11_id: 0x920000b},
        {note_id: 'note-two', number: 6, desktop: 4, x11_id: 0x880000b},
    ],
}))]});
for (const windows of [sameTitleWindows, [...sameTitleWindows].reverse(), [sameTitleWindows[1]]]) {
    const scoped = scopePayloadToWindows({providers: [{kind: 'vibe', agents: sameTitleAgents}]},
        windows, new Map(), outline).providers.flatMap(group => group.agents);
    const actual = Object.fromEntries(scoped.map(row => [row.session_id, row.windowSequence]));
    check(actual.two === 6 && (windows.length === 1 ? actual.one === undefined : actual.one === 10),
        `outline identity must survive window order and closure: ${JSON.stringify(actual)}`);
}
print('PASS: two same-title Vibe sessions maintain distinct live window identities.');

const changedTitle = {...sameTitleAgents[1], title: 'Another task'};
const staleIndexPayload = {providers: [{kind: 'vibe', agents: [sameTitleAgents[0], changedTitle]}]};
const staleWindows = [sameTitleWindows[1], {title: 'Another task', workspace: 5, sequence: 12, x11Id: 99}];
const fallbackRows = scopePayloadToWindows(staleIndexPayload, staleWindows, new Map(), outline).providers[0].agents;
check(fallbackRows.find(row => row.session_id === 'two')?.windowSequence === 12 &&
    fallbackRows.find(row => row.session_id === 'one')?.windowSequence === 6,
    'a stale outline entry cannot reserve an unrelated terminal or block title matching');

// Click dismissal: the box stays open for clicks on itself or its tile and closes elsewhere.
const clickCell = {hover: true, connect: () => 1, disconnect: () => {}, contains: () => false};
const clickAgent = {...registered, session_id: 'click-session', tmux_name: 'acc-click'};
button._syncTaskHover(clickCell, clickAgent, provider, 3);
const hoverBox = popups.at(-1);
check(hoverBox.reactive === true && hoverBox.track_hover === true, 'the hover box itself is clickable');
check(source.includes('popup.reactive = true') && source.includes('popup.track_hover = true'),
    'the popup actor is reactive on its own (BoxPointer ctor params only reach the bin)');
const onStage = stageSignals.get('captured-event');
check(typeof onStage === 'function', 'an open hover box watches system-wide clicks');
const press = actor => onStage(stage, {type: () => clutter.EventType.BUTTON_PRESS, actor});
check(press(hoverBox) === clutter.EVENT_PROPAGATE && !hoverBox.destroyed, 'a click on the box keeps it open');
check(press(hoverBox.child) === clutter.EVENT_PROPAGATE && !hoverBox.destroyed, 'a click on box content keeps it open');
check(press(clickCell) === clutter.EVENT_PROPAGATE && !hoverBox.destroyed,
    'a ctrl/alt click on the owning tile keeps it open');
check(press({name: 'unrelated-window'}) === clutter.EVENT_PROPAGATE && hoverBox.destroyed,
    'any other click closes the box and still reaches the system');
check(stageSignals.size === 0, 'closing the box releases the click watcher');

button._syncTaskHover(clickCell, clickAgent, provider, 3);
const heldBox = popups.at(-1);
clickCell.hover = false;
button._syncTaskHover(clickCell, clickAgent, provider, 3);
check(!heldBox.destroyed, 'leaving the tile only defers the hide');
heldBox.hover = true;
heldBox.emit('notify::hover');
runTimers();
check(!heldBox.destroyed, 'pointer inside the box keeps it open');
heldBox.hover = false;
heldBox.emit('notify::hover');
runTimers();
check(heldBox.destroyed, 'leaving the box closes it after the grace period');
button._hideTaskHover();
print('PASS: clicks inside the hover box keep it open, any other click closes it.');

const jobs = {_indicator: {id: 'phrase-automation-jobs', label: '4 queued'}};
const jobsLabel = {get_parent: () => jobs};
const clickJobs = (actor, mouseButton, state = 0) => button._captureQueuedReview(stage, {
    actor, type: () => clutter.EventType.BUTTON_PRESS, get_button: () => mouseButton, get_state: () => state,
});
clutter.BUTTON_PRIMARY = 1;
clutter.BUTTON_SECONDARY = 3;
clutter.ModifierType.MOD1_MASK = 8;
clutter.ModifierType.MOD5_MASK = 128;
inputMessages.length = 0;
check(!clickJobs(jobsLabel, 1), 'left-click stays with the jobs menu');
check(!clickJobs({_indicator: {id: 'other', label: '4 queued'}}, 3), 'other icons retain right-click');
check(!clickJobs({_indicator: {id: jobs._indicator.id, label: '1 done'}}, 3), 'finished jobs retain their menu');
check(clickJobs(jobsLabel, 3), 'right-click on a queued label suppresses the expanding menu');
check(inputMessages.length === 1 && inputMessages[0] === 'review-queue', 'one batch request reaches the review socket');

const failedOnly = {_indicator: {id: 'phrase-automation-jobs', label: '19 failed'}};
const mixedJobs = {_indicator: {id: 'phrase-automation-jobs', label: '3 queued · 19 failed'}};
inputMessages.length = 0;
check(!clickJobs(jobsLabel, 3, clutter.ModifierType.MOD1_MASK), 'Alt+Right-click without failed jobs does not trigger review or clear');
check(clickJobs(failedOnly, 3, clutter.ModifierType.MOD1_MASK), 'Alt+Right-click on failed jobs clears them');
check(clickJobs(mixedJobs, 3, clutter.ModifierType.MOD5_MASK), 'Right-Alt+Right-click on mixed jobs clears failed');
check(clickJobs(mixedJobs, 1, clutter.ModifierType.MOD5_MASK), 'Right-Alt+Left-click on mixed jobs clears failed');
check(clickJobs(mixedJobs, 3, 0), 'plain Right-click on mixed jobs still opens review queue');
check(JSON.stringify(inputMessages) === JSON.stringify([
    'clear-failed-jobs', 'clear-failed-jobs', 'clear-failed-jobs', 'review-queue',
]), 'clear-failed-jobs and review-queue route distinctly');

{
    const taskGuide = (agent, visibility) => shortcutGuide(button, null, {
        _amsBar: {_amsAgent: agent}, _amsVisibility: visibility,
    })[1];
    const registered = {...agent, session_id: 'a', windowSequence: 4};
    button._guideSearchKey = 'Super+Shift+K';
    const normal = taskGuide(registered, 'Hide');
    for (const key of ['Click', 'Ctrl+Click', 'Hide', 'Alt+Click', 'Right-click', 'Super', 'Wheel',
        'F2', 'Shift+F2', 'F3', 'F4', 'F5', 'F6', 'F7', 'F8', 'F9', 'F10', 'F11', 'F12'])
        check(normal.includes(key), key);
    for (const hint of ['Ctrl+F1   Commands', 'Alt+F1   Active harness', 'Ctrl+Super+← ↑ ↓ →',
        'Ctrl+Super+1…0', 'Shift+Ctrl+Super+1…0', 'Super+§', 'Super+S', 'Super+Shift+K', 'Super+F', 'Rate-limited']) {
        for (const visibility of ['Hide', 'Restore', null])
            check(taskGuide(registered, visibility).includes(hint), hint);
    }
    check(!taskGuide(agent, 'Hide').includes('Ctrl+F1'), 'no console guide for unrelated tiles');
    check(taskGuide(registered, 'Restore').includes('Restore'), 'recovery action');
    check(!taskGuide(registered, null).includes('Ctrl+Click'), 'search and questions cannot hide');
    check(!/Alt\+Click|F2|F8/.test(taskGuide(agent, 'Hide')), 'no registered shortcuts');
    const cx = {reactive: true}, other = {reactive: true, _failoverTag: 'AG1'};
    const quota = {_segments: new Map([['ag', other]]), _codexTiles: new Map([['1', cx], ['2', {}]]),
        _blockedCodexAccounts: new Set(), menu: {}, contains: () => true};
    const quotaText = actor => shortcutGuide(button, quota, actor)[1];
    check(/priority/.test(quotaText(cx)) && /account/.test(quotaText(cx)), 'CX actions');
    quota._blockedCodexAccounts.add('2');
    check(!quotaText(cx).includes('Cycle account'), 'single eligible login');
    check(!quotaText(other).includes('priority') && quotaText(other).includes('Super+Alt+Click'), 'provider');
    other.reactive = false;
    check(quotaText(other) === 'Right-click   Usage details', 'details only');
    quota._blockedCodexAccounts.add('1');
    check(quotaText(cx) === 'Right-click   Usage details', 'blocked CX');
    button._searchPopup = {};
    check(taskGuide(registered, null).includes('Enter'), 'search navigation');
    check(shortcutGuide(button, null, jobsLabel)[1].includes('Review queue'), 'queued actions');
    check(!shortcutGuide(button, null, jobsLabel)[1].includes('Clear failed'), 'no clear hint without failed jobs');
    check(shortcutGuide(button, null, mixedJobs)[1].includes('Alt+Right-click   Clear failed'), 'failed clear hint');
    check(shortcutGuide(button, null, failedOnly)[1].includes('Alt+Right-click   Clear failed') &&
        !shortcutGuide(button, null, failedOnly)[1].includes('Review queue'), 'failed-only hint');
    button._muteButton = {accessible_name: 'Unmute ACC announcements'};
    check(shortcutGuide(button, null, button._muteButton)[1].includes('Unmute'), 'bell state');
    check(shortcutGuide(button, null, null) === null, 'off panel');
}

{
    const guide = new Guide();
    guide._button = button;
    button._searchPopup = null;
    button._panelProgressPayload = {providers: [{agents: [
        {title: 'Same', windowSequence: 4, session_id: 'focused'},
        {title: 'Same', windowSequence: 7, session_id: 'hovered', tmux_name: 'acc-b'},
    ]}]};
    let sequence = 7;
    const windowActor = {mapped: true, meta_window: {
        get_stable_sequence: () => sequence, showing_on_its_workspace: () => true,
        get_frame_rect: () => ({x: 0, y: 0, width: 1200, height: 800}),
    }, get_transformed_position: () => [0, 0], get_transformed_size: () => [1200, 800]};
    stage.windows = [windowActor];
    let picked = {get_parent: () => windowActor};
    stage.get_actor_at_pos = () => picked;
    clutter.PickMode = {REACTIVE: 1};
    main.panel = {statusArea: {}};
    main.uiGroup = {get_last_child: () => guide._shortcutLabel};
    main.layoutManager.findMonitorForActor = () => ({x: 0, y: 0, width: 1200, height: 800});
    main.layoutManager.addTopChrome = label => Object.assign(label, {
        show: () => { label.visible = true; }, hide: () => { label.visible = false; },
        destroy: () => { label.destroyed = true; },
        get_preferred_width: () => [0, 400], get_preferred_height: () => [0, 500],
        set_position: (x, y) => { label.position = [x, y]; },
    });
    guide._setGuideHeld(true);
    const label = guide._shortcutLabel;
    check(label.visible && label.text.includes('F3') && label.text.includes('Ctrl+Super+←'),
        'Right Ctrl over the actual terminal shows its guide');
    const [x, y] = label.position;
    check(x >= 0 && x <= 800 && y >= 0 && y <= 300, 'guide fits over maximized window');
    picked = stage;
    sequence = 4;
    timers.get(guide._guideTimer)();
    check(label.visible && !label.text.includes('F3'), 'X11 stage pick follows exact window');
    stage.windows.push({...windowActor, meta_window: {...windowActor.meta_window,
        get_stable_sequence: () => 9}});
    timers.get(guide._guideTimer)();
    check(!label.visible, 'unrelated foreground window blocks the terminal');
    stage.windows.pop();
    sequence = 9;
    timers.get(guide._guideTimer)();
    check(!label.visible, 'untracked window hides guide');
    guide._setGuideHeld(false);
    check(label.destroyed && !guide._guideTimer, 'release clears guide');
}

{
    const guide = new Guide();
    guide._button = button;
    button._searchPopup = null;
    button._panelProgressPayload = {providers: [{agents: [
        {title: 'Tracked', windowSequence: 7, session_id: 'tracked-session', tmux_name: 'acc-t'},
    ]}]};
    const makeWindow = (seq, wmClass, pid, frame) => ({
        mapped: true,
        meta_window: {
            get_stable_sequence: () => seq,
            get_wm_class: () => wmClass,
            get_wm_class_instance: () => wmClass,
            get_pid: () => pid,
            showing_on_its_workspace: () => true,
            get_frame_rect: () => frame,
        },
        get_transformed_position: () => [frame.x, frame.y],
        get_transformed_size: () => [frame.width, frame.height],
    });
    const kittyHovered = makeWindow(11, 'kitty', 4242, {x: 0, y: 0, width: 1000, height: 600});
    const kittyFocused = makeWindow(12, 'kitty', 5151, {x: 100, y: 50, width: 900, height: 500});
    const trackedKitty = makeWindow(7, 'kitty', 7777, {x: 0, y: 0, width: 1000, height: 600});
    const otherWindow = makeWindow(13, 'firefox', 9999, {x: 0, y: 0, width: 1000, height: 600});
    stage.windows = [kittyHovered];
    display.focus_window = null;
    let picked = {get_parent: () => kittyHovered};
    stage.get_actor_at_pos = () => picked;
    clutter.PickMode = {REACTIVE: 1};
    main.panel = {statusArea: {}};
    main.uiGroup = {get_last_child: () => guide._shortcutLabel};
    main.layoutManager.findMonitorForActor = () => ({x: 0, y: 0, width: 1200, height: 800});
    main.layoutManager.addTopChrome = label => Object.assign(label, {
        show: () => { label.visible = true; }, hide: () => { label.visible = false; },
        destroy: () => { label.destroyed = true; },
        get_preferred_width: () => [0, 420], get_preferred_height: () => [0, 300],
        set_position: (x, y) => { label.position = [x, y]; },
    });

    kittyGuides.length = 0;
    guide._setGuideHeld(true);
    const label = guide._shortcutLabel;
    check(kittyGuides.length === 1 && kittyGuides[0].argv.slice(1).join(' ') === 'kitty-guide --pid 4242',
        'Right Ctrl over untracked Kitty window queries kitty-guide with its PID');
    timers.get(guide._guideTimer)();
    check(kittyGuides.length === 1, 'holding Right Ctrl on the same Kitty window does not re-spawn kitty-guide');
    kittyGuides[0].complete({
        get_successful: () => true,
        communicate_utf8_finish: () => [true, 'cx1 — Codex · account 1\nModels & reasoning efforts\n  -gpt-6.3-astra [l/m/h/xh/max]\n', ''],
    }, {});
    check(label.visible && label.text.includes('cx1 — Codex') && label.text.includes('-gpt-6.3-astra'),
        'kitty-guide response displays launcher models and efforts tooltip');

    // Empty kitty-guide output (plain shell prompt) hides the tooltip.
    stage.windows = [kittyFocused];
    picked = {get_parent: () => kittyFocused};
    timers.get(guide._guideTimer)();
    check(kittyGuides.length === 2 && kittyGuides[1].argv.slice(1).join(' ') === 'kitty-guide --pid 5151',
        'moving to another Kitty window queries its PID');
    kittyGuides[1].complete({
        get_successful: () => true,
        communicate_utf8_finish: () => [true, '', ''],
    }, {});
    check(!label.visible, 'empty kitty-guide output keeps tooltip hidden');

    // Focused untracked Kitty window fallback when pointer is over an unrelated window.
    stage.windows = [kittyHovered, otherWindow];
    picked = {get_parent: () => otherWindow};
    display.focus_window = kittyHovered.meta_window;
    timers.get(guide._guideTimer)();
    check(kittyGuides.length === 3 && kittyGuides[2].argv.slice(1).join(' ') === 'kitty-guide --pid 4242',
        'focused untracked Kitty window shows launcher tooltip even when pointer is elsewhere');
    kittyGuides[2].complete({
        get_successful: () => true,
        communicate_utf8_finish: () => [true, 'va2 — Mistral Vibe\n  -ml4 [l/m/h]\n', ''],
    }, {});
    check(label.visible && label.text.includes('va2 — Mistral Vibe'),
        'focused Kitty tooltip renders over the focused Kitty window');

    // Tracked ACC agent Kitty window keeps its existing shortcut guide without calling kitty-guide.
    stage.windows = [trackedKitty];
    picked = {get_parent: () => trackedKitty};
    display.focus_window = trackedKitty.meta_window;
    timers.get(guide._guideTimer)();
    check(kittyGuides.length === 3 && label.visible && label.text.includes('On the taskbar tile'),
        'tracked ACC agent Kitty window preserves its shortcut guide');

    // Releasing Right Ctrl discards an in-flight kitty-guide callback cleanly.
    stage.windows = [kittyHovered];
    picked = {get_parent: () => kittyHovered};
    display.focus_window = kittyHovered.meta_window;
    timers.get(guide._guideTimer)();
    check(kittyGuides.length === 4, 'switching back starts a fresh kitty-guide query');
    guide._setGuideHeld(false);
    kittyGuides[3].complete({
        get_successful: () => true,
        communicate_utf8_finish: () => [true, 'stale tooltip', ''],
    }, {});
    check(label.destroyed && !guide._shortcutLabel, 'releasing Right Ctrl ignores stale kitty-guide callbacks');
    display.focus_window = null;
}

// Focused CLI window SuperPromptPreview: Super compact card vs Ctrl+Super 90% primary-monitor expansion.
{
    let monotonicUs = 1_000_000;
    const prevMonotonic = glib.get_monotonic_time;
    glib.get_monotonic_time = () => monotonicUs;
    main.overview = {visible: false};
    const prevAddTopChrome = main.layoutManager.addTopChrome;
    const superCards = [];
    main.layoutManager.addTopChrome = (actor, options) => {
        actor.topChrome = options ?? true;
        superCards.push(actor);
    };
    const prevGetWorkArea = main.layoutManager.getWorkAreaForMonitor;
    main.layoutManager.getWorkAreaForMonitor = index => index === 1
        ? {x: 100, y: 80, width: 2000, height: 970}
        : {x: 0, y: 0, width: 1200, height: 800};
    const focusedWin = {
        get_stable_sequence: () => 7,
        get_monitor: () => 0,
        get_frame_rect: () => ({x: 50, y: 40, width: 900, height: 600}),
    };
    const focusedActor = {mapped: true, meta_window: focusedWin};
    stage.windows = [focusedActor];
    display.focus_window = focusedWin;
    button._panelProgressPayload = {providers: [{agents: [
        {title: 'Tracked', windowSequence: 7, session_id: 'focused-cli', tmux_name: 'acc-f'},
    ]}]};
    const preview = new SuperPrompt(button);
    const runPreviewPoll = () => timers.get(preview._poll)();
    // Initial poll loads history on focus.
    runPreviewPoll();
    const focusedHistory = history.at(-1);
    check(focusedHistory.argv.includes('focused-cli'), 'SuperPromptPreview loads focused CLI prompt history');
    reply(focusedHistory, ['Look at image'], [['/focused.png']]);

    // Hold Super alone past 150ms -> compact card over focused window on monitor 0.
    modifiers = clutter.ModifierType.MOD4_MASK;
    runPreviewPoll();
    monotonicUs += 200_000;
    runPreviewPoll();
    const compactCard = superCards.at(-1);
    check(Boolean(compactCard && !compactCard.destroyed && compactCard.width === 780),
        'Super alone shows compact card (780px) over focused CLI window');
    const compactImage = compactCard.child.children[1].children[0];
    check(compactImage.height === 200, `Super alone caps image height at 200px (${compactImage.width}x${compactImage.height})`);

    // Add Ctrl while Super stays held -> 90% primary monitor card with expanded image.
    modifiers = clutter.ModifierType.MOD4_MASK | clutter.ModifierType.CONTROL_MASK;
    runPreviewPoll();
    const fullCard = superCards.at(-1);
    check(compactCard.destroyed && fullCard && !fullCard.destroyed && fullCard.width === 1800,
        'Ctrl+Super on focused CLI window expands card to 90% of primary monitor width');
    check(fullCard.style === 'max-height: 900px;',
        'Ctrl+Super on focused CLI window caps card height at 90% of primary monitor');
    const fullImage = fullCard.child.children[1].children[0];
    check(fullImage.height > 200 && fullImage.width === Math.round(fullImage.height * 2),
        `Ctrl+Super on focused CLI window scales image past 200px while keeping aspect ratio (${fullImage.width}x${fullImage.height})`);
    check(fullCard.position[0] === 200 && fullCard.position[1] >= 80,
        `Ctrl+Super on focused CLI window centers card on primary monitor (${JSON.stringify(fullCard.position)})`);

    // Release Ctrl while Super stays held -> collapses back to compact card.
    modifiers = clutter.ModifierType.MOD4_MASK;
    runPreviewPoll();
    check(fullCard.destroyed && superCards.at(-1).width === 780,
        'releasing Ctrl on focused CLI window restores compact card');

    // Ctrl+Super+Shift hides the card.
    modifiers = clutter.ModifierType.MOD4_MASK | clutter.ModifierType.CONTROL_MASK | clutter.ModifierType.SHIFT_MASK;
    runPreviewPoll();
    check(superCards.at(-1).destroyed, 'Ctrl+Super+Shift hides focused CLI preview');

    // Cleanup.
    modifiers = 0;
    preview.destroy();
    display.focus_window = null;
    glib.get_monotonic_time = prevMonotonic;
    main.layoutManager.addTopChrome = prevAddTopChrome;
    main.layoutManager.getWorkAreaForMonitor = prevGetWorkArea;
    print('PASS: focused CLI SuperPromptPreview Ctrl+Super 90% expansion and collapse.');
}
