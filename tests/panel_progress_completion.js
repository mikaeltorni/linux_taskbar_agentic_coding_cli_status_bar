// panel_progress_completion.js - Completion clocks, ages, acknowledgement and Vibe last-worked age.
// Evaluated in the shared panel_progress harness scope, in file order.


// A completed task shows its finish age and shares the exact ready-bar pulse.
const completionClockNow = Date.parse('2026-10-14T10:00:00Z');
const completionClockAgent = {session_id: 'completion-clock', phase: 'RUNNING', run_active: true,
    run_started_at: '2026-10-14T08:45:00Z', note_id: 'completion-note',
    workflow: {available: true, fraction: .5}};
const completionClockPayload = {providers: [{kind: 'codex', agents: [completionClockAgent]}]};
Date.now = () => completionClockNow;
button._updatePanelProgress(completionClockPayload, false);
const completionClockBar = button._panelProgressBars.get('completion-clock');
const completionClockLabel = completionClockBar._amsRuntimeLabel;
check(completionClockLabel.text === '01:15', 'running taskbar clock uses its published task start');
Object.assign(completionClockAgent, {phase: 'DONE', run_active: false, unread_completion: true, run_started_at: '',
    ready_completed_at: '2026-10-14T10:00:00Z'});
button._updatePanelProgress(completionClockPayload, false);
check(button._panelProgressBars.get('completion-clock') === completionClockBar &&
    completionClockLabel.text === '0s ago' && completionClockLabel.visible &&
    completionClockLabel.style_class.includes('ams-panel-agent-age'),
    'finish age replaces the running clock on the same taskbar actor');
for (const [offset, expected, age] of [[0, [34,197,94], '0s ago'], [750, [145,226,175], '0s ago'],
    [1500, [255,255,255], '1s ago'], [2250, [145,226,175], '2s ago'], [3000, [34,197,94], '3s ago'],
    [57000, [34,197,94], '57s ago'], [60000, [34,197,94], '1m ago'],
    [3600000, [34,197,94], '1h ago'], [86400000, [34,197,94], '1d ago']]) {
    button._applyPanelProgressPulse(completionClockNow + offset);
    check(completionClockLabel.text === age && completionClockLabel.visible,
        `completion age uses the confirmed finish at offset ${offset}`);
    check(completionClockLabel.style === `color: rgb(${expected.join(', ')});`,
        'timer flashes green to white on the same three-second wave as its bar');
    const fill = completionClockBar.draws.at(-1).color.slice(0, 3).map(channel => Math.round(channel * 255));
    check(fill.every((channel, index) => Math.abs(channel - expected[index]) <= 1),
        'timer and progress fill sample the same flash at every phase');
}
Date.now = () => completionClockNow + 180000;
Object.assign(completionClockAgent, {focused: true, unread_completion: false});
button._updatePanelProgress(completionClockPayload, false);
const completionClockCell = completionClockBar.get_parent();
check(completionClockLabel.text === '3m ago' && completionClockLabel.get_parent() === completionClockCell &&
    completionClockBar._amsLogo.get_parent() === completionClockCell && completionClockCell.children.at(-1).visible,
    'focused completed tile frames the age label and provider logo together');
Object.assign(completionClockAgent, {focused: false, unread_completion: true});
Date.now = () => completionClockNow + 1500;
button._updatePanelProgress(completionClockPayload, true);
check(completionClockLabel.style === 'color: rgb(34, 197, 94);' && completionClockLabel.opacity === 128,
    'stale completed timer stops flashing and dims with its bar');
button._applyPanelProgressPulse(completionClockNow + 2250);
check(completionClockLabel.style === 'color: rgb(34, 197, 94);', 'stale animation ticks cannot flash the timer');
for (const [finish, taskComplete] of [['', true], ['invalid', true],
    ['2026-10-14T10:01:00Z', true], ['2026-10-14T10:00:00Z', false]]) {
    completionClockAgent.ready_completed_at = finish;
    completionClockAgent.workflow.task_complete = taskComplete;
    button._updatePanelProgress(completionClockPayload, false);
    check(!completionClockLabel.visible && completionClockLabel.text === '',
        'unknown or future finishes and incomplete workflows have no age label');
}
button._updatePanelProgress(null, false);
Date.now = savedDateNow;
print('PASS: completed taskbar clock counts from the finish and flashes in sync with the ready progress bar.');

// Completion visibility follows the real unread/focus state, independently per session.
const applyCompletionState = new Function('print', `${declaration('unreadCompletionCount')}\nreturn unreadCompletionCount;`)(print);
const acknowledgementNow = Date.parse('2026-10-14T11:00:00Z');
Date.now = () => acknowledgementNow;
const acknowledgementStates = new Map();
const acknowledgementAgents = ['first', 'second'].map(session_id => ({session_id, workspace: 1,
    phase: 'RUNNING', run_active: true, focused: false, run_started_at: '2026-10-14T10:45:00Z'}));
const acknowledgementPayload = {providers: [{kind: 'codex', agents: acknowledgementAgents}]};
applyCompletionState(acknowledgementPayload, acknowledgementStates, acknowledgementNow);
button._updatePanelProgress(acknowledgementPayload, false);
for (const agent of acknowledgementAgents)
    Object.assign(agent, {phase: 'DONE', run_active: false, run_started_at: '',
        ready_completed_at: '2026-10-14T11:00:00Z'});
check(applyCompletionState(acknowledgementPayload, acknowledgementStates, acknowledgementNow) === 2,
    'two newly finished sessions independently await acknowledgement');
button._updatePanelProgress(acknowledgementPayload, false);
const firstAcknowledgedBar = button._panelProgressBars.get('first');
const secondAcknowledgedBar = button._panelProgressBars.get('second');
check(firstAcknowledgedBar._amsRuntimeLabel.text === '0s ago' && secondAcknowledgedBar._amsRuntimeLabel.text === '0s ago',
    'both completed sessions show their confirmed finish age');
acknowledgementAgents[0].focused = true;
check(applyCompletionState(acknowledgementPayload, acknowledgementStates, acknowledgementNow) === 1,
    'focusing a finished session acknowledges only that session');
button._updatePanelProgress(acknowledgementPayload, false);
check(firstAcknowledgedBar._amsRuntimeLabel.text === '0s ago' && firstAcknowledgedBar._amsRuntimeLabel.visible,
    'acknowledgement leaves the finish age on the same actor');
check(secondAcknowledgedBar._amsRuntimeLabel.visible && secondAcknowledgedBar._amsRuntimeLabel.text === '0s ago',
    'acknowledging one session preserves another unread timer');
button._applyPanelProgressPulse(acknowledgementNow + 1500);
check(firstAcknowledgedBar._amsRuntimeLabel.style === 'color: rgb(34, 197, 94);' && firstAcknowledgedBar.opacity === 255,
    'acknowledgement ends the pulse on the age label and its bar');
check(secondAcknowledgedBar._amsRuntimeLabel.style === 'color: rgb(255, 255, 255);',
    'the other unread session keeps flashing');
acknowledgementAgents[0].focused = false;
Date.now = () => acknowledgementNow + 10000;
applyCompletionState(acknowledgementPayload, acknowledgementStates, Date.now());
button._updatePanelProgress(acknowledgementPayload, false);
check(!acknowledgementAgents[0].unread_completion && firstAcknowledgedBar._amsRuntimeLabel.visible,
    'leaving a checked session preserves the age without marking it unread again');
// Reordering/rebuilding cells for a workspace move must not discard an unread clock.
acknowledgementAgents[1].workspace = 2;
button._updatePanelProgress(acknowledgementPayload, false);
check(button._panelProgressBars.get('second')._amsRuntimeLabel.text === '10s ago',
    'workspace regrouping preserves the completed session timer');
Object.assign(acknowledgementAgents[0], {phase: 'RUNNING', run_active: true,
    ready_completed_at: '', run_started_at: '2026-10-14T10:58:10Z'});
applyCompletionState(acknowledgementPayload, acknowledgementStates, Date.now());
button._updatePanelProgress(acknowledgementPayload, false);
check(button._panelProgressBars.get('first')._amsRuntimeLabel.text === '00:02',
    'a new task restores the timer using its own start');
Object.assign(acknowledgementAgents[0], {phase: 'DONE', run_active: false, run_started_at: '',
    ready_completed_at: '2026-10-14T11:00:11Z'});
Date.now = () => acknowledgementNow + 11000;
applyCompletionState(acknowledgementPayload, acknowledgementStates, Date.now());
button._updatePanelProgress(acknowledgementPayload, false);
check(button._panelProgressBars.get('first')._amsRuntimeLabel.text === '0s ago',
    'a later completion bases the age on the new finish');
// Both read and unread completion ages can be rebuilt from the payload alone.
button._updatePanelProgress(null, false);
Object.assign(acknowledgementAgents[0], {focused: true, run_started_at: '2026-10-14T10:58:10Z'});
Object.assign(acknowledgementAgents[1], {task_time_estimate: {status: 'complete', observed_active_seconds: 900}});
const restoredAcknowledgements = new Map(JSON.parse(JSON.stringify([...acknowledgementStates])));
applyCompletionState(acknowledgementPayload, restoredAcknowledgements, acknowledgementNow + 11000);
button._updatePanelProgress(acknowledgementPayload, false);
check(button._panelProgressBars.get('first')._amsRuntimeLabel.text === '0s ago' &&
    !acknowledgementAgents[0].unread_completion, 'restored acknowledged session has an age without a pulse');
check(button._panelProgressBars.get('second')._amsRuntimeLabel.text === '11s ago',
    'restored unread age comes from the published finish despite a different measured runtime');
acknowledgementAgents[1].focused = true;
applyCompletionState(acknowledgementPayload, restoredAcknowledgements, Date.now());
button._updatePanelProgress(acknowledgementPayload, false);
Date.now = () => acknowledgementNow + 12000;
check(timers.size === 1, 'acknowledged completions share one clock update source');
for (const tick of timers.values())
    tick();
check(button._panelProgressBars.get('first')._amsRuntimeLabel.text === '1s ago' &&
    button._panelProgressBars.get('second')._amsRuntimeLabel.text === '12s ago',
    'acknowledged ages advance in place even when every task is idle');
for (const agent of acknowledgementAgents)
    Object.assign(agent, {phase: 'STOPPED', run_active: false, unread_completion: false});
button._updatePanelProgress(acknowledgementPayload, false);
check([...button._panelProgressBars.values()].every(bar => !bar._amsRuntimeLabel.visible) && timers.size === 0,
    'stopped sessions expose neither runtime labels nor completion animation');
button._updatePanelProgress(null, false);
Date.now = savedDateNow;
print('PASS: completion ages persist through acknowledgement, workspace changes and reload.');

const idleVibe = {
    session_id: 'idle-vibe', kind: 'vibe', workspace: 5, phase: 'DONE', run_active: false,
    last_worked_at: '2026-12-09T16:03:37Z', ready_completed_at: '',
    last_activity_at: '2026-12-09T21:13:45Z', workflow: {available: true, task_complete: true, fraction: 1},
};
const idleVibePayload = {providers: [{kind: 'vibe', agents: [idleVibe]}]};
Date.now = () => Date.parse('2026-12-09T21:19:29Z');
check(applyCompletionState(idleVibePayload, new Map()) === 0 && !idleVibe.unread_completion,
    'restored Vibe activity without a confirmed finish stays acknowledged');
button._updatePanelProgress(idleVibePayload, false);
const idleVibeBar = button._panelProgressBars.get('idle-vibe');
const idleVibeLabel = idleVibeBar._amsRuntimeLabel;
check(idleVibeLabel.visible && idleVibeLabel.text === '5h ago' && !idleVibeBar._amsReady,
    `idle Vibe should show 5h ago from last work after restart; got ${JSON.stringify(idleVibeLabel.text)}`);
check(idleVibeLabel.style === 'color: #7d828c;' && timers.size === 1,
    'last-worked age is neutral and uses the existing age timer');
Date.now = () => Date.parse('2026-12-09T22:03:37Z');
for (const tick of timers.values())
    tick();
check(idleVibeLabel.text === '6h ago', 'idle Vibe age continues ticking on the same actor');
for (const [phase, worked, finish, taskComplete, expected] of [
    ['DONE', '2026-12-09T16:03:37Z', 'invalid', true, '6h ago'],
    ['DONE', '2026-12-09T16:03:37Z', '2026-12-09T21:43:37Z', true, '20m ago'],
    ['DONE', '', '', true, ''],
    ['DONE', 'invalid', '', true, ''],
    ['DONE', '2026-12-09T22:05:00Z', '', true, ''],
    ['DONE', '2026-12-09T16:03:37Z', '', false, ''],
    ['STOPPED', '2026-12-09T16:03:37Z', '', true, ''],
]) {
    Object.assign(idleVibe, {phase, last_worked_at: worked, ready_completed_at: finish});
    idleVibe.workflow.task_complete = taskComplete;
    button._updatePanelProgress(idleVibePayload, false);
    check(idleVibeLabel.text === expected && idleVibeLabel.visible === Boolean(expected),
        `Vibe age for ${JSON.stringify([phase, worked, finish, taskComplete])} should be ${expected}`);
}
button._updatePanelProgress(null, false);
Date.now = savedDateNow;
print('PASS: a taskbar tile shows Vibe last-worked age without a confirmed finish.');

const draftCodex = {
    session_id: 'draft-codex', kind: 'codex', codex_instance: 3, focused: true, workspace: 5,
    phase: 'DRAFT', phase_reason: 'typed-draft', run_active: false,
    last_worked_at: '2026-12-09T21:19:54Z', last_activity_at: '2026-12-09T21:15:39Z',
    ready_completed_at: '', workflow: {available: true, task_complete: true, fraction: 1},
};
const draftCodexPayload = {codexInstanceCount: 3, providers: [{kind: 'codex', agents: [draftCodex]}]};
const draftCodexStates = new Map();
button._codexLimitFile = quotaFile;
Date.now = () => Date.parse('2026-12-09T21:28:30Z');
applyCompletionState(draftCodexPayload, draftCodexStates);
button._updatePanelProgress(draftCodexPayload, false);
const draftCodexBar = button._panelProgressBars.get('draft-codex');
const draftCodexLabel = draftCodexBar._amsRuntimeLabel;
check(draftCodexLabel.visible && draftCodexLabel.text === '8m ago',
    `CX3 draft should display 8m ago from last work; got ${JSON.stringify(draftCodexLabel.text)}`);
check(draftCodexBar._amsInstanceLabel.text === '3', 'the age appears on the CX3 tile');
check(draftCodexLabel.style === 'color: #7d828c;' && !draftCodexBar._amsReady && timers.size === 1,
    'draft work age uses steady neutral text and shares the animation timer');
const draftFill = draftCodexBar.draws.at(-1).color.slice(0, 3).map(channel => Math.round(channel * 255));
check(draftFill.join() === '34,197,94', 'CX3 draft keeps its ordinary progress fill color');
check(draftCodexBar._amsDraftIndicator.visible, 'CX3 draft shows the typing indicator above the progress bar');
Date.now = () => Date.parse('2026-12-09T21:28:54Z');
for (const tick of timers.values())
    tick();
check(draftCodexLabel.text === '9m ago', 'draft age advances while the prompt remains idle');
Object.assign(draftCodex, {focused: false, ready_completed_at: '2026-12-09T21:28:53Z'});
check(applyCompletionState(draftCodexPayload, draftCodexStates) === 0 && !draftCodex.unread_completion,
    'a finish timestamp never makes an active draft unread');
button._updatePanelProgress(draftCodexPayload, false);
check(draftCodexLabel.text === '9m ago', 'a prior finish timestamp does not replace the draft work age');
Object.assign(draftCodex, {ready_completed_at: '', queued_reset_at: '2026-12-09T21:30:54Z'});
draftCodex.workflow.task_complete = false;
button._updatePanelProgress(draftCodexPayload, false);
check(draftCodexLabel.text === '-00:02', 'the queued launch countdown takes priority over draft age');
Object.assign(draftCodex, {phase: 'RUNNING', run_active: true, run_started_at: '2026-12-09T21:27:54Z',
    queued_reset_at: ''});
button._updatePanelProgress(draftCodexPayload, false);
check(draftCodexLabel.text === '00:01', 'submitting the draft replaces idle age with active runtime');
Object.assign(draftCodex, {phase: 'DRAFT', run_active: false, last_worked_at: ''});
button._updatePanelProgress(draftCodexPayload, false);
check(!draftCodexLabel.visible && draftCodexBar._amsDraftIndicator.visible && timers.size === 1,
    'drafting without recorded work leaves the age blank while animating the typing indicator');
button._updatePanelProgress(null, false);
delete button._codexLimitFile;
Date.now = savedDateNow;
print('PASS: a Codex draft tile retains work age, draft color and normal timer precedence.');

// Harbor uses the actual existing workspace grouping and cell/fill owners.
button._updatePanelProgress(null, false);
const harborJob = {id: 'shared-run', name: 'shared-run', status: 'running', completed: 0,
    total: 20, owner_pids: [42], estimate: {remaining_seconds: 120}};
const harborWindows = [{pid: 42, workspace: 2, monitor: 0, focused: false}];
button._harborEntries = Harbor.harborPanelEntries([harborJob], harborWindows);
const sharedAgents = [{session_id: 'same-space', workspace: 2, monitor: 0, phase: 'RUNNING',
    run_active: true, workflow: {available: true, fraction: 0}},
    {session_id: 'other-space', workspace: 5, monitor: 0, phase: 'RUNNING', run_active: true,
    workflow: {available: true, fraction: 0.5}}];
const sharedPayload = {providers: [{kind: 'codex', label: 'Codex', agents: sharedAgents}]};
button._updatePanelProgress(sharedPayload, false);
let sharedGroups = button._panelProgress.children.filter(child => child.style_class === 'ams-panel-workspace-group');
check(sharedGroups.length === 2, 'Harbor joins existing workspace groups without an extra H W2 group');
const w2 = sharedGroups.find(group => group._amsWorkspace === 2);
check(w2.children[0].text === 'W2' && visibleBars({children: [w2]}).length === 2,
    'workspace 2 has one heading with both the agent and Harbor bar');
const sharedBars = visibleBars(button._panelProgress);
const harborBar = sharedBars.find(bar => bar._amsAgent.harbor);
const normalBar = sharedBars.find(bar => bar._amsAgent.session_id === 'same-space');
check(harborBar && normalBar, 'the common panel renderer creates both bar types');
check(harborBar.get_parent().width === normalBar.get_parent().width && harborBar.width === normalBar.width && harborBar.height === normalBar.height,
    'Harbor cell and fill geometry exactly match existing agent bars');
check(harborBar._amsRuntimeLabel.style_class === normalBar._amsRuntimeLabel.style_class &&
    harborBar._amsEstimateLabel.style_class === normalBar._amsEstimateLabel.style_class,
    'Harbor upper count and lower ETA use the existing typography');
check(harborBar._amsRuntimeLabel.text === '0/20' && harborBar._amsRuntimeLabel.style.includes('#f472b6'),
    'only the Harbor upper count uses the requested pink');
check(harborBar._amsEstimateLabel.text === '~2m', 'the normal lower ETA remains visible');
harborBar.queue_repaint(); normalBar.queue_repaint();
check(JSON.stringify(harborBar.draws) === JSON.stringify(normalBar.draws),
    'zero progress paints exactly like the normal agent bar, not pink');
button._harborEntries = Harbor.harborPanelEntries([{...harborJob, completed: 10}], harborWindows);
button._updatePanelProgress(sharedPayload, true);
check(button._panelProgressBars.get('harbor:shared-run') === harborBar && harborBar._amsRuntimeLabel.text === '10/20',
    'count updates retain the same shared bar actor');
check(!harborBar._amsStale && normalBar._amsStale, 'fresh independent Harbor progress survives stale ACC metadata');
button._applyPanelProgressPulse(Date.now() + 1000);
check(harborBar._amsRuntimeLabel.text === '10/20' && harborBar._amsRuntimeLabel.style.includes('#f472b6'),
    'shared clock animation must not overwrite Harbor counts or their color');
button._harborEntries = Harbor.harborPanelEntries([harborJob], [{...harborWindows[0], workspace: 5}]);
button._updatePanelProgress(sharedPayload, false);
sharedGroups = button._panelProgress.children.filter(child => child.style_class === 'ams-panel-workspace-group');
check(visibleBars({children: [sharedGroups.find(group => group._amsWorkspace === 5)]}).length === 2 &&
    visibleBars({children: [sharedGroups.find(group => group._amsWorkspace === 2)]}).length === 1,
    'moving the Harbor terminal moves only its bar to the actual workspace group');
button._updatePanelProgress(null, false);
check(visibleBars(button._panelProgress).length === 1 && visibleBars(button._panelProgress)[0]._amsRuntimeLabel.text === '0/20',
    'independent Harbor bars remain visible with no ACC payload');
button._harborEntries = [];
button._updatePanelProgress(null, false);
check(visibleBars(button._panelProgress).length === 0, 'ended Harbor membership leaves no separate panel strip');
print('PASS: Harbor shares workspace headings, normal cell/fill typography and geometry; only its count is pink.');

// Shift+left-click marks an unread flashing tile as read without focusing its window.
{
    const unreadAgent = {
        session_id: 'shift-unread',
        workspace: 2,
        monitor: 0,
        windowSequence: 91,
        phase: 'DONE',
        focused: false,
        unread_completion: true,
        ready_completed_at: '2026-12-30T10:00:00Z',
        workflow: {available: true, fraction: 1},
    };
    const readAgent = {
        session_id: 'shift-read',
        workspace: 2,
        monitor: 0,
        windowSequence: 92,
        phase: 'RUNNING',
        focused: false,
        unread_completion: false,
        workflow: {available: true, fraction: 0.5},
    };
    const shiftPayload = {providers: [{kind: 'codex', label: 'Codex', agents: [unreadAgent, readAgent]}]};
    const focused = [];
    const savedStates = [];
    const savedFocus = button._focusAgent;
    const savedSaveUnread = services.saveUnreadStates;
    const savedUnreadCountFn = services.unreadCompletionCount;
    button._focusAgent = sequence => focused.push(sequence);
    button._unreadStates = new Map([
        ['shift-unread', {phase: 'DONE', unread: true, confirmed: true, completedAt: '2026-12-30T10:00:00Z'}],
    ]);
    button._unreadFile = {get_path: () => '/isolated/unread.json'};
    button._unreadCount = 1;
    services.saveUnreadStates = (_file, states) => savedStates.push(new Map(states));
    services.unreadCompletionCount = (p, states) => {
        let count = 0;
        for (const provider of p.providers || []) {
            for (const agent of provider.agents || []) {
                const state = states.get(agent.session_id);
                agent.unread_completion = Boolean(state?.unread);
                if (agent.unread_completion)
                    count += 1;
            }
        }
        return count;
    };
    button._updatePanelProgress(shiftPayload, false, true);
    const bars = visibleBars(button._panelProgress);
    const unreadCell = bars.find(bar => bar._amsAgent.session_id === 'shift-unread').get_parent();
    const readCell = bars.find(bar => bar._amsAgent.session_id === 'shift-read').get_parent();
    check(unreadCell._amsBar._amsReady === true, 'baseline unread tile is flashing before Shift+click');

    // Holding just Shift and left-clicking marks the tile as read and never focuses its window.
    const shiftClick = {get_button: () => 1, get_state: () => Clutter.ModifierType.SHIFT_MASK};
    const stopUnread = unreadCell['button-press-event'](unreadCell, shiftClick);
    check(stopUnread === Clutter.EVENT_STOP, 'Shift+left-click stops event propagation');
    check(focused.length === 0, 'Shift+left-click on an unread tile must never focus its window');
    check(unreadAgent.unread_completion === false, 'Shift+left-click clears unread_completion');
    check(unreadCell._amsBar._amsReady === false, 'Shift+left-click stops tile flashing immediately');
    check(button._unreadStates.get('shift-unread')?.unread === false, 'Shift+left-click marks unread state false');
    check(savedStates.length === 1 && savedStates[0].get('shift-unread')?.unread === false,
        'Shift+left-click persists the read state');
    check(button._unreadCount === 0, 'Shift+left-click decrements unreadCount');

    // Holding just Shift and left-clicking a non-unread tile also never focuses its window.
    const stopRead = readCell['button-press-event'](readCell, shiftClick);
    check(stopRead === Clutter.EVENT_STOP, 'Shift+left-click on a read tile stops event propagation');
    check(focused.length === 0, 'Shift+left-click on a non-unread tile must never focus its window');

    // Plain left-click still focuses the window.
    const plainClick = {get_button: () => 1, get_state: () => 0};
    readCell['button-press-event'](readCell, plainClick);
    check(focused.length === 1 && focused[0] === 92, 'plain left-click still focuses the window');

    // Shift+Ctrl+click still triggers hide (not mark-as-read).
    const hiddenBefore = new Set(button._hiddenPanelTasks || []);
    const shiftCtrlClick = {get_button: () => 1,
        get_state: () => Clutter.ModifierType.SHIFT_MASK | Clutter.ModifierType.CONTROL_MASK};
    let toggled = 0;
    const savedSetHidden = button._setPanelTaskHidden;
    button._setPanelTaskHidden = () => { toggled += 1; };
    readCell['button-press-event'](readCell, shiftCtrlClick);
    check(toggled === 1, 'Ctrl+Shift+click keeps Ctrl hide routing');
    button._setPanelTaskHidden = savedSetHidden;
    button._hiddenPanelTasks = hiddenBefore;

    button._focusAgent = savedFocus;
    services.saveUnreadStates = savedSaveUnread;
    services.unreadCompletionCount = savedUnreadCountFn;
    button._updatePanelProgress(null, false, true);
    print('PASS: Shift+left-click marks flashing tiles as read without focusing their window.');
}
