// panel_progress_workspace.js - Workspace grouping, dividers, labels, gradient and ordering.
// Evaluated in the shared panel_progress harness scope, in file order.


const tasks = [
    {session_id: 'ws2-10', workspace: 2, window_display_id: 10, monitor: 0, workflow: {fraction: .2}},
    {session_id: 'ws1-2', workspace: 1, window_display_id: 2, monitor: 2, workflow: {fraction: .4}},
    {session_id: 'ws1-1', workspace: 1, window_display_id: 1, monitor: 1, workflow: {fraction: .6}},
    {session_id: 'ws2-2', workspace: 2, window_display_id: 2, monitor: 1, workflow: {fraction: .8}},
    {session_id: 'unknown', workspace: 0, workflow: {fraction: .1}},
];
const grouped = {providers: [{kind: 'claude', agents: [tasks[0], tasks[1], tasks[4]]},
    {kind: 'codex', agents: [tasks[2], tasks[3]]}]};
button._updatePanelProgress(grouped, false);
const children = button._panelProgress.children;
check(JSON.stringify(children.map(child => child.style_class)) === JSON.stringify([
    'ams-panel-workspace-group', 'ams-panel-workspace-divider', 'ams-panel-workspace-group',
    'ams-panel-workspace-divider', 'ams-panel-workspace-group']), 'vertical dividers only between workspace groups');
const groups = children.filter(child => child.style_class === 'ams-panel-workspace-group');
check(JSON.stringify(groups.map(group => group._amsWorkspace)) === '[1,2,0]', 'numeric workspace order with unknown last');
check(JSON.stringify(visibleBars(button._panelProgress).map(bar => bar._amsAgent.session_id)) ===
    '["ws1-1","ws1-2","ws2-2","ws2-10","unknown"]', 'agents use workspace and numeric window order across providers');
check(visibleBars(button._panelProgress).every(bar => bar.width === 52 && !bar.text && !bar.reactive),
    'bars add no labels, percentages as text, or extra click targets');
const dividers = children.filter(child => child.style_class === 'ams-panel-workspace-divider');
for (const divider of dividers) {
    check(divider.height === undefined && divider.y_expand === true && divider.y_align === Clutter.ActorAlign.FILL,
        'workspace divider stretches through the full panel instead of stopping at sixteen pixels');
    divider.height = 48;
    divider.queue_repaint();
    check(JSON.stringify(divider.dash) === '[0.01,5.99]' && divider.lineWidth === 2 && divider.lineCap === imports.cairo.LineCap.ROUND,
        'larger round workspace dots stay visually distinct from solid monitor lines');
    check(divider.start[0] === divider.end[0] && divider.end[1] === divider.height && divider.height === 48,
        'divider follows the vertical axis across its height');
}
// Native Cairo rejects zero-length dash values even though actor mocks accept them.
const workspaceSurface = new imports.cairo.ImageSurface(imports.cairo.Format.ARGB32, 6, 48);
owners.paintPanelWorkspaceSeparator({get_surface_size: () => [6, 48],
    get_context: () => new imports.cairo.Context(workspaceSurface)});
print('PASS: workspace dots paint through the native Cairo binding.');
const before = groups[0];
button._updatePanelProgress(grouped, false);
check(button._panelProgress.children[0] === before, 'stable updates retain workspace groups');
tasks[1].workspace = 2;
button._updatePanelProgress(grouped, false);
check(button._panelProgress.children[0].children[1].children.length === 1, 'moved agent leaves its old workspace group');
button._updatePanelProgress({providers: [{kind: 'codex', agents: [tasks[2], {...tasks[3], workspace: 1}]}]}, false);
check(button._panelProgress.children.length === 1 && visibleBars(button._panelProgress).length === 2,
    'one workspace has no divider even across monitors');
print('PASS: compact bars group by workspace with vertical dotted dividers and no added details.');

Object.assign(button, {_file: {get_parent: () => ({get_child: () => ({})})},
    _unreadStates: new Map(), _unreadCount: 0, _taskRows: new Map(),
    menu: {isOpen: false, removeAll: () => {}},
    _openWindowDescriptors: () => [], _renderTotalCount: () => {}, _renderHarnessRates: () => {},
    _renderPanelHarnessRates: () => {},
    _renderMenu: () => {}, _renderEmpty: () => {}, _syncGlowTimer: () => {}, _syncRunClockTimer: () => {},
});
snapshot = payload;
button._refresh();
const retainedStrip = button._panelProgress;
const retainedBar = visibleBars(retainedStrip)[0];
for (let i = 0; i < 5; i++) {
    a.workflow.fraction = 0.5 + i * 0.1;
    button._refresh();
    check(button._panelProgress === retainedStrip && visibleBars(retainedStrip)[0] === retainedBar && !retainedBar.destroyed,
        'closed-menu snapshot refreshes retain painted bar actors');
}
check(retainedStrip.get_parent() === button._box, 'retained strip remains attached to panel');
print('PASS: real closed-menu snapshot refreshes preserve existing progress actors and painted surfaces.');

// Ready bars stay fully opaque and lighten from green to white while running bars stay steady and logos brighten.
const ready = {session_id: 'ready', phase: 'DONE', unread_completion: true,
    ready_completed_at: '2026-10-10T10:00:00Z', workflow: {available: true, fraction: 1}};
const readyPayload = {providers: [{kind: 'codex', agents: [a, ready, b]}]};
button._updatePanelProgress(readyPayload, false);
let readyBar = button._panelProgressBars.get('ready');
const readyPaints = readyBar.repaints;
const runningPaints = button._panelProgressBars.get('a').repaints;
button._applyPanelProgressPulse(1500);
check(readyBar.draws.at(-1).color.slice(0, 3).every(channel => channel === 1),
    'unopened ready instance is painted white at the bright peak');
for (const [now, expectedColor, expectedReadyLogo, expectedRunningLogo] of [
    [0, [34, 197, 94], 62, 62], [750, [145, 226, 175], 159, 96], [1500, [255, 255, 255], 255, 130],
    [2250, [145, 226, 175], 159, 96], [3000, [34, 197, 94], 62, 62],
]) {
    button._applyPanelProgressPulse(now);
    const painted = readyBar.draws.at(-1);
    const rgb = painted.color.slice(0, 3).map(channel => Math.round(channel * 255));
    check(rgb.every((channel, index) => Math.abs(channel - expectedColor[index]) <= 1),
        'ready fill follows green → white → green in three seconds');
    check(readyBar.opacity === 255 && painted.color[3] === 1,
        'ready bars never fade darker through actor or fill opacity');
    check(painted.rect[2] === 50, 'white pulse retains full completed width');
    check(readyBar._amsLogo.opacity === expectedReadyLogo, 'ready background logo brightens to full and back');
    check(button._panelProgressBars.get('a').opacity === 255 &&
        button._panelProgressBars.get('a')._amsLogo.opacity === expectedRunningLogo,
        'running bar stays steady while its background logo pulses softly');
    check(button._panelProgressBars.get('b').opacity === 255 &&
        button._panelProgressBars.get('b')._amsLogo.opacity === 62, 'stopped bar and logo remain steady');
}
check(readyBar.repaints > readyPaints, 'ready pulse repaints actual brighter white pixels');
check(button._panelProgressBars.get('a').repaints === runningPaints, 'running pulse uses logo compositor opacity only');
button._updatePanelProgress({providers: [{agents: [ready]}]}, false);
readyBar = button._panelProgressBars.get('ready');
check(timers.size === 1, 'ready-only panel keeps the single pulse timer');
button._updatePanelProgress({providers: [{agents: [ready]}]}, true);
check(timers.size === 0 && readyBar.opacity === 128, 'stale ready bar stops animation and stays dim');
check(Math.round(readyBar.draws.at(-1).color[0] * 255) === 34, 'stale completion stays green without a white pulse');
ready.unread_completion = false;
button._updatePanelProgress({providers: [{agents: [ready]}]}, false);
button._applyPanelProgressPulse(1500);
check(timers.size === 1 && [...timers.values()][0].delay === 1000 && readyBar.opacity === 255,
    'acknowledged completion replaces animation with a steady second-by-second age clock');
check(Math.round(readyBar.draws.at(-1).color[0] * 255) === 34, 'acknowledgement restores the steady green fill');
ready.unread_completion = true;
button._updatePanelProgress({providers: [{agents: [ready]}]}, false);
const readyDestroyer = new owners.Destroyer();
Object.assign(readyDestroyer, {_panelPulseId: button._panelPulseId, _taskRows: new Map(),
    _shellSignals: [], _windowSignals: new Map()});
readyDestroyer.destroy();
check(timers.size === 0, 'disable releases ready-only animation source');
button._panelPulseId = 0;
button._updatePanelProgress(null, false);
const [, cssBytes] = Gio.File.new_for_path(`${root}/acc-model-status@local/stylesheet.css`).load_contents(null);
const css = new TextDecoder().decode(cssBytes);
check(!source.includes('ams-unread-glow') && !css.includes('.ams-unread-glow'), 'no broad green panel glow');
check(!source.includes('_syncGlowTimer'), 'no separate broad glow timer');
print('PASS: ready instances brighten without a broad glow; acknowledgement, stale data and disable stop animation.');

// A public snapshot refresh must leave ready workspace badges out of the panel.
ready.workspace = 5;
snapshot = {providers: [{kind: 'codex', agents: [ready]}]};
for (let refresh = 0; refresh < 2; refresh++) {
    button._refresh();
    check(!button._box.children.some(actor => /^W\d+:\d+$/.test(actor.text || '')),
        'ready workspace W5:1 adds no label to the panel');
    check(visibleBars(button._panelProgress).length === 1,
        'workspace badge removal retains the ready instance bar');
    button._applyPanelProgressPulse(1500);
    check(button._panelProgressBars.get('ready').opacity === 255,
        'ready bright pulse survives snapshot refresh without workspace badges');
}
button._updatePanelProgress(null, false);
check(timers.size === 0, 'empty snapshot cleans up the ready timer');
print('PASS: repeated ready snapshots render the instance bar without a W5:1 workspace badge.');

// The focused terminal has a steady teal outline around all the tile data.
const focused = {...a, session_id: 'focus', focused: true, workspace: 1,
    workflow: {available: true, fraction: 0.8}};
const nearby = {...b, session_id: 'nearby', focused: false, workspace: 1, current_workspace: true};
const focusPayload = {providers: [{kind: 'codex', agents: [focused, nearby]}]};
button._updatePanelProgress(focusPayload, false);
const focusedBar = button._panelProgressBars.get('focus');
const nearbyBar = button._panelProgressBars.get('nearby');
const focusedCell = focusedBar.get_parent();
const nearbyCell = nearbyBar.get_parent();
const focusedOutline = focusedCell.children.at(-1);
const nearbyOutline = nearbyCell.children.at(-1);
check(focusedOutline.style_class === 'ams-panel-task-selection' && focusedOutline.visible,
    'selected instance draws its outline above the logo, bar and both rows of labels');
check(focusedOutline.x_expand && focusedOutline.y_expand && focusedOutline.x_align === Clutter.ActorAlign.FILL &&
    focusedOutline.y_align === Clutter.ActorAlign.FILL && !focusedOutline.reactive,
    'the outline spans the full tile and leaves it clickable');
check(/\.ams-panel-task-selection\s*\{[^}]*border:\s*1px solid #00ffe6;/.test(css),
    'selection uses a fully opaque teal edge');
check(!nearbyOutline.visible, 'same workspace does not imply selection');
check(focusedBar.strokes.length === 0 && nearbyBar.strokes.length === 0, 'progress bars paint without selection strokes');
check(JSON.stringify(focusedBar.draws.at(-1).rect) === '[1,1,40,8]' &&
    JSON.stringify(focusedBar.draws.at(-2).rect) === '[1,1,50,8]',
    'selection preserves the measured fill and track dimensions');
focused.focused = false;
nearby.focused = true;
button._updatePanelProgress(focusPayload, false);
check(focusedBar.get_parent() === focusedCell && nearbyBar.get_parent() === nearbyCell,
    'focus transfer retains tile actor identity');
check(!focusedOutline.visible && nearbyOutline.visible, 'outline follows focus and clears from the old selection');
nearby.focused = false;
button._updatePanelProgress(focusPayload, false);
check(!focusedOutline.visible && !nearbyOutline.visible, 'focusing outside agent terminals clears selection');
nearby.focused = true;
button._updatePanelProgress(focusPayload, true);
check(nearbyOutline.visible && nearbyBar.opacity === 128, 'stale progress dims independently of the tile outline');
button._updatePanelProgress(null, false);
check(timers.size === 0, 'selection does not start an extra animation source');
print('PASS: selected instance has a steady full-tile teal border that follows focus changes.');

// A minimized CLI window shades its whole tile with a faint red square and no outline.
const minimizedAgent = {...a, session_id: 'minimized', minimized: true, workspace: 1, current_workspace: true};
const openAgent = {...b, session_id: 'open-tile', minimized: false, workspace: 1, current_workspace: true};
const minimizedPayload = {providers: [{kind: 'codex', agents: [minimizedAgent, openAgent]}]};
button._updatePanelProgress(minimizedPayload, false);
const minimizedCell = button._panelProgressBars.get('minimized').get_parent();
const openCell = button._panelProgressBars.get('open-tile').get_parent();
check((minimizedCell.styles || []).includes('ams-panel-task-minimized'),
    'a minimized window paints its tile with the red-background class');
check(!(openCell.styles || []).includes('ams-panel-task-minimized'),
    'a visible window keeps its plain tile');
check(!minimizedCell._amsSelection.visible, 'the minimized tile shows no selection outline');
check(/\.ams-panel-task-cell\.ams-panel-task-minimized\s*\{[^}]*rgba\(239,\s*68,\s*68,\s*0\.08\)[^}]*border-radius:\s*0;/.test(css),
    'the minimized style is an 8% red full square');
check(!/\.ams-panel-task-minimized[^{]*\{[^}]*border:/.test(css), 'the minimized style adds no outline border');
minimizedAgent.minimized = false;
button._updatePanelProgress(minimizedPayload, false);
check(button._panelProgressBars.get('minimized').get_parent() === minimizedCell &&
    !(minimizedCell.styles || []).includes('ams-panel-task-minimized'),
    'bringing the window to the desktop clears the red tile on the same actor');
button._updatePanelProgress(null, false);
print('PASS: minimized windows get an 8% red full-square tile that clears when restored.');

// State colors must preserve the measured fill and every existing alpha.
for (const [state, expected] of [
    [{phase: 'RUNNING', run_active: true, goal_active: true}, [137, 133, 81]],
    [{phase: 'RATE', goal_active: true}, [244, 114, 182]],
    [{phase: 'RATE'}, [244, 114, 182]],
    [{phase: 'RUNNING', run_active: true, goal_active: false}, [137, 133, 81]],
    [{phase: 'RUNNING', run_active: true}, [137, 133, 81]],
    [{phase: 'RUNNING', run_active: false, goal_active: false}, [137, 133, 81]],
    [{phase: 'STOPPED', goal_active: true}, [137, 133, 81]],
    [{phase: 'DONE', goal_active: true, ready_completed_at: '2026-10-10T10:00:00Z'}, [34, 197, 94]],
]) {
    const agent = {...state, workflow: {available: true, fraction: .5}};
    const bar = owners.buildPanelTaskProgress(agent);
    bar._amsPulseAt = 0;
    bar.queue_repaint();
    const fill = bar.draws.at(-1);
    check(JSON.stringify(fill.color.slice(0, 3).map(channel => Math.round(channel * 255))) === JSON.stringify(expected),
        `state color follows ${JSON.stringify(state)}`);
    check(bar.draws[0].color[3] === .22 && fill.color[3] === (state.phase === 'DONE' ? 1 : .72),
        'state colors use translucent partial fill and opaque completion');
    check(fill.rect[2] === (state.phase === 'DONE' ? 50 : 25), 'state color preserves measured width');
}
for (const state of [{phase: 'RATE'}, {phase: 'RUNNING', run_active: true, goal_active: true}]) {
    const bar = owners.buildPanelTaskProgress({...state, workflow: {available: false}});
    bar._amsPulseAt = 0;
    bar.queue_repaint();
    check(bar.draws.length === 1 && bar.draws[0].color[3] === .45,
        'unavailable state keeps the neutral track translucent');
    check(JSON.stringify(bar.draws[0].color.slice(0, 3).map(channel => Math.round(channel * 255))) === '[48,52,64]',
        'unavailable workflow stays neutral');
}
print('PASS: goal and RATE fills match state colors and preserve measured progress.');

check(/\.ams-panel-workspace\s*\{[^}]*spacing:\s*6px;/.test(css),
    'same-workspace bars have a slightly wider six-pixel actor gap');
print('PASS: bars keep six-pixel spacing.');

// Active ordinary progress tracks completion from red to green.
for (const [fraction, expected] of [[0,[239,68,68]], [.25,[188,100,75]], [.5,[137,133,81]], [.75,[85,165,88]], [1,[34,197,94]]]) {
    const bar = owners.buildPanelTaskProgress({phase: 'RUNNING', run_active: true,
        goal_active: false, workflow: {available: true, fraction}});
    bar.queue_repaint();
    const painted = bar.draws.at(-1);
    check(JSON.stringify(painted.color.slice(0, 3).map(channel => Math.round(channel * 255))) === JSON.stringify(expected),
        'ordinary active progress transitions red to green at every fraction');
    check(painted.color[3] === (fraction === 1 ? 1 : fraction > 0 ? .72 : .22), 'ordinary gradient preserves alpha');
    check(painted.rect[2] === (fraction > 0 ? fraction * 50 : 50), 'ordinary gradient preserves track/fill width');
}
print('PASS: ordinary active bars transition red to green with measured widths and translucent partial fill.');

// Goal identity moves to the timer; progress keeps its measured gradient.
for (const focused of [false, true]) {
    for (const [fraction, expected] of [[0, [239,68,68]], [.5, [137,133,81]], [1, [34,197,94]]]) {
        const agent = {phase: 'RUNNING', run_active: true, goal_active: true, focused,
            workflow: {available: true, fraction}};
        const bar = owners.buildPanelTaskProgress(agent);
        bar._amsPulseAt = 0;
        bar.queue_repaint();
        check(JSON.stringify(bar.draws[0].color.slice(0,3).map(value => Math.round(value*255))) === JSON.stringify(expected),
            'goal retains the measured progress gradient');
        check(bar.strokes.length === 0, 'goal bar never paints a focus or goal stroke');
        check(bar.draws[0].color[3] === .22 && bar.width === 52 && bar.height === 11,
            'goal progress preserves alpha and actor dimensions');
    }
}
for (const state of [
    {phase: 'RUNNING', run_active: true, goal_active: false},
    {phase: 'RUNNING', run_active: false, goal_active: true},
    {phase: 'DONE', goal_active: true, unread_completion: true},
    {phase: 'RATE', goal_active: true},
]) {
    const bar = owners.buildPanelTaskProgress({...state, workflow: {fraction: .5}});
    bar.queue_repaint();
    check(bar.strokes.length === 0, 'ordinary, inactive, ready and RATE bars have no active-goal edge');
}
print('PASS: goal bars keep their gradient with no focus or goal stroke.');

// Goal progress bar stays steady while its background logo brightens on the pulse wave.
const steadyGoal = {session_id: 'steady-goal', phase: 'RUNNING', run_active: true,
    goal_active: true, workflow: {available: true, fraction: .5}};
button._updatePanelProgress({providers: [{agents: [steadyGoal]}]}, false);
const steadyGoalBar = button._panelProgressBars.get('steady-goal');
for (const [now, expectedLogo] of [[0, 62], [750, 96], [1500, 130], [3000, 62]]) {
    button._applyPanelProgressPulse(now);
    check(steadyGoalBar.opacity === 255, 'goal host remains fully opaque throughout pulse');
    check(steadyGoalBar.strokes.length === 0, 'goal pulses never repaint a purple stripe');
    check(steadyGoalBar.draws.at(-1).color[3] === .72 &&
        steadyGoalBar.draws.at(-2).color[3] === .22,
        'goal track and fill stay steady without pulsing');
    check(steadyGoalBar._amsLogo.opacity === expectedLogo,
        'goal background logo pulses softly on the three-second wave');
}
button._updatePanelProgress({providers: [{agents: [steadyGoal]}]}, true);
check(steadyGoalBar.opacity === 128 && steadyGoalBar._amsLogo.opacity === 31 && timers.size === 0,
    'stale goal stays steadily dim without animation');
steadyGoal.goal_active = false;
button._updatePanelProgress({providers: [{agents: [steadyGoal]}]}, false);
button._applyPanelProgressPulse(1500);
check(steadyGoalBar.opacity === 255 && steadyGoalBar._amsLogo.opacity === 130,
    'ordinary run keeps progress bar steady and pulses background logo softly');
button._updatePanelProgress(null, false);
print('PASS: goal stripe stays removed and progress bar stays steady while background logo flashes.');

// Exercise the shipped menu palette, including focus/goal/reset metadata.
const phaseOwners = new Function('print', `${source.slice(source.indexOf('const PHASE_COLORS ='), source.indexOf('};', source.indexOf('const PHASE_COLORS =')) + 2)}
    ${declaration('taskMarkedDone')}
    ${declaration('displayedPhase')}
    ${declaration('phaseColor')}
    ${declaration('agentPhaseBadgeColor')}
    return {phaseColor, agentPhaseBadgeColor};`)(print);
for (const phase of ['INTERRUPTED', 'interrupted', ' INTERRUPTED '])
    check(phaseOwners.phaseColor(phase) === '#ef4444', 'Interrupted panel/menu status must be red');
for (const focused of [false, true]) {
    const interrupted = {phase: 'INTERRUPTED', focused, goal_active: true,
        queued_reset_at: new Date(Date.now() + 60000).toISOString()};
    check(phaseOwners.agentPhaseBadgeColor(interrupted) === '#ef4444',
        'A reset countdown or goal must not recolor interrupted menu status');
}
check(phaseOwners.phaseColor('RUNNING') === '#e6c200', 'Running stays yellow');
check(phaseOwners.phaseColor('unknown-phase') === '#7f8ea3', 'Unknown stays muted');

// Interruption must also color the actual taskbar fill, at every progress fraction.
for (const fraction of [null, 0, .5, 1]) {
    for (const focused of [false, true]) {
        const agent = {phase: 'INTERRUPTED', focused, goal_active: true, run_active: false,
            workflow: {available: fraction !== null, fraction}, unread_completion: false};
        const bar = owners.buildPanelTaskProgress(agent);
        bar._amsPulseAt = 1500;
        bar.queue_repaint();
        const fills = bar.draws.filter(item => item.rect[0] === 1 && item.rect[1] === 1);
        check(fills.length > 0 && fills.every(item =>
            JSON.stringify(item.color.slice(0, 3).map(channel => Math.round(channel * 255))) === '[239,68,68]'),
            `Interrupted track/fill must be red with fraction=${fraction} focused=${focused}`);
    }
}
print('PASS: interrupted taskbar progress fills stay red at every fraction.');

// Monitor boundaries preserve terminal ordering and double the ordinary six-pixel gap.
const monitors = [
    {session_id: 'm1-a', workspace: 2, window_display_id: 1, monitor: 0},
    {session_id: 'm1-b', workspace: 2, window_display_id: 2, monitor: 0},
    {session_id: 'm3-a', workspace: 2, window_display_id: 3, monitor: 2},
    {session_id: 'm3-b', workspace: 2, window_display_id: 4, monitor: 2},
    {session_id: 'ws5', workspace: 5, window_display_id: 1, monitor: 2},
];
const monitorPayload = {providers: [{kind: 'codex', agents: monitors}]};
button._updatePanelProgress(monitorPayload, false);
let monitorGroup = button._panelProgress.children[0].children[1];
check(JSON.stringify(monitorGroup.children.map(child => child.style_class)) === JSON.stringify([
    'ams-panel-task-cell', 'ams-panel-task-cell', 'ams-panel-monitor-divider',
    'ams-panel-task-cell', 'ams-panel-task-cell']), 'teal divider only at monitor boundary');
let monitorDivider = monitorGroup.children[2];
check(monitorDivider.width === 1,
    'two six-pixel layout gaps double the spacing around a one-pixel monitor line');
check(monitorDivider.y_align === Clutter.ActorAlign.FILL && monitorDivider.y_expand === true &&
    monitorDivider.height === undefined && !monitorDivider.reactive,
    'monitor line fills available panel height without a fixed-height constraint or click target');
monitorDivider.height = 36;
monitorDivider.queue_repaint();
check(JSON.stringify(monitorDivider.color) === JSON.stringify([0, 1, 230 / 255, .8]) &&
    monitorDivider.lineWidth === 1 && monitorDivider.dash === undefined &&
    JSON.stringify(monitorDivider.start) === '[0.5,9]' && JSON.stringify(monitorDivider.end) === '[0.5,27]',
    'solid one-pixel teal line spans the centered half of allocated height');
for (const height of [12, 50, 72]) {
    monitorDivider.height = height;
    monitorDivider.queue_repaint();
    check(monitorDivider.start[1] === height / 4 && monitorDivider.end[1] === height * 3 / 4,
        'teal monitor line always remains centered at half the panel height');
}
button._updatePanelProgress(monitorPayload, false);
check(button._panelProgress.children[0].children[1] === monitorGroup, 'unchanged monitor groups reuse actors');
monitors[2].monitor = 0;
monitors[3].monitor = 0;
button._updatePanelProgress(monitorPayload, false);
monitorGroup = button._panelProgress.children[0].children[1];
check(monitorGroup.children.length === 4 && monitorGroup.children.every(child => child.style_class === 'ams-panel-task-cell'),
    'moving monitors rebuilds the boundaries even when terminal IDs and workspace are unchanged');
monitors[1].monitor = null;
monitors[2].monitor = undefined;
monitors[3].monitor = null;
button._updatePanelProgress(monitorPayload, false);
check(button._panelProgress.children[0].children[1].children.filter(child => child.style_class === 'ams-panel-monitor-divider').length === 1,
    'unknown monitor values share one fallback group');
check(button._panelProgress.children[2].children[1].children.length === 1, 'no boundary at a single-monitor workspace edge');
check(JSON.stringify(visibleBars(button._panelProgress).map(bar => bar._amsAgent.session_id)) ===
    '["m1-a","m1-b","m3-a","m3-b","ws5"]', 'monitor boundaries keep the public terminal ID order');
button._updatePanelProgress(null, false);
check(button._panelProgress.children.length === 0 && button._panelProgressBars.size === 0, 'empty payload clears bars and monitor lines');
print('PASS: half-height centered teal monitor boundaries, doubled gaps, stable refresh and monitor moves.');

// Labels precede the bar row inline, without changing the boundary drawing allocation.
const labelAgents = [
    {session_id: 'label-w8', workspace: 8, window_display_id: 1, monitor: 0},
    {session_id: 'label-w2-a', workspace: 2, window_display_id: 1, monitor: 0},
    {session_id: 'label-w2-b', workspace: 2, window_display_id: 2, monitor: 2},
    {session_id: 'label-unknown', workspace: 0, monitor: null},
];
const labelPayload = {providers: [{kind: 'codex', agents: labelAgents}]};
button._updatePanelProgress(labelPayload, false);
let labelGroups = button._panelProgress.children.filter(child => child.style_class === 'ams-panel-workspace-group');
check(JSON.stringify(labelGroups.map(group => group.children[0].text)) === '["W2","W8","W?"]',
    'one label for each workspace, numeric order, honest unknown fallback');
for (const group of labelGroups) {
    check(group.vertical !== true && !group.reactive && group.children.length === 2,
        'workspace label precedes its bars in a horizontal group without a click target');
    const [label, row] = group.children;
    check(row.style_class === 'ams-panel-workspace' && row.y_expand === true && row.y_align === Clutter.ActorAlign.FILL,
        'bar row and monitor lines retain full panel height');
    check(label.style_class === 'ams-panel-workspace-label' && label.x_align === Clutter.ActorAlign.START &&
        label.y_align === Clutter.ActorAlign.CENTER && !label.reactive,
        'small workspace label sits inline at the left of its bars');
}
const retainedLabelGroup = labelGroups[0];
const retainedLabel = retainedLabelGroup.children[0];
button._updatePanelProgress(labelPayload, true);
check(button._panelProgress.children[0] === retainedLabelGroup && retainedLabelGroup.children[0] === retainedLabel,
    'progress-only and staleness refreshes retain labels and bars');
labelAgents[1].workspace = 3;
labelAgents[2].workspace = 3;
button._updatePanelProgress(labelPayload, false);
labelGroups = button._panelProgress.children.filter(child => child.style_class === 'ams-panel-workspace-group');
check(labelGroups[0].children[0].text === 'W3', 'workspace moves update the label');
button._updatePanelProgress(null, false);
check(button._panelProgress.children.length === 0, 'empty snapshot removes labels with its bars');
print('PASS: inline workspace labels before bars, preserved boundaries and stable refreshes.');

// Every rendered workspace label samples the same fixed blue-to-violet scale.
const workspaceColors = ['#60a5fa', '#6ea0fa', '#7b9cfb', '#8997fb',
    '#9792fb', '#a58dfb', '#b289fc', '#c084fc'];
const gradientAgents = Array.from({length: 8}, (_value, index) =>
    ({session_id: `gradient-${index + 1}`, workspace: index + 1, monitor: 0}));
button._updatePanelProgress({providers: [{kind: 'codex', agents: gradientAgents}]}, false);
const gradientGroups = button._panelProgress.children.filter(child => child.style_class === 'ams-panel-workspace-group');
check(gradientGroups.length === 8, 'render all eight workspace labels');
for (const [index, group] of gradientGroups.entries()) {
    const label = group.children[0];
    check(label.text === `W${index + 1}` && label.style === `color: ${workspaceColors[index]};`,
        'exact endpoint and intermediate gradient colors are applied to actual workspace labels');
}
button._updatePanelProgress({providers: [{agents: [
    {session_id: 'gradient-unknown', workspace: 0}, {session_id: 'gradient-high', workspace: 9},
]}]}, false);
const edgeLabels = button._panelProgress.children.filter(child => child.style_class === 'ams-panel-workspace-group').map(group => group.children[0]);
check(edgeLabels[0].text === 'W9' && edgeLabels[0].style === 'color: #c084fc;', 'workspace above scale keeps violet endpoint');
check(edgeLabels[1].text === 'W?' && edgeLabels[1].style === 'color: #9a9996;', 'unknown workspace has neutral color');
button._updatePanelProgress(null, false);
print('PASS: W1 blue → W8 violet gradient applies to every label, with stable endpoints.');

// The leading workspace label follows the existing provider/token summary.
const tokenCounter = new Actor({text: '64/s', style_class: 'ams-rate'});
const inlineButton = Object.assign({_iconsDir: iconsDir, _box: new Actor()}, owners.updater);
inlineButton._box.add_child(tokenCounter);
inlineButton._updatePanelProgress({providers: [{kind: 'codex', agents: [
    {session_id: 'inline-w2', workspace: 2, monitor: 0},
    {session_id: 'inline-w5', workspace: 5, monitor: 0},
]}]}, false);
check(inlineButton._box.children[0] === tokenCounter && inlineButton._box.children[1] === inlineButton._panelProgress,
    'workspace strip follows token counter in the real panel update path');
const inlineGroup = inlineButton._panelProgress.children[0];
check(inlineGroup.children[0].text === 'W2' && inlineGroup.children[1].children[0]._amsBar._amsAgent.session_id === 'inline-w2',
    'W2 is between the token counter and first bar');
check(inlineButton._panelProgress.children[2].children[0].text === 'W5', 'later workspace labels also precede their groups');
inlineButton._updatePanelProgress(null, false);
check(inlineButton._box.children[0] === tokenCounter, 'removing workspaces preserves the token counter');
print('PASS: token counter → W2 → first bar, followed by labeled workspace groups.');

// The shipped workspace typography is exactly 1.5 times its previous nine pixels.
const [, stylesheetBytes] = Gio.File.new_for_path(`${root}/acc-model-status@local/stylesheet.css`).load_contents(null);
const stylesheet = new TextDecoder().decode(stylesheetBytes);
const workspaceLabelStyle = stylesheet.match(/\.ams-panel-workspace-label\s*\{([^}]+)\}/)?.[1] || '';
check(/font-size:\s*13\.5px;/.test(workspaceLabelStyle), 'workspace labels grow from 9px to 13.5px');
print('PASS: shipped workspace labels are 1.5x larger.');
