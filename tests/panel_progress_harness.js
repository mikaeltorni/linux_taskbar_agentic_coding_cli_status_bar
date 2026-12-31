// Shared harness for the panel_progress scenario suites: extension module
// loader, actor stubs, owner extraction and the initial button fixture.
// Evaluated together with the scenario siblings by tests/panel_progress.js.

// Run the real taskbar rendering owners under gjs with isolated actor stubs.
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
}).join('\n');
/** Extract a JavaScript owner for isolated execution.
 * Parameters: name - function or method name; method - whether it is a class method.
 * Returns: the declaration, adapting prototype callbacks for the isolated fixture object.
 */
function declaration(name, method = false) {
    print(`name=${name} method=${method}`);
    const marker = method ? `\n    ${name}(` : `\nfunction ${name}(`;
    const callbackMarker = method ? `\nAccModelStatusButton.prototype.${name} = function (` : `\nconst ${name} = (`;
    const callback = source.indexOf(marker) < 0;
    const start = source.indexOf(callback ? callbackMarker : marker);
    if (start < 0)
        throw Error(`Missing public rendering owner ${name}`);
    let depth = 0;
    for (let i = source.indexOf('{', start); i < source.length; i++) {
        if (source[i] === '{') depth++;
        if (source[i] === '}' && --depth === 0) {
            let result = source.slice(start + 1, i + 1);
            // The fixture object calls extracted class callbacks as dynamic methods.
            if (method && callback)
                result = result.replace(`AccModelStatusButton.prototype.${name} = function (`, `${name}(`);
            print(result);
            return result;
        }
    }
    throw Error(`Unbalanced declaration ${name}`);
}

class Actor {
    /** Store actor properties without connecting to a desktop.
     * Parameters: this - mock actor; options - construction properties.
     * Returns: undefined.
     */
    constructor(options = {}) {
        print(`this=${this} options=${JSON.stringify(options)}`);
        Object.assign(this, options);
        this.children = [];
        this.draws = [];
        this.strokes = [];
        this.repaints = 0;
        print(undefined);
    }
    grab_key_focus = () => { this.focused = true; };
    clutter_text = {
        use_markup: false,
        markup: null,
        set_markup: markup => {
            this.clutter_text.use_markup = true;
            this.clutter_text.markup = markup;
            this.text = String(markup).replace(/<[^>]*>/g, '');
        },
    };
    get_stage = () => null;
    set_size = (width, height) => { this.width = width; this.height = height; };
    set_style = style => { this.style = style; };
    add_child = child => { child._parent = this; this.children.push(child); };
    remove_child = child => {
        // An actor leaving the stage loses hover throughout its subtree.
        const pending = [child];
        while (pending.length) {
            const actor = pending.pop();
            actor.hover = false;
            actor.stageDetachments = (actor.stageDetachments || 0) + 1;
            pending.push(...actor.children);
        }
        child._parent = null;
        this.children = this.children.filter(item => item !== child);
    };
    set_child_above_sibling = (child, sibling) => {
        child.restackings = (child.restackings || 0) + 1;
        this.children = this.children.filter(item => item !== child);
        const position = sibling ? this.children.indexOf(sibling) + 1 : this.children.length;
        this.children.splice(position, 0, child);
    };
    set_child_below_sibling = (child, sibling) => {
        child.restackings = (child.restackings || 0) + 1;
        this.children = this.children.filter(item => item !== child);
        const position = sibling ? this.children.indexOf(sibling) : 0;
        this.children.splice(position, 0, child);
    };
    get_parent = () => this._parent || null;
    get_children = () => this.children;
    contains = target => target === this || this.children.some(child => child.contains(target));
    set_position = (x, y) => { this.x = x; this.y = y; };
    get_preferred_height = () => [30, 30];
    add_style_pseudo_class = name => { this.pseudoClass = name; };
    remove_style_pseudo_class = name => { if (this.pseudoClass === name) this.pseudoClass = null; };
    add_style_class_name = name => { this.styles = [...(this.styles || []), name]; };
    remove_style_class_name = name => { this.styles = (this.styles || []).filter(style => style !== name); };
    destroy_all_children = () => { this.children.forEach(child => child.destroy()); this.children = []; };
    /** Destroy the isolated mock actor.
     * Parameters: this - mock actor receiver.
     * Returns: undefined.
     */
    destroy() {
        print(`this=${this}`);
        this.destroy_all_children();
        this._parent?.remove_child(this);
        this.destroyed = true;
        this.destroySignal?.(this);
        print(undefined);
    }
    connect = (signal, callback) => { this[signal === 'destroy' ? 'destroySignal' : signal] = callback; return 1; };
    queue_repaint = () => { this.repaints++; this.repaint?.(this); };
    get_surface_size = () => [this.width, this.height];
    get_context = () => ({
        selectFontFace: () => {}, setFontSize: () => {},
        textExtents: text => ({width: text.length * 5, xBearing: 0}),
        showText: text => this.draws.push({text, x: this.start[0], color: this.color}),
        setSourceRGBA: (...rgb) => { this.color = rgb; },
        rectangle: (...rect) => this.draws.push({rect, color: this.color}),
        arc: (...arc) => this.draws.push({arc, color: this.color}),
        fill: () => {}, $dispose: () => {},
        setLineWidth: width => { this.lineWidth = width; },
        setLineCap: cap => { this.lineCap = cap; },
        setOperator: operator => { this.operator = operator; },
        setDash: (dash, offset) => { this.dash = dash; },
        moveTo: (...point) => { this.start = point; },
        lineTo: (...point) => { this.end = point; },
        stroke: () => { this.stroked = true; this.strokes.push({rect: this.draws.at(-1)?.rect, color: this.color, width: this.lineWidth, operator: this.operator, start: this.start, end: this.end}); },
    });
}

const recoveryPointers = [];
class RecoveryPointer extends Actor {
    /** Capture the real recovery popup's Shell placement and lifecycle.
     * Parameters: this - popup; side - arrow edge; options - actor properties.
     * Returns: undefined.
     */
    constructor(side, options) {
        super(options);
        print(`this=${this} side=${side} options=${JSON.stringify(options)}`);
        this.side = side;
        this.bin = {set_child: this.add_child};
        recoveryPointers.push(this);
        print(undefined);
    }
    setPosition = group => { this.group = group; };
    setSourceAlignment = alignment => { this.sourceAlignment = alignment; };
    setArrowActor = label => { this.anchor = label; };
    open = () => { this.visible = true; };
}
const BoxPointer = {BoxPointer: RecoveryPointer, PopupAnimation: {NONE: 0}};
const PopupMenu = {PopupBaseMenuItem: class extends Actor { actor = this; }};
const searchMonitor = {x: 1200, y: 100, width: 1100, height: 800};
const searchChrome = [];
const captured = new Actor();
captured.disconnect = () => { delete captured['captured-event']; };
captured.get_event_actor = event => event.target;
let currentWindows = [];
const shell = {stage: captured, display: {focus_window: null}, get_window_actors: () => currentWindows};
const Main = {
    activateWindow: window => {
        window.unminimize();
        shell.display.focus_window = window;
    },
    layoutManager: {
        findMonitorForActor: () => searchMonitor,
        addChrome: popup => { popup.chrome = true; },
        addTopChrome: actor => { searchChrome.push(actor); },
    },
    pushModal: () => ({get_seat_state: () => 1}),
    popModal: () => {},
};
class SearchEntry extends Actor {
    text = '';
    clutter_text = Object.assign(new Actor(), {grab_key_focus: () => { this.focused = true; }});
    get_text = () => this.text;
    set_text = text => { this.text = text; this.clutter_text['text-changed']?.(this.clutter_text); };
}
const St = {Side: {BOTTOM: 3}, Icon: Actor, BoxLayout: Actor, DrawingArea: Actor, Label: Actor,
    Widget: Actor, Button: Actor, Entry: SearchEntry};
const Clutter = {ModifierType: {SHIFT_MASK: 1, CONTROL_MASK: 4, MOD1_MASK: 8, MOD4_MASK: 64, SUPER_MASK: 67108864},
    ActorAlign: {CENTER: 0, FILL: 1, END: 2, START: 3}, BinLayout: class {}, FixedLayout: class {},
    GrabState: {KEYBOARD: 1}, EventType: {KEY_PRESS: 1, BUTTON_PRESS: 2},
    KEY_Escape: 27, KEY_Return: 13, KEY_Up: 38, KEY_Down: 40, EVENT_STOP: 1, EVENT_PROPAGATE: 0};
const snippets = ['taskProgressRectangles', 'phaseColor', 'formatRunTimer', 'modelCapacityElapsed', 'agentPhaseBadgeText', 'sessionContextPresentation', 'buildTaskProgressLayer',
    'updateTaskProgress', 'completionCommand', 'instanceTagColor', 'codexInstanceLabel', 'agentPhaseBadgeColor', 'taskProgressValue', 'panelTaskProgressValue', 'panelAgentAwaitingAnswer', 'panelAgentHasDraft', 'draftTypingDots', 'paintPanelDraftIndicator', 'buildPanelDraftIndicator', 'panelProgressColor', 'panelProgressStateColor', 'panelProgressWave', 'taskSegmentFlashStyle', 'panelProgressUnderway', 'panelProgressGoalActive', 'panelProgressOpacity', 'panelProgressHostOpacity', 'panelLogoFlashOpacity', 'paintPanelTaskProgress', 'buildPanelTaskProgress',
    ...(source.includes('function taskCategoryColor(') ? ['taskCategoryColor', 'taskCategoryModelMarkup'] : []),
    'workspaceSortValue', 'windowDisplaySortValue', 'monitorSortValue', 'compareWorkspaceEntries', 'groupWorkspaceEntries',
    'paintPanelWorkspaceSeparator', 'buildPanelWorkspaceSeparator', 'taskEstimateText',
    ...(source.includes('function buildPanelTaskCell(') ? ['panelAgentEstimateText', 'panelInstanceNumbers', 'buildPanelTaskCell', 'buildPanelCellShell', 'buildPanelTaskLogo', 'buildPanelTaskFooter', 'connectPanelCellClick', 'assemblePanelTaskCell'] : []),
    ...(source.includes('function exhaustedCodexAccounts(') ? ['readPanelQuotaSnapshot', 'exhaustedCodexAccounts'] : []),
    ...(source.includes('function panelResetRemainingSeconds(') ? ['panelResetRemainingSeconds'] : []),
    ...(source.includes('function taskMarkedDone(') ? ['taskMarkedDone'] : []),
    ...(source.includes('function displayedPhase(') ? ['displayedPhase'] : []),
    ...(source.includes('function panelLaunchWaitSeconds(') ? ['panelLaunchWaitSeconds'] : []),
    ...((source.includes('function panelAgentRuntimeText(') || source.includes('const panelAgentRuntimeText = (')) ? ['formatPanelRunDuration', 'panelAgentRuntimeText'] : []),
    ...((source.includes('function panelAgentRuntimeColor(') || source.includes('const panelAgentRuntimeColor = (')) ? ['panelAgentRuntimeColor'] : []),
    'panelCompletionAgeText', 'panelAgentIdleAge', 'isPersistentPanelTaskKey', 'readHiddenPanelTasks', 'saveHiddenPanelTasks',
    ...(source.includes('function panelEntryKey(') ? ['panelEntryKey', 'hiddenStartupSessionId', 'findWindowBySequence', 'panelTaskWindowSequence'] : []),
    'agentSearchHaystack', 'parseAgentSearchQuery', 'filterAgentEntriesForQuery',
    ...(source.includes('function newAgentMenuItem(') ? ['newAgentMenuItem', 'appendAgentOrigin', 'appendAgentEstimate', 'finishAgentMenuRow'] : []),
    ...(source.includes('function buildSearchBarPopup(') ? ['buildSearchBarPopup', 'positionSearchPopup', 'searchStageEventHandler', 'searchTextChangedHandler'] : []),
    ...(source.includes('function collectPanelEntries(') ? ['collectPanelEntries', 'hiddenWorkspaceCounts', 'buildPanelQuestionRow', 'buildPanelGroupActor', 'panelExhaustedCodexAccounts', 'updatePanelEntryBar', 'resolveRecoveryWorkspace', 'syncSearchMatches', 'panelLayoutKey', 'ensurePanelProgressBox', 'addPanelGroupEntries'] : []),
    ...(source.includes('function buildTaskCategoryBox(') ? ['buildTaskCategoryBox', 'taskRenameEventHandler'] : []),
    ...(source.includes('function panelWorkspaceColor(') ? ['panelWorkspaceColor'] : []),
    ...(source.includes('function buildPanelMonitorSeparator(') ? ['paintPanelMonitorSeparator', 'buildPanelMonitorSeparator'] : [])]
    .map(name => declaration(name));
const [, harborBytes] = Gio.File.new_for_path(`${root}/acc-model-status@local/harbor.js`).load_contents(null);
const harborSource = new TextDecoder().decode(harborBytes).replace(/^import .*;$/gm, '')
    .replaceAll('export function', 'function').replaceAll('export const', 'const');
const Harbor = new Function(`${harborSource}; return {harborPanelEntries, harborCountText, formatHarborEstimate};`)();
const timers = new Map();
let nextTimer = 1;
const StateGLib = imports.gi.GLib;
const GLib = {mkdir_with_parents: StateGLib.mkdir_with_parents, file_set_contents_full: StateGLib.file_set_contents_full,
    FileSetContentsFlags: StateGLib.FileSetContentsFlags, PRIORITY_DEFAULT: 0, SOURCE_CONTINUE: true,
    markup_escape_text: StateGLib.markup_escape_text,
    timeout_add: (_priority, delay, callback) => {
        const id = nextTimer++;
        callback.delay = delay;
        timers.set(id, callback);
        return id;
    },
    source_remove: id => timers.delete(id),
};
let snapshot = null;
const services = {recoverStalledLayout: () => false, liveTimer: id => id, readPayload: () => snapshot, scopePayloadToWindows: value => value,
    withWindowDisplayIds: value => value, readWindowDisplayIds: () => new Map(),
    withPermanentWindowIds: value => value, readPermanentWindowIds: () => new Map(),
    ageSeconds: () => 0, STALE_SECONDS: 180, unreadCompletionCount: () => 0,
    saveUnreadStates: () => {}, log: () => {}, workspaceAttentionCounts: () => [{workspace: 5, count: 1, current: false, label: 'W5:1'}], panelHarnessRateRows: () => [],
    recordRateSamples: () => false, saveRateHistory: () => {},
};
const makeOwners = new Function('St', 'Clutter', 'GLib', 'services', 'print', 'Cairo', 'Harbor', 'Gio', 'Pango', 'BoxPointer', 'Main', 'PopupMenu', 'global', 'Shell', 'Meta', `${source.slice(source.indexOf('const PHASE_COLORS ='), source.indexOf('};', source.indexOf('const PHASE_COLORS =')) + 2)}
${snippets.join('\n')}
    const FALLBACK_ICON = 'acc-provider-generic-symbolic';
    ${source.match(/^const TASK_CATEGORIES = \[[\s\S]*?\];$/m)[0]}
    ${source.match(/^const HIDDEN_PANEL_FILENAME = .+;$/m)[0]}
    ${source.match(/^const PANEL_SLOT_PREFIX = .+;$/m)[0]}
    ${source.match(/^const INSTANCE_TAG_FIRST_RGB = .+;$/m)[0]}
    ${source.match(/^const INSTANCE_TAG_LAST_RGB = .+;$/m)[0]}
    const {harborCountText, formatHarborEstimate} = Harbor;
    const {recoverStalledLayout, liveTimer, readPayload, scopePayloadToWindows, withWindowDisplayIds, readWindowDisplayIds,
        withPermanentWindowIds, readPermanentWindowIds,
        ageSeconds, STALE_SECONDS,
        log, workspaceAttentionCounts, panelHarnessRateRows,
        recordRateSamples, saveRateHistory} = services;
    const unreadCompletionCount = (...args) => services.unreadCompletionCount(...args);
    const saveUnreadStates = (...args) => services.saveUnreadStates(...args);
    class Destroyer extends St.BoxLayout { _closeSearch = () => {}; _hideTaskConfirmation = () => {}; ${declaration('_hideTaskHover', true)} ${declaration('destroy', true)} }
    return {buildTaskProgressLayer, updateTaskProgress, agentPhaseBadgeColor, panelTaskProgressValue, panelProgressUnderway, panelProgressOpacity, panelLogoFlashOpacity, paintPanelTaskProgress, buildPanelTaskProgress,
        Destroyer, paintPanelWorkspaceSeparator, focus: {${declaration('_focusAgent', true)}},
        confirmation: {${['_showTaskConfirmation', '_hideTaskConfirmation', '_confirmTaskCompletion', '_queueRefresh']
            .map(name => declaration(name, true)).join(',')}},
        updater: {${['_hideTaskHover', '_setPanelTaskHidden', '_syncHiddenTaskWindows', '_togglePanelRecovery', '_buildPanelEntryCell', '_showPanelRecovery', '_onRecoveryStageEvent', '_dismissRecoveryOutside', '_destroyPanelRecoveryPopup', '_stopRecoveryX11Clicks', '_refresh', '_icon', '_providerIcon', '_agentMenuItem', '_updatePanelProgress', '_liveTaskProgressLayers', '_syncPanelPulseTimer', '_applyPanelProgressPulse',
            ...(source.includes('_markPanelTaskRead') ? ['_markPanelTaskRead'] : []),
            '_toggleSearch', '_openSearch', '_closeSearch', '_moveSearchSelection', '_activateSearchSelection',
            ...(source.includes('\n    _updatePanelTaskEstimate(') ? ['_updatePanelTaskEstimate'] : []),
            ...(source.includes('\n    _renderWorkspaceAttention(') ? ['_renderWorkspaceAttention'] : [])].map(name => declaration(name, true)).join(',')}}};`);
const owners = makeOwners(St, Clutter, GLib, services, print, imports.cairo, Harbor, Gio, imports.gi.Pango,
    BoxPointer, Main, PopupMenu, shell, {ActionMode: {POPUP: 1}}, {is_wayland_compositor: () => true});
// The panel bell is covered by tests/muted_bell.rs; keep panel child indexes stable here.
owners.updater._syncMuteIndicator = () => {};
const check = (condition, message) => { if (!condition) throw Error(message); };
const visibleBars = container => container.children.flatMap(child =>
    child.style_class === 'ams-panel-workspace-group' ? child.children[1].children.filter(cell => cell.style_class === 'ams-panel-task-cell').map(cell => cell._amsBar) : []);
const a = {session_id: 'a', phase: 'RUNNING', run_active: true, workflow: {available: true, fraction: 0.25}};
const b = {session_id: 'b', phase: 'STOPPED', workflow: {available: true, fraction: 0.6}};
const payload = {providers: [{kind: 'codex', agents: [a]}, {kind: 'claude', agents: [b]}]};
const iconsDir = Gio.File.new_for_path(`${root}/acc-model-status@local/icons`);
const button = Object.assign({_iconsDir: iconsDir, _box: new Actor(), _syncTaskHover: () => {}}, owners.updater);
