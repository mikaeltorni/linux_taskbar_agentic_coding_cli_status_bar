// panel_progress_runtime.js - Runtime clocks: active-only HH:MM, minute ticks, state colors.
// Evaluated in the shared panel_progress harness scope, in file order.


// Runtime is an HH:MM clock above active runs; confirmed finishes show their age.
const savedDateNow = Date.now;
const runtimeReference = Date.parse('2026-10-13T10:00:00Z');
Date.now = () => runtimeReference;
const runtimeAgents = [
    {session_id: 'runtime-live', workspace: 2, monitor: 0, window_display_id: 1, phase: 'RUNNING', run_active: true,
        run_started_at: new Date(runtimeReference - 3660 * 1000).toISOString(), workflow: {fraction: .5},
        task_time_estimate: {status: 'estimated', label: '~3m left', observed_active_seconds: 20}},
    {session_id: 'runtime-done', workspace: 2, monitor: 0, window_display_id: 2, phase: 'DONE', run_active: false,
        run_started_at: '', ready_completed_at: '2026-10-13T09:00:00Z', workflow: {fraction: 1},
        task_time_estimate: {status: 'complete', observed_active_seconds: 7865}},
];
const runtimePayload = {providers: [{kind: 'codex', agents: runtimeAgents}]};
button._updatePanelProgress(runtimePayload, false);
const runtimeRow = button._panelProgress.children[0].children[1];
const runtimeCells = runtimeRow.children;
check(runtimeCells.every(cell => cell.children.length === 6), 'each cell contains a logo, bar, lower forecast, upper runtime, draft indicator and selection outline');
const liveRuntime = runtimeCells[0]._amsBar._amsRuntimeLabel;
const doneRuntime = runtimeCells[1]._amsBar._amsRuntimeLabel;
const ownerBar = runtimeCells[0]._amsBar;
const ownerItem = new Actor();
ownerItem.actor = ownerItem;
const ownerLayer = owners.buildTaskProgressLayer(ownerItem, new Actor(), new Actor(), runtimeAgents[0]);
Object.assign(ownerLayer.track, {get_stage: () => ({}), get_width: () => 120, get_height: () => 38});

const ownedStep = owner => ({owner, phase: 'Write code', feature: owner, status: 'in_progress',
    steps: {'3.0': 'complete', '3.2': 'pending', '3.1': 'in_progress'}});
for (const [segments, expected] of [
    [[{phase: 'Plan', status: 'in_progress', owner: 'A1'}], ['A1']],
    [[ownedStep('S1'), ownedStep('S10')], ['S1', 'S10']],
    [[{phase: 'Plan', status: 'complete', owner: 'A1'}, ownedStep('invalid')], []],
]) {
    runtimeAgents[0].workflow.segments = segments;
    ownerBar.draws = [];
    button._updatePanelProgress(runtimePayload, false);
    const labels = ownerBar.draws.filter(draw => draw.text);
    check(labels.map(draw => draw.text).join() === expected.join(), 'panel owners ' + expected);
    check(labels.every(({x, text}, i) => x >= 0 && x + text.length * 5 <= (labels[i+1]?.x ?? 52)), 'panel owner bounds');
    owners.updateTaskProgress(ownerLayer, runtimeAgents[0]);
    const marked = ownerLayer.blocks.filter(block => block._amsOwner);
    check(marked.map(block => block._amsOwner.text).join() === expected.join(), 'detail owners ' + expected);
    check(marked.every(block => block._amsActive && block._amsOwner.x >= 0 &&
        block._amsOwner.x + block._amsOwner.width <= block.width), 'detail owner bounds');
    if (expected.length) {
        const colors = [0, 1500].map(now => {
            ownerBar.draws = [];
            button._applyPanelProgressPulse(now);
            return ownerBar.draws.find(draw => draw.text)?.color?.[0];
        });
        check(colors[0] < colors[1], 'owner flashes with current step');
    }
}
delete runtimeAgents[0].workflow.segments;
button._updatePanelProgress(runtimePayload, false);
check(liveRuntime.text === '01:01' && doneRuntime.text === '1h ago' && doneRuntime.visible, 'live timer formats hours:minutes and finish age comes from the confirmed timestamp');
for (const cell of runtimeCells) {
    const runtime = cell._amsBar._amsRuntimeLabel;
    check(runtime.style_class.split(' ').includes('ams-panel-agent-runtime') && runtime.x_align === Clutter.ActorAlign.CENTER &&
        runtime.y_align === Clutter.ActorAlign.START && runtime.x_expand === true && runtime.y_expand === true && !runtime.reactive,
        'runtime sits at the top centered above the retained bar');
}
check(runtimeCells[0]._amsBar._amsEstimateLabel.text === '~3m' && !runtimeCells[1]._amsBar._amsEstimateLabel.visible,
    'running forecast remains below while completed runtime has no remaining estimate');
button._applyPanelProgressPulse(runtimeReference + 60 * 1000);
check(liveRuntime.text === '01:02' && doneRuntime.text === '1h ago' && doneRuntime.visible, 'live minute ticks retain the completion age');
check(liveRuntime.opacity === 255 && doneRuntime.opacity === 255, 'runtime labels do not pulse with progress fill');
for (const [seconds, expected] of [[0, '00:00'], [59, '00:00'], [60, '00:01'], [3599, '00:59'],
    [3600, '01:00'], [3660, '01:01'], [90000, '25:00'], [360000, '100:00']]) {
    runtimeAgents[0].run_started_at = new Date(runtimeReference - seconds * 1000).toISOString();
    runtimeAgents[1].task_time_estimate.observed_active_seconds = seconds;
    button._updatePanelProgress(runtimePayload, false);
    check(liveRuntime.text === expected && doneRuntime.text === '1h ago' && doneRuntime.visible, 'active HH:MM truncates partial minutes independently of the completion age');
}
runtimeAgents[0].run_started_at = new Date(runtimeReference + 60000).toISOString();
button._updatePanelProgress(runtimePayload, false);
check(liveRuntime.text === '00:00', 'future live timestamp never produces negative runtime');
for (const value of [null, -1, NaN, Infinity, '120']) {
    runtimeAgents[0].run_started_at = 'invalid';
    runtimeAgents[0].task_time_estimate.observed_active_seconds = value;
    runtimeAgents[1].task_time_estimate.observed_active_seconds = value;
    button._updatePanelProgress(runtimePayload, false);
    check(liveRuntime.text === '' && !liveRuntime.visible && doneRuntime.text === '1h ago' && doneRuntime.visible,
        'invalid active duration stays blank and does not affect the completion age');
}
for (const phase of ['DRAFT', 'STOPPED', 'ATTN', 'RATE', 'INTERRUPTED']) {
    runtimeAgents[1].phase = phase;
    runtimeAgents[1].task_time_estimate.observed_active_seconds = 300;
    button._updatePanelProgress(runtimePayload, false);
    check(doneRuntime.text === '' && !doneRuntime.visible, 'nonrunning unfinished states do not invent a completed runtime');
}
Object.assign(runtimeAgents[1], {phase: 'DONE', run_started_at: '2026-10-13T07:45:00Z',
    ready_completed_at: '2026-10-13T09:00:00Z', unread_completion: true, task_time_estimate: null});
button._updatePanelProgress(runtimePayload, false);
check(doneRuntime.text === '1h ago' && doneRuntime.visible, 'confirmed completion ignores the previous running clock');
runtimeAgents[1].ready_completed_at = 'invalid';
button._updatePanelProgress(runtimePayload, false);
check(doneRuntime.text === '' && !doneRuntime.visible, 'malformed completion timestamp is omitted');
Object.assign(runtimeAgents[0], {run_started_at: 'invalid', task_time_estimate: {status: 'estimated', observed_active_seconds: 300, label: '~2m left'}});
button._updatePanelProgress(runtimePayload, false);
check(liveRuntime.text === '00:05', 'published active duration backs a missing live start');
runtimeAgents[0].task_time_estimate.observed_active_seconds = null;
button._updatePanelProgress(runtimePayload, false);
check(liveRuntime.text === '' && !liveRuntime.visible, 'unknown live duration stays blank');
Object.assign(runtimeAgents[0], {run_started_at: new Date(runtimeReference - 3660 * 1000).toISOString(),
    task_time_estimate: {status: 'estimated', label: '~3m left'}});
button._updatePanelProgress(runtimePayload, true);
check(liveRuntime.text === '01:01' && liveRuntime.opacity === 128, 'stale clock keeps last value and dims');
button._applyPanelProgressPulse(runtimeReference + 120 * 1000);
check(liveRuntime.text === '01:01', 'stale runtime does not accrue time from a stale snapshot');
Date.now = () => runtimeReference + 120 * 1000;
button._updatePanelProgress({...runtimePayload, updatedAt: new Date(runtimeReference).toISOString()}, true);
check(liveRuntime.text === '01:01', 'repeated stale payload refresh uses publication time instead of continuing clock');
Date.now = () => runtimeReference;
Object.assign(runtimeAgents[0], {phase: 'DONE', run_active: false, run_started_at: '',
    task_time_estimate: {status: 'complete', observed_active_seconds: 3720}});
button._updatePanelProgress(runtimePayload, false);
check(runtimeRow.children[0] === runtimeCells[0] && liveRuntime.text === '' && !liveRuntime.visible &&
    !runtimeCells[0]._amsBar._amsEstimateLabel.visible, 'finishing run immediately clears runtime and remaining estimate on same actors');
button._applyPanelProgressPulse(runtimeReference + 3600000);
check(liveRuntime.text === '' && !liveRuntime.visible, 'completed runtime stays hidden on later animation ticks');
// Rebuild with the same completed payload, as after an extension reload.
button._updatePanelProgress(null, false);
button._updatePanelProgress(runtimePayload, false);
check(button._panelProgress.children[0].children[1].children[0]._amsBar._amsRuntimeLabel.text === '' &&
    !button._panelProgress.children[0].children[1].children[0]._amsBar._amsRuntimeLabel.visible,
    'completed timer remains hidden after rebuilding from its published measurement');
snapshot = runtimePayload;
button.menu.isOpen = true;
button._refresh();
check(button._panelProgress.children[0].children[1].children[0]._amsBar._amsRuntimeLabel.text === '' &&
    !button._panelProgress.children[0].children[1].children[0]._amsBar._amsRuntimeLabel.visible, 'open-menu refresh keeps completed timer hidden');
button.menu.isOpen = false;
button._updatePanelProgress(null, false);
Date.now = savedDateNow;
print('PASS: active-only HH:MM runtime, minute ticks, completion clearing and hidden completed timers after reload.');
// Exercise real retained taskbar cells using the same selector action as menu rows.
Clutter.EVENT_STOP = 1;
Clutter.EVENT_PROPAGATE = 0;
const selectedWindows = [];
button._focusAgent = sequence => selectedWindows.push(sequence);
const selectionAgents = [
    {session_id: 'select-a', note_id: '  note-a  ', windowSequence: 21, workspace: 2, monitor: 0, phase: 'DRAFT'},
    {session_id: 'select-b', note_id: 'note-b', windowSequence: 22, workspace: 5, monitor: 1, phase: 'DONE'},
    {session_id: 'select-c', note_id: 'note-c', windowSequence: 23, workspace: 5, monitor: 1, phase: 'RUNNING', run_active: true},
    {session_id: 'select-unlinked', note_id: '', workspace: 5, monitor: 1, phase: 'DONE'},
];
const selectionPayload = {providers: [{kind: 'codex', agents: selectionAgents}]};
button._updatePanelProgress(selectionPayload, false);
const selectionCell = key => button._panelProgressBars.get(key).get_parent();
for (const key of ['select-a', 'select-b', 'select-c']) {
    const cell = selectionCell(key);
    check(cell.reactive && cell.can_focus, 'linked instance has its own interactive cell');
    check(cell.children.every(child => child.reactive === false), 'progress and forecast route picking to their instance cell');
    check(cell['button-press-event'](cell, {get_button: () => 1}) === Clutter.EVENT_STOP,
        'individual left-click is consumed before the enclosing panel menu');
}
check(JSON.stringify(selectedWindows) === '[21,22,23]', 'draft, done and running instances select their own window');
const retainedSelectionCell = selectionCell('select-b');
button._updatePanelProgress({providers: [{kind: 'codex', agents: selectionAgents.map(agent =>
    agent.session_id === 'select-b' ? {...agent, note_id: 'note-b-new'} : agent)}]}, true);
check(selectionCell('select-b') === retainedSelectionCell, 'refresh retains selection actor');
retainedSelectionCell['button-press-event'](retainedSelectionCell, {get_button: () => 1});
check(selectedWindows.at(-1) === 22, 'a note change after a stale refresh keeps the same window');
for (const mouseButton of [2, 3, 8]) {
    const before = selectedWindows.length;
    check(retainedSelectionCell['button-press-event'](retainedSelectionCell, {get_button: () => mouseButton}) === Clutter.EVENT_PROPAGATE,
        'other mouse buttons do not invoke instance selection');
    check(selectedWindows.length === before, 'rejected selection leaves prior focus calls unchanged');
    check(selectionCell('select-b') === retainedSelectionCell, 'rejected selection preserves rendered cells');
}
check(selectionCell('select-unlinked').can_focus === false, 'unlinked cells cannot focus a terminal');
button._updatePanelProgress({providers: [{agents: selectionAgents.map(agent => ({...agent, windowSequence: undefined}))}]}, false);
check(selectionCell('select-b').can_focus === false, 'a row without a live window sequence is inert');
button._updatePanelProgress(null, false);
check(retainedSelectionCell.destroyed && button._panelProgressBars.size === 0, 'closing instances destroys their click targets');
print('PASS: individual instance left-click selection, current identity, all phases, other-button rejection and cleanup.');

const jumpAgents = [
    {session_id: 'review', title: 'Review all commits', windowSequence: 11, workspace: 5},
    {session_id: 'commit-review', title: 'Session commit review', note_id: 'commit-review-note', windowSequence: 12, workspace: 5},
    {session_id: 'glitch', title: 'Fix glitch', note_id: 'shared-fix-note', windowSequence: 13, workspace: 5},
    {session_id: 'size-cap', title: 'Fix workflow resize cap', note_id: 'shared-fix-note', windowSequence: 14, workspace: 5},
];
const jumpPayload = {providers: [{kind: 'codex', agents: jumpAgents}]};
const jumpButton = Object.assign({_iconsDir: iconsDir, _box: new Actor(), _syncTaskHover: () => {}}, owners.updater);
const jumpTargets = [];
jumpButton._focusAgent = target => jumpTargets.push(target);
jumpButton._updatePanelProgress(jumpPayload, false);
for (const agent of jumpAgents) {
    const tile = jumpButton._panelProgressBars.get(agent.session_id).get_parent();
    tile['button-press-event'](tile, {get_button: () => 1});
}
check(jumpTargets.join() === '11,12,13,14',
    `each title must activate its rendered window, including unlinked and shared notes: ${jumpTargets}`);

const glitchTile = jumpButton._panelProgressBars.get('glitch').get_parent();
glitchTile.hover = true;
const moved = {...jumpAgents[2], workspace: 6, workflow: {fraction: 0.75}};
jumpButton._updatePanelProgress({providers: [{kind: 'codex',
    agents: [moved, jumpAgents[3], jumpAgents[0]]}]}, false);
check(jumpButton._panelProgressBars.get('glitch').get_parent() === glitchTile && !glitchTile.destroyed,
    'background workspace and membership changes keep the hovered target at its original position');
check(glitchTile._amsBar._amsAgent.workflow.fraction === 0.75, 'hovered tile still gets live progress');
glitchTile['button-press-event'](glitchTile, {get_button: () => 1});
check(jumpTargets.at(-1) === 13, 'a click during the refresh still targets Fix glitch');
glitchTile.hover = false;
jumpButton._updatePanelProgress({providers: [{kind: 'codex', agents: [moved, jumpAgents[3], jumpAgents[0]]}]}, false);
check(glitchTile.destroyed && !jumpButton._panelProgressBars.has('commit-review'),
    'the pending layout is applied after leaving the hovered tile');
jumpButton._updatePanelProgress(null, false);

// Hover belongs to each retained instance cell, never to its progress/clock children.
button._updatePanelProgress(selectionPayload, false);
const hoverCells = ['select-a', 'select-b', 'select-c'].map(selectionCell);
check(hoverCells.every(cell => cell.track_hover === true), 'each selectable instance tracks its own hover');
check(hoverCells.every(cell => cell.children.every(child => !child.reactive && !child.track_hover)),
    'status bar, runtime and forecast route hover to their exact instance');
const hoverNeighbor = hoverCells[1];
hoverCells[0].hover = true;
check(!hoverNeighbor.hover && hoverCells[0].width === 52 && hoverNeighbor.width === 52,
    'hover does not spread to the adjacent instance or change its geometry');
button._updatePanelProgress(selectionPayload, false);
check(selectionCell('select-a') === hoverCells[0] && hoverCells[0].hover === true,
    'status refresh retains hovered instance and its local highlight');
button._updatePanelProgress(null, false);
print('PASS: independent hover targets, inert text/paint children, retained hover and unchanged widths.');

// Runtime text grows exactly 1.5x while leaving room above the centered fill.
const runtimeStyle = stylesheet.match(/\.ams-panel-agent-runtime\s*\{([^}]+)\}/)?.[1] || '';
check(/font-size:\s*13\.5px;/.test(runtimeStyle), 'runtime timer grows from 9px to 13.5px');
check(/margin-top:\s*1px;/.test(runtimeStyle), 'larger runtime text retains clearance above the centered progress bar');
check(/text-shadow:\s*0\s+\d+px\s+\d+px\s+rgba\(\s*0,\s*0,\s*0,\s*(?:1|0?\.\d+)\s*\)\s*!important;/.test(runtimeStyle),
    'runtime and age labels carry a single-value !important dark drop shadow over bright logos');
print('PASS: runtime timer is 1.5x larger with clearance above the bar.');

// A visible runtime carries the goal cue, and changes without rebuilding its cell.
const savedColorDateNow = Date.now;
const timerColorReference = Date.parse('2026-10-13T10:00:00Z');
Date.now = () => timerColorReference;
const timerColorAgents = [
    {session_id: 'timer-regular', workspace: 2, monitor: 0, window_display_id: 1, phase: 'RUNNING', run_active: true,
        goal_active: false, run_started_at: new Date(timerColorReference - 600000).toISOString(),
        workflow: {fraction: .5}, task_time_estimate: {status: 'estimated', label: '~3m left'}},
    {session_id: 'timer-goal', workspace: 2, monitor: 0, window_display_id: 2, phase: 'RUNNING', run_active: true,
        goal_active: true, focused: true, run_started_at: new Date(timerColorReference - 3660000).toISOString(),
        workflow: {fraction: .5}, task_time_estimate: {status: 'estimated', label: '~4m left'}},
];
const timerColorPayload = {providers: [{kind: 'codex', agents: timerColorAgents}]};
button._updatePanelProgress(timerColorPayload, false);
const regularTimerBar = button._panelProgressBars.get('timer-regular');
const goalTimerBar = button._panelProgressBars.get('timer-goal');
const regularTimer = regularTimerBar._amsRuntimeLabel;
const goalTimer = goalTimerBar._amsRuntimeLabel;
check(regularTimer.visible && regularTimer.text === '00:10' && regularTimer.style === 'color: #e6c200;',
    'regular run runtime is yellow');
check(goalTimer.visible && goalTimer.text === '01:01' && goalTimer.style === 'color: #a855f7;',
    'goal runtime is purple');
const goalTimerOutline = goalTimerBar.get_parent().children.at(-1);
check(regularTimerBar.strokes.length === 0 && goalTimerBar.strokes.length === 0 && goalTimerOutline.visible,
    'focused goal keeps its tile outline and progress has no extra strokes');
const regularTimerCell = regularTimerBar.get_parent();
timerColorAgents[0].goal_active = true;
timerColorAgents[1].goal_active = false;
button._updatePanelProgress(timerColorPayload, false);
check(regularTimerBar.get_parent() === regularTimerCell && regularTimer.style === 'color: #a855f7;' &&
    goalTimer.style === 'color: #e6c200;', 'switching goal state recolors retained timer actors in both directions');
button._applyPanelProgressPulse(timerColorReference + 60000);
check(regularTimer.text === '00:11' && regularTimer.style === 'color: #a855f7;' && regularTimer.opacity === 255 &&
    goalTimer.style === 'color: #e6c200;' && goalTimer.opacity === 255, 'minute ticks and bar pulses preserve steady timer colors');
button._updatePanelProgress({...timerColorPayload, updatedAt: new Date(timerColorReference).toISOString()}, true);
check(regularTimer.style === 'color: #a855f7;' && regularTimer.opacity === 128 &&
    goalTimer.style === 'color: #e6c200;' && goalTimer.opacity === 128, 'stale timers retain identity color and normal dimming');
Object.assign(timerColorAgents[0], {phase: 'DONE', run_active: false});
button._updatePanelProgress(timerColorPayload, false);
check(!regularTimer.visible && regularTimer.text === '', 'completed goal never leaves a colored timer visible');
check(goalTimerOutline.visible && regularTimerBar.strokes.length === 0 && goalTimerBar.strokes.length === 0,
    'goal transitions and pulses preserve the focused tile outline without adding strokes to progress');
button._updatePanelProgress(null, false);
Date.now = savedColorDateNow;
print('PASS: yellow regular runtime, purple goal runtime, retained state transitions and no goal stripe.');
