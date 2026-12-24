// panel_progress_recovery.js - Hidden tasks, recovery popups, questions and restart persistence.
// Evaluated in the shared panel_progress harness scope, in file order.


// Reveal only the selected workspace above the bar and restore through its task cell.
const workspaceTarget = (target, number) => target._panelProgress.children
    .find(group => group._amsWorkspace === number)?.children[0];
const leftClick = {get_button: () => 1, get_state: () => 0};
const recoveryCells = popup => popup.children[0].children.map(row => row.children.find(actor => actor._amsBar) || row);
const recoveryTarget = workspaceTarget(hideButton, 2);
check(recoveryTarget.reactive && recoveryTarget['button-press-event'](recoveryTarget, leftClick) === Clutter.EVENT_STOP,
    'ordinary workspace label click opens recovery and consumes the bar event');
let recovery = recoveryPointers.at(-1);
check(recovery.visible && recovery.side === St.Side.BOTTOM && recovery.chrome && recovery.group._amsWorkspace === 2 &&
    recovery.group.y_align === Clutter.ActorAlign.FILL && recovery.anchor.text === 'W2',
    'recovery opens above the bar anchored to W2 in Shell chrome');
const targetPadding = stylesheet.match(/\.ams-panel-workspace-target\s*\{[^}]*padding:\s*0\s+(\d+)px;/)?.[1];
const openTarget = workspaceTarget(hideButton, 2);
const paddedWorkspaceTarget = openTarget.children[1] === recovery.anchor && !recovery.anchor.reactive &&
    openTarget.reactive && openTarget.y_expand && openTarget.y_align === Clutter.ActorAlign.FILL &&
    Number(targetPadding) >= 6;
const recoveryLogoSize = recoveryCells(recovery)[0]._amsBar._amsLogo.icon_size;
const largerRecoveryLogo = recoveryLogoSize > panelLogoSize && recoveryLogoSize <= panelLogoSize + 8 &&
    Math.max(recovery.children[0].height || 0, recoveryCells(recovery)[0].height || 0) >= recoveryLogoSize + 10;
check(paddedWorkspaceTarget && largerRecoveryLogo,
    `recovery needs a full-height padded hit area (${paddedWorkspaceTarget}) and room for a moderately larger icon (${largerRecoveryLogo})`);
check(recovery.children[0].style_class.split(' ').includes('popup-menu-content'),
    'recovery cells sit on a native Shell menu background');
check(recoveryCells(recovery).map(cell => cell._amsBar._amsAgent.session_id).join() === 'hide-a',
    'recovery shows only hidden W2 tasks');
check(visibleBars(hideButton._panelProgress).length === 0, 'opening recovery leaves individual cells hidden from the bar');
hideButton._updatePanelProgress(hidePayload, false);
check(recoveryPointers.at(-1) === recovery && !recovery.destroyed, 'metadata refresh keeps recovery open');
openTarget['button-press-event'](openTarget, leftClick);
check(recovery.destroyed && visibleBars(hideButton._panelProgress).length === 0,
    'clicking the same label closes recovery without restoring its tasks');
const reopened = workspaceTarget(hideButton, 2);
reopened['button-press-event'](reopened, leftClick);
recovery = recoveryPointers.at(-1);
const recoveredCell = recoveryCells(recovery)[0];
check(recoveredCell['button-press-event'](recoveredCell, ctrlClick) === Clutter.EVENT_STOP, 'Ctrl+click in recovery consumes the task event');
check(recovery.destroyed && visibleBars(hideButton._panelProgress).map(bar => bar._amsAgent.session_id).join() === 'hide-a',
    'Ctrl+click restores the task to the bar and dismisses empty recovery');
check(!workspaceTarget(hideButton, 2).reactive, 'restored workspace label has no empty recovery menu');
check(visibleBars(hideButton._panelProgress)[0]._amsLogo.icon_size === panelLogoSize,
    'restoring a task retains the original panel logo size');
print('PASS: workspace click toggle, above-panel placement, refresh stability and Ctrl+click restore.');

const w4Recovery = workspaceTarget(hideButton, 4);
check(w4Recovery['button-press-event'](w4Recovery, {get_button: () => 3}) === Clutter.EVENT_PROPAGATE,
    'right-click on recovery label remains available to the details menu');
w4Recovery['button-press-event'](w4Recovery, leftClick);
const activeOnDisable = recoveryPointers.at(-1);
hideButton._panelProgress.destroy();
check(activeOnDisable.destroyed, 'disabling the panel releases its recovery popup chrome');

// Switching between two workspaces closes the previous popup without restoring its tasks.
const switchButton = Object.assign({_iconsDir: iconsDir, _box: new Actor(), _syncTaskHover: () => {}}, owners.updater);
switchButton._updatePanelProgress(hidePayload, false);
for (const task of hideTasks) {
    const taskCell = switchButton._panelProgressBars.get(task.session_id).get_parent();
    taskCell['button-press-event'](taskCell, ctrlClick);
}
for (const [workspace, session] of [[2, 'hide-a'], [4, 'hide-b'], [2, 'hide-a']]) {
    const previouslyOpen = recoveryPointers.filter(popup => !popup.destroyed);
    const clickedTarget = workspaceTarget(switchButton, workspace);
    clickedTarget['button-press-event'](clickedTarget, leftClick);
    const current = recoveryPointers.filter(popup => !popup.destroyed);
    check(current.length === 1 && current[0].anchor === workspaceTarget(switchButton, workspace).children[1],
        `W${workspace} replaces any previous workspace popup`);
    check(previouslyOpen.every(popup => popup.destroyed), `W${workspace} destroys previous popup chrome`);
    check(recoveryCells(current[0])[0]._amsBar._amsAgent.session_id === session,
        `W${workspace} still has its exact hidden task after switching`);
}
check(visibleBars(switchButton._panelProgress).length === 0, 'popup switching never restores either task');
const openAfterSwitch = recoveryPointers.at(-1);
switchButton._updatePanelProgress({providers: [{kind: 'codex', agents: [hideTasks[1]]}]}, false);
check(openAfterSwitch.destroyed && recoveryPointers.every(popup => popup.destroyed),
    'closing the last hidden task in an open workspace removes its popup');
print('PASS: W2 to W4 to W2 switches one popup while preserving hidden state.');

// Clicking anywhere outside the recovery box dismisses it; the box and the bar keep it open.
const dismissButton = Object.assign({_iconsDir: iconsDir, _box: new Actor(), _syncTaskHover: () => {}}, owners.updater);
dismissButton._updatePanelProgress(hidePayload, false);
for (const task of hideTasks) {
    const taskCell = dismissButton._panelProgressBars.get(task.session_id).get_parent();
    taskCell['button-press-event'](taskCell, ctrlClick);
}
workspaceTarget(dismissButton, 2)['button-press-event'](workspaceTarget(dismissButton, 2), leftClick);
const dismissRecovery = recoveryPointers.at(-1);
check(dismissRecovery.visible && dismissButton._recoveryWorkspace === 2, 'recovery box is open for W2');
const stagePress = target => captured['captured-event'](captured,
    {type: () => Clutter.EventType.BUTTON_PRESS, target});
check(stagePress(recoveryCells(dismissRecovery)[0]) === Clutter.EVENT_PROPAGATE && !dismissRecovery.destroyed,
    'a click inside the recovery box keeps it open');
check(stagePress(workspaceTarget(dismissButton, 4)) === Clutter.EVENT_PROPAGATE && !dismissRecovery.destroyed,
    'a click on the taskbar keeps the recovery box open');
check(stagePress(new Actor()) === Clutter.EVENT_PROPAGATE && dismissRecovery.destroyed &&
    dismissButton._recoveryWorkspace === null,
    'a click anywhere else dismisses the recovery box and still propagates');
check(!captured['captured-event'], 'dismissal releases the stage click watcher');
print('PASS: outside click dismisses the workspace recovery box, inside and taskbar clicks keep it.');

// Count hidden tasks independently for each workspace, including while recovery is open.
const countButton = Object.assign({_iconsDir: iconsDir, _box: new Actor(), _syncTaskHover: () => {}}, owners.updater);
const countTasks = [...hideTasks, {session_id: 'hide-c', workspace: 2, phase: 'DONE'}];
const countPayload = {providers: [{kind: 'codex', agents: countTasks}]};
const hiddenCount = (workspace) => workspaceTarget(countButton, workspace)?.children
    .find(actor => actor.style_class === 'ams-panel-workspace-hidden-count')?.text;
countButton._updatePanelProgress(countPayload, false);
check(hiddenCount(2) === undefined && hiddenCount(4) === undefined, 'no badge appears at zero hidden tasks');
for (const [key, w2Count, w4Count] of [['hide-a', '1', undefined], ['hide-c', '2', undefined], ['hide-b', '2', '1']]) {
    const taskCell = countButton._panelProgressBars.get(key).get_parent();
    taskCell['button-press-event'](taskCell, ctrlClick);
    check(hiddenCount(2) === w2Count && hiddenCount(4) === w4Count,
        `hiding ${key} updates only the relevant workspace count`);
}
const countedTarget = workspaceTarget(countButton, 2);
check(countedTarget.vertical && countedTarget.children[0].text === '2' && !countedTarget.children[0].reactive &&
    countedTarget.children[1].text === 'W2', 'the counter is above W2 within its existing click target');
const countStyle = stylesheet.match(/\.ams-panel-workspace-hidden-count\s*\{([^}]+)\}/)?.[1] || '';
check(/color:\s*#2dd4bf;/.test(countStyle) && /font-size:\s*10px;/.test(countStyle), 'count is small and teal');
countedTarget['button-press-event'](countedTarget, leftClick);
check(hiddenCount(2) === '2' && hiddenCount(4) === '1', 'opening recovery keeps both badges');
const countedCell = countButton._panelProgressBars.get('hide-a').get_parent();
countedCell['button-press-event'](countedCell, ctrlClick);
check(hiddenCount(2) === '1' && hiddenCount(4) === '1', 'restoring one task in a workspace decrements its count');
const lastCountedCell = countButton._panelProgressBars.get('hide-c').get_parent();
lastCountedCell['button-press-event'](lastCountedCell, ctrlClick);
check(hiddenCount(2) === undefined && hiddenCount(4) === '1', 'restoring the last hidden task removes only that badge');
countButton._updatePanelProgress({providers: [{kind: 'codex', agents: countTasks.map(task => ({...task, workspace: 2}))}]}, false);
check(hiddenCount(2) === '1' && hiddenCount(4) === undefined, 'moving a hidden task transfers its count to the new workspace');
countButton._updatePanelProgress({providers: [{kind: 'codex', agents: [countTasks[0]]}]}, false);
check(hiddenCount(2) === undefined, 'a removed hidden task no longer contributes to the count');
print('PASS: small teal per-workspace counts track hiding, popup state, restoration and task moves.');

// Restart the panel against a real temporary state file with initially missing directories.
const persistenceDir = StateGLib.dir_make_tmp('acc-panel-hide-XXXXXX');
const stateFile = Gio.File.new_for_path(`${persistenceDir}/tracker/model-status-hidden-instances.json`);
const startPersistencePanel = (file = stateFile) => Object.assign({
    _iconsDir: iconsDir, _box: new Actor(), _syncTaskHover: () => {}, _file: file.get_parent().get_child('model_status_bar.json'),
}, owners.updater);
const pressTaskCtrl = (panel, key) => {
    const cell = panel._panelProgressBars.get(key).get_parent();
    return cell['button-press-event'](cell, ctrlClick);
};
const persistedAgent = {session_id: 'persistent-session-id', note_id: 'persistent-note', workspace: 2, phase: 'DONE'};
const persistencePayload = {providers: [{kind: 'codex', agents: [persistedAgent]}]};
try {
    const beforeRestart = startPersistencePanel();
    beforeRestart._updatePanelProgress(persistencePayload, false);
    check(visibleBars(beforeRestart._panelProgress).length === 1, 'first-run state starts with the task visible');
    pressTaskCtrl(beforeRestart, persistedAgent.session_id);
    check(visibleBars(beforeRestart._panelProgress).length === 0, 'Ctrl-click hides the task before restart');
    beforeRestart._panelProgress.destroy();

    const afterRestart = startPersistencePanel();
    afterRestart._updatePanelProgress(null, false);
    afterRestart._updatePanelProgress({providers: [{kind: 'codex', agents: [
        {...persistedAgent, workspace: 4, note_id: 'resumed-note'},
        {...persistedAgent, session_id: 'different-session', workspace: 4},
    ]}]}, false);
    check(visibleBars(afterRestart._panelProgress).map(bar => bar._amsAgent.session_id).join() === 'different-session',
        'restarted panel keeps the resumed session hidden after initially empty status, without hiding unrelated tasks');
    const resumedWorkspace = workspaceTarget(afterRestart, 4);
    check(resumedWorkspace.children[0].text === '1', 'the restored hidden count follows the current workspace');
    resumedWorkspace['button-press-event'](resumedWorkspace, leftClick);
    pressTaskCtrl(afterRestart, persistedAgent.session_id);
    check(visibleBars(afterRestart._panelProgress).length === 2, 'Ctrl-click restores the previously saved task');
    afterRestart._panelProgress.destroy();

    const afterRestore = startPersistencePanel();
    afterRestore._updatePanelProgress(persistencePayload, false);
    check(visibleBars(afterRestore._panelProgress).length === 1, 'restoration remains visible across the next restart');
    afterRestore._panelProgress.destroy();

    const anonymousPayload = {providers: [{kind: 'codex', agents: [{workspace: 2, phase: 'DONE'}]}]};
    const anonymousPanel = startPersistencePanel();
    anonymousPanel._updatePanelProgress(anonymousPayload, false);
    pressTaskCtrl(anonymousPanel, [...anonymousPanel._panelProgressBars.keys()][0]);
    check(visibleBars(anonymousPanel._panelProgress).length === 0, 'a task without an ID can still be hidden on this panel');
    anonymousPanel._panelProgress.destroy();
    const replacementPanel = startPersistencePanel();
    replacementPanel._updatePanelProgress(anonymousPayload, false);
    check(visibleBars(replacementPanel._panelProgress).length === 1, 'an anonymous slot cannot hide a new task after restart');
    replacementPanel._panelProgress.destroy();

    StateGLib.file_set_contents(stateFile.get_path(), '{broken-json');
    const recoveredPanel = startPersistencePanel();
    recoveredPanel._updatePanelProgress(persistencePayload, false);
    check(visibleBars(recoveredPanel._panelProgress).length === 1, 'unreadable saved state starts with a usable panel');
    pressTaskCtrl(recoveredPanel, persistedAgent.session_id);
    recoveredPanel._panelProgress.destroy();
    const repairedPanel = startPersistencePanel();
    repairedPanel._updatePanelProgress(persistencePayload, false);
    check(visibleBars(repairedPanel._panelProgress).length === 0, 'the next successful hide replaces malformed state');
    repairedPanel._panelProgress.destroy();

    const blockedFile = stateFile.get_child('model-status-hidden-instances.json');
    const blockedPanel = startPersistencePanel(blockedFile);
    blockedPanel._updatePanelProgress(persistencePayload, false);
    pressTaskCtrl(blockedPanel, persistedAgent.session_id);
    check(visibleBars(blockedPanel._panelProgress).length === 1, 'a failed save leaves the panel in its previous state');
    blockedPanel._panelProgress.destroy();
} finally {
    if (stateFile.query_exists(null)) {
        stateFile.delete(null);
        stateFile.get_parent().delete(null);
    }
    StateGLib.rmdir(persistenceDir);
}
print('PASS: hiding and restoration survive panel restarts with late ACC data.');

// Hidden tasks start minimized at login and can be opened while they stay in recovery.
const minimizedSequences = [];
const restoredSequences = [];
const mockWindowActor = (sequence, instance = '', minimized = false) => {
    const window = {
        minimized,
        get_stable_sequence: () => sequence,
        get_workspace: () => true,
        get_frame_rect: () => ({width: 0, height: 0}),
        get_wm_class_instance: () => instance,
        minimize: () => {
            window.minimized = true;
            minimizedSequences.push(sequence);
            if (shell.display.focus_window === window)
                shell.display.focus_window = null;
        },
        unminimize: () => {
            window.minimized = false;
            restoredSequences.push(sequence);
        },
    };
    return {meta_window: window};
};
const minimizeDir = StateGLib.dir_make_tmp('acc-panel-minimize-XXXXXX');
const minimizeStateFile = Gio.File.new_for_path(`${minimizeDir}/tracker/model-status-hidden-instances.json`);
const startMinimizePanel = () => Object.assign({
    _iconsDir: iconsDir, _box: new Actor(), _syncTaskHover: () => {},
    _file: minimizeStateFile.get_parent().get_child('model_status_bar.json'),
    menu: {close: () => {}},
}, owners.updater, owners.focus);
const clickMinimizeTask = (panel, key) => {
    const cell = panel._panelProgressBars.get(key).get_parent();
    return cell['button-press-event'](cell, leftClick);
};
try {
    // ACC launches the hidden login terminal minimized, before the task row arrives.
    StateGLib.mkdir_with_parents(minimizeStateFile.get_parent().get_path(), 0o700);
    StateGLib.file_set_contents(minimizeStateFile.get_path(), JSON.stringify(['start-hidden']));
    currentWindows = [mockWindowActor(101, 'acc-hidden-startup:start-hidden', true), mockWindowActor(102)];
    minimizedSequences.length = 0;
    const startTasks = [
        {session_id: 'start-hidden', windowSequence: 101, workspace: 2, phase: 'RUNNING', run_active: true},
        {session_id: 'start-visible', windowSequence: 102, workspace: 2, phase: 'RUNNING', run_active: true},
    ];
    const startPanel = startMinimizePanel();
    startPanel._updatePanelProgress(null, false);
    const startupWindow = currentWindows[0].meta_window;
    check(startupWindow.minimized && startupWindow._accTaskbarHidden === true,
        'the login window stays minimized and out of tiling before ACC publishes a task row');
    startPanel._updatePanelProgress({providers: [{kind: 'codex', agents: startTasks}]}, false);
    check(!currentWindows[1].meta_window.minimized && !currentWindows[1].meta_window._accTaskbarHidden,
        'the visible sibling remains open and eligible for tiling');
    const startWorkspace = workspaceTarget(startPanel, 2);
    startWorkspace['button-press-event'](startWorkspace, leftClick);
    check(clickMinimizeTask(startPanel, 'start-hidden') === Clutter.EVENT_STOP &&
        !startupWindow.minimized && shell.display.focus_window === startupWindow,
        'plain recovery click opens and focuses the exact hidden terminal');
    const startPayload = {providers: [{kind: 'codex', agents: startTasks}]};
    startPanel._updatePanelProgress(null, true);
    startPanel._updatePanelProgress(startPayload, false);
    check(!startupWindow.minimized && minimizedSequences.length === 0 &&
        startPanel._hiddenPanelTasks.has('start-hidden') && startupWindow._accTaskbarHidden,
        'metadata loss and refresh leave the terminal open and its tile hidden');
    workspaceTarget(startPanel, 2)['button-press-event'](workspaceTarget(startPanel, 2), leftClick);
    shell.display.focus_window = currentWindows[1].meta_window;
    clickMinimizeTask(startPanel, 'start-hidden');
    check(!startupWindow.minimized && shell.display.focus_window === startupWindow,
        'clicking an open but unfocused hidden terminal focuses it');
    clickMinimizeTask(startPanel, 'start-hidden');
    check(startupWindow.minimized && minimizedSequences.join() === '101',
        'clicking the focused hidden terminal minimizes it again');
    clickMinimizeTask(startPanel, 'start-hidden');
    check(!startupWindow.minimized, 'a hidden task can be reopened repeatedly');
    startPanel._panelProgress.destroy();

    const reloadedPanel = startMinimizePanel();
    // A fresh Shell no longer has the previous Meta.Window's JavaScript properties.
    delete startupWindow._accTaskbarHidden;
    reloadedPanel._updatePanelProgress(null, false);
    reloadedPanel._updatePanelProgress(startPayload, false);
    check(!startupWindow.minimized && minimizedSequences.join() === '101',
        'starting the extension again leaves an already open login terminal alone');
    const reloadedWorkspace = workspaceTarget(reloadedPanel, 2);
    reloadedWorkspace['button-press-event'](reloadedWorkspace, leftClick);
    restoredSequences.length = 0;
    pressTaskCtrl(reloadedPanel, 'start-hidden');
    check(restoredSequences.join() === '101' && startupWindow._accTaskbarHidden === false,
        'Ctrl-click in the recovery menu releases the terminal for tiling and shows it on the bar');
    pressTaskCtrl(reloadedPanel, 'start-hidden');
    check(startupWindow.minimized && minimizedSequences.join() === '101,101',
        'explicitly hiding the restored tile minimizes its terminal');
    currentWindows = [mockWindowActor(103)];
    reloadedPanel._updatePanelProgress({providers: [{kind: 'codex', agents: [
        {...startTasks[0], windowSequence: 103}]}]}, false);
    check(!currentWindows[0].meta_window.minimized && reloadedPanel._hiddenPanelTasks.has('start-hidden'),
        'reopening a session after login preserves its hidden tile and leaves the new terminal open');
    reloadedPanel._panelProgress.destroy();

    // Runtime hide: Ctrl+click minimizes the window once, and re-hiding minimizes again.
    StateGLib.file_set_contents(minimizeStateFile.get_path(), '[]');
    currentWindows = [mockWindowActor(201), mockWindowActor(202)];
    minimizedSequences.length = 0;
    const runtimeTasks = [
        {session_id: 'rt-a', windowSequence: 201, workspace: 2, phase: 'DONE'},
        {session_id: 'rt-b', windowSequence: 202, workspace: 2, phase: 'DONE'},
    ];
    const runtimePanel = startMinimizePanel();
    runtimePanel._updatePanelProgress({providers: [{kind: 'codex', agents: runtimeTasks}]}, false);
    check(minimizedSequences.length === 0, 'visible tasks are not minimized at startup');
    const rtCell = runtimePanel._panelProgressBars.get('rt-a').get_parent();
    check(rtCell['button-press-event'](rtCell, ctrlClick) === Clutter.EVENT_STOP,
        'Ctrl+click hide still consumes the task event');
    check(minimizedSequences.join() === '201', 'hiding a task minimizes its CLI window at the same time');
    runtimePanel._updatePanelProgress({providers: [{kind: 'codex', agents: runtimeTasks}]}, false);
    check(minimizedSequences.join() === '201', 'the refresh after hiding does not minimize twice');
    currentWindows[0].meta_window.minimized = false;
    runtimePanel._updatePanelProgress({providers: [{kind: 'codex', agents: runtimeTasks}]}, false);
    check(!currentWindows[0].meta_window.minimized && minimizedSequences.join() === '201',
        'refresh leaves a hidden terminal open when raised outside the popup');
    const runtimeWorkspace = workspaceTarget(runtimePanel, 2);
    runtimeWorkspace['button-press-event'](runtimeWorkspace, leftClick);
    pressTaskCtrl(runtimePanel, 'rt-a');
    minimizedSequences.length = 0;
    pressTaskCtrl(runtimePanel, 'rt-a');
    check(minimizedSequences.join() === '201', 're-hiding minimizes the window again after it was restored');
    check(runtimePanel._hiddenPanelTasks.has('rt-a'), 'the task stays hidden after re-hiding');
    runtimePanel._panelProgress.destroy();
} finally {
    currentWindows = [];
    if (minimizeStateFile.query_exists(null)) {
        minimizeStateFile.delete(null);
        minimizeStateFile.get_parent().delete(null);
    }
    StateGLib.rmdir(minimizeDir);
}
print('PASS: hidden terminals start minimized and stay open after recovery clicks and refresh.');

// Hidden login windows are minimized at login, so their submenu tiles carry the red square by default.
StateGLib.mkdir_with_parents(minimizeStateFile.get_parent().get_path(), 0o700);
StateGLib.file_set_contents(minimizeStateFile.get_path(), JSON.stringify(['sub-hidden']));
currentWindows = [mockWindowActor(301, 'acc-hidden-startup:sub-hidden', true)];
const subTasks = [{session_id: 'sub-hidden', windowSequence: 301, workspace: 2, phase: 'RUNNING',
    run_active: true, minimized: true}];
const subPanel = startMinimizePanel();
subPanel._updatePanelProgress({providers: [{kind: 'codex', agents: subTasks}]}, false);
workspaceTarget(subPanel, 2)['button-press-event'](workspaceTarget(subPanel, 2), leftClick);
const subCell = subPanel._panelProgressBars.get('sub-hidden').get_parent();
check(subCell.get_parent().style_class === 'ams-panel-recovery-row' &&
    (subCell.styles || []).includes('ams-panel-task-minimized'),
    'a hidden login window shows the red square in the hidden-tasks submenu by default');
subTasks[0].minimized = false;
subPanel._updatePanelProgress({providers: [{kind: 'codex', agents: subTasks}]}, false);
check(!(subCell.styles || []).includes('ams-panel-task-minimized'),
    'raising the hidden window clears the submenu tile shading');
subPanel._panelProgress.destroy();
currentWindows = [];
minimizeStateFile.delete(null);
minimizeStateFile.get_parent().delete(null);
StateGLib.rmdir(minimizeDir);
print('PASS: hidden-at-login minimized windows are red in the submenu until restored.');

// Use the real reconstructed bar and pass its updated task details to the popup owner.
const completionCalls = [];
const completionPanel = Object.assign({
    _iconsDir: iconsDir, _box: new Actor(), _syncTaskHover: () => {},
    _showTaskConfirmation: (...args) => completionCalls.push(args),
}, owners.updater);
const completionAgent = {session_id: 'click-complete', note_id: 'linked-note', workspace: 4, phase: 'RUNNING'};
const completionProvider = {kind: 'codex', agents: [completionAgent]};
completionPanel._updatePanelProgress({providers: [completionProvider]}, false);
const completionTile = completionPanel._panelProgressBars.get(completionAgent.session_id).get_parent();
const finishedCompletionAgent = {...completionAgent, phase: 'DONE'};
const finishedCompletionProvider = {...completionProvider, agents: [finishedCompletionAgent]};
completionPanel._updatePanelProgress({providers: [finishedCompletionProvider]}, false);
check(completionTile['button-press-event'](completionTile,
    {get_button: () => 1, get_state: () => Clutter.ModifierType.MOD1_MASK}) === Clutter.EVENT_STOP,
    'Alt-click on the rendered bar consumes the click');
check(completionCalls.length === 1 && completionCalls[0][0] === completionTile &&
    completionCalls[0][1] === finishedCompletionAgent && completionCalls[0][2] === finishedCompletionProvider,
    'the rendered bar routes the latest payload and the clicked anchor to confirmation');
print('PASS: rendered taskbar wires Left Alt-click to current-instance confirmation.');

// A published prompt needing an answer opens a native external row for its exact terminal.
const focusedQuestions = [];
const questionButton = Object.assign({_iconsDir: iconsDir, _box: new Actor(),
    _syncTaskHover: () => {}, _focusAgent: id => focusedQuestions.push(id)}, owners.updater);
const asking = {session_id: 'asking', note_id: 'asking-note', windowSequence: 24, kind: 'vibe',
    workspace: 5, phase: 'ATTN', phase_reason: 'awaiting-user-answer'};
const approval = {session_id: 'approval', note_id: 'approval-note', workspace: 2,
    phase: 'ATTN', phase_reason: 'attention-pulse'};
const questionPayload = {providers: [{kind: 'vibe', agents: [asking, approval]}]};
questionButton._updatePanelProgress(questionPayload, false);
const questionRow = recoveryPointers.at(-1);
const questionBox = questionRow.children[0];
const questionCell = questionBox.children.find(cell => cell._amsBar?._amsAgent.session_id === 'asking');
check(questionRow.chrome && questionRow.visible && questionRow.side === St.Side.BOTTOM &&
    questionBox.style_class.includes('ams-panel-questions') && questionCell,
    'a question creates a native external row above the panel');
check(questionBox.children.filter(cell => cell._amsBar).length === 1 &&
    visibleBars(questionButton._panelProgress).map(bar => bar._amsAgent.session_id).join() === 'approval',
    'only agent questions move into the separate row');
questionCell['button-press-event'](questionCell, leftClick);
check(focusedQuestions.join() === '24', 'clicking the question focuses the exact asking terminal');
const questionBar = questionCell._amsBar;
questionButton._applyPanelProgressPulse(0);
const baseLogo = questionBar._amsLogo.opacity;
questionButton._applyPanelProgressPulse(1500);
check(questionBar.opacity === 255 && questionBar._amsLogo.opacity > baseLogo &&
    questionBar._amsRuntimeLabel.text === 'INPUT',
    'input label stays visible, progress bar stays steady, and background logo flashes brightly while the question is pending');
questionButton._updatePanelProgress(questionPayload, false);
check(!questionRow.destroyed && recoveryPointers.at(-1) === questionRow,
    'progress refresh preserves the native question row and its click target');
asking.phase = 'RUNNING';
asking.phase_reason = '';
questionButton._updatePanelProgress(questionPayload, false);
check(questionRow.destroyed && visibleBars(questionButton._panelProgress)
    .some(bar => bar._amsAgent.session_id === 'asking'), 'answering removes the row and returns the session to its workspace');
print('PASS: external question row, exact focus, animation, and answer lifecycle.');

// Recovery must leave the external question visible and out of the ordinary workspace tiles.
const pinnedQuestion = (button, id) => {
    const popup = button._panelQuestionPopup || button._panelRecoveryPopup;
    const bar = button._panelProgressBars.get(id);
    return popup?.visible && bar && popup.contains(bar) &&
        bar.get_parent().get_parent().style_class.includes('ams-panel-questions') &&
        !visibleBars(button._panelProgress).some(tile => tile._amsAgent.session_id === id);
};
// Exercise the reported Antigravity picker through desktop clicks and layout changes.
const qButton = Object.assign({_iconsDir: iconsDir, _box: new Actor(), _syncTaskHover: () => {},
    _focusAgent: () => {}}, owners.updater);
const qAsking = {session_id: 'q-ask', note_id: 'q-note', windowSequence: 30, kind: 'antigravity',
    workspace: 5, phase: 'ATTN', phase_reason: 'awaiting-user-answer'};
const qOther = {session_id: 'q-other', note_id: 'q-other-note', workspace: 2, phase: 'RUNNING'};
const qPayload = extra => ({providers: [{kind: 'antigravity', agents: extra ? [qAsking, qOther] : [qAsking]}]});
qButton._updatePanelProgress(qPayload(false), false);
const qRow = recoveryPointers.at(-1);
check(qButton._panelQuestionPopup === qRow && qRow.visible, 'question row opens automatically');
const qPress = target => qButton._onRecoveryStageEvent(captured,
    {type: () => Clutter.EventType.BUTTON_PRESS, target});
check(qPress(qRow.children[0]) === Clutter.EVENT_PROPAGATE && !qRow.destroyed,
    'a click inside the question row keeps it open');
check(qPress(new Actor()) === Clutter.EVENT_PROPAGATE && !qRow.destroyed && pinnedQuestion(qButton, 'q-ask'),
    'outside clicks propagate without dismissing the question');
check(!qButton._panelProgress.children.length, 'a question alone reserves no bottom workspace or separator');
qButton._updatePanelProgress(qPayload(true), false);
check(pinnedQuestion(qButton, 'q-ask') && qButton._panelProgress.children.length === 1,
    'adding a running session leaves only its workspace on the bottom');
qOther.phase = 'DONE';
qButton._updatePanelProgress(qPayload(true), false);
check(pinnedQuestion(qButton, 'q-ask'), 'another session finishing leaves the question above the bar');
qButton._searchTokens = ['unmatched'];
qButton._updatePanelProgress(qPayload(true), true);
check(pinnedQuestion(qButton, 'q-ask') && !qButton._panelProgress.children.length,
    'search and a stale refresh keep pending questions external');
qButton._searchTokens = [];
qAsking.phase = 'RUNNING';
qAsking.phase_reason = '';
qButton._updatePanelProgress(qPayload(true), false);
check(!qButton._panelQuestionPopup && visibleBars(qButton._panelProgress).length === 2,
    'the answered session rejoins the bar');
qButton._panelProgressBars.get('q-other').get_parent().hover = true;
qAsking.phase = 'ATTN';
qAsking.phase_reason = 'awaiting-user-answer';
qButton._updatePanelProgress(qPayload(true), false);
check(pinnedQuestion(qButton, 'q-ask'), 'hovering another session cannot delay a new question');
qButton._setPanelTaskHidden('q-ask', true);
check(pinnedQuestion(qButton, 'q-ask'), 'even a normally hidden session can ask a question');
qAsking.phase = 'DONE';
qButton._updatePanelProgress(qPayload(true), false);
check(!qButton._panelQuestionPopup && visibleBars(qButton._panelProgress).length === 1,
    'answering preserves the original hidden preference');
print('PASS: outside clicks, layout, hover, visibility and search preserve external Antigravity questions.');

const w2Hidden = {session_id: 'hidden-w2', note_id: 'hidden-w2-note', workspace: 2, phase: 'DONE'};
const w4Hidden = {session_id: 'hidden-w4', note_id: 'hidden-w4-note', workspace: 4, phase: 'DONE'};
questionPayload.providers[0].agents.push(w2Hidden, w4Hidden);
asking.phase = 'ATTN';
asking.phase_reason = 'awaiting-user-answer';
questionButton._updatePanelProgress(questionPayload, false);
questionButton._setPanelTaskHidden('hidden-w2', true);
questionButton._setPanelTaskHidden('hidden-w4', true);
const defaultQuestionRow = questionButton._panelQuestionPopup;
check(defaultQuestionRow?.visible, 'questions are automatically shown without expanding a workspace');
workspaceTarget(questionButton, 2)['button-press-event'](workspaceTarget(questionButton, 2), leftClick);
let activeRecovery = questionButton._panelRecoveryPopup;
check(pinnedQuestion(questionButton, 'asking') &&
    activeRecovery?.anchor.text === 'W2' && activeRecovery.visible,
    'W2 hidden sessions share the popup while a question is still pending');
questionButton._updatePanelProgress(questionPayload, false);
check(questionButton._panelRecoveryPopup === activeRecovery && pinnedQuestion(questionButton, 'asking'),
    'refresh preserves questions while W2 is expanded');
questionButton._dismissRecoveryOutside(new Actor());
check(!questionButton._panelRecoveryPopup && pinnedQuestion(questionButton, 'asking'),
    'outside clicks close only workspace recovery');
workspaceTarget(questionButton, 2)['button-press-event'](workspaceTarget(questionButton, 2), leftClick);
activeRecovery = questionButton._panelRecoveryPopup;
workspaceTarget(questionButton, 4)['button-press-event'](workspaceTarget(questionButton, 4), leftClick);
check(activeRecovery.destroyed && pinnedQuestion(questionButton, 'asking') &&
    questionButton._panelRecoveryPopup?.anchor.text === 'W4',
    'switching to W4 keeps the question row visible');
activeRecovery = questionButton._panelRecoveryPopup;
workspaceTarget(questionButton, 4)['button-press-event'](workspaceTarget(questionButton, 4), leftClick);
check(activeRecovery.destroyed && !questionButton._panelRecoveryPopup && questionButton._panelQuestionPopup?.visible,
    'closing hidden workspace sessions preserves the question row');
workspaceTarget(questionButton, 2)['button-press-event'](workspaceTarget(questionButton, 2), leftClick);
asking.phase = 'RUNNING';
asking.phase_reason = '';
questionButton._updatePanelProgress(questionPayload, false);
workspaceTarget(questionButton, 2)['button-press-event'](workspaceTarget(questionButton, 2), leftClick);
check(!questionButton._panelRecoveryPopup && !questionButton._panelQuestionPopup,
    'a question answered while a workspace is expanded stays gone when that workspace closes');
print('PASS: pending questions stay visible with W2 and W4 recovery.');

// Replay visibility changes for a Vibe task and another Vibe task with the same title.
const hiddenDetailsButton = Object.assign({_iconsDir: iconsDir, _box: new Actor(), _syncTaskHover: () => {},
    _codexLimitFile: {load_contents: () => [false]}}, owners.updater);
const detailBase = {workspace: 5, project_tag: 'ACC', branch: 'fix/resize-cap',
    title: 'Fix workflow resize cap', phase: 'RUNNING', run_active: true,
    session_context: {kind: 'goal', text: 'Keep the workflow within the console bounds'},
    task_time_estimate: {status: 'estimated', label: '~7m left'}};
const hiddenVibe = {...detailBase, kind: 'vibe', session_id: 'vibe-a', instance: '1', windowSequence: 10};
const otherVibe = {...hiddenVibe, session_id: 'vibe-b', instance: '2', windowSequence: 6};
const hiddenCodex = {...detailBase, kind: 'codex', session_id: 'codex-a', codex_instance: 2,
    task_time_estimate: {...detailBase.task_time_estimate}, title: 'Codex control', windowSequence: 8,
    model: 'gpt-6.2-sol', reasoning_effort: 'high'};
const hiddenDetailsPayload = {codexInstanceCount: 2, providers: [
    {kind: 'vibe', label: 'Mistral Vibe', agents: [hiddenVibe, otherVibe]},
    {kind: 'codex', label: 'Codex', agents: [hiddenCodex]},
]};
hiddenDetailsButton._updatePanelProgress(hiddenDetailsPayload, false);
pressTaskCtrl(hiddenDetailsButton, hiddenVibe.session_id);
pressTaskCtrl(hiddenDetailsButton, hiddenCodex.session_id);
const detailsTarget = workspaceTarget(hiddenDetailsButton, 5);
check(detailsTarget.children[0].text === '2', 'count one badge per hidden session');
detailsTarget['button-press-event'](detailsTarget, leftClick);
const detailsPopup = hiddenDetailsButton._panelRecoveryPopup;
check(recoveryCells(detailsPopup).length === 2, 'show one recovery tile for each hidden session');
check(visibleBars(hiddenDetailsButton._panelProgress).map(bar => bar._amsAgent.session_id).join() === 'vibe-b',
    'the other Vibe terminal stays on the taskbar and hidden sessions stay in the popup');
for (const [agent, instance] of [[hiddenVibe, 'VA1'], [hiddenCodex, 'CX2']]) {
    const row = recoveryCells(detailsPopup).find(cell => cell._amsBar._amsAgent === agent).get_parent();
    const detail = row.children.find(child => child instanceof PopupMenu.PopupBaseMenuItem);
    check(detail, `hidden ${agent.kind} row renders its details without a second hover popup`);
    const content = detail.children[0].children[1];
    const fields = content.children[0].children.map(actor => actor.text).filter(Boolean);
    check([instance, agent.project_tag, agent.title, `(${agent.branch})`, agent.task_time_estimate.label]
        .every(value => fields.includes(value)) && content.children[1].text === agent.session_context.text,
        `hidden ${agent.kind} row shows its identity, project, title, branch, estimate and goal`);
    const modelLabel = content.children[2];
    check(agent === hiddenCodex ? modelLabel.visible && modelLabel.text === 'gpt-6.2-sol · high'
        : !modelLabel.visible, `hidden ${agent.kind} row shows available model details`);
    if (agent === hiddenCodex)
        agent.reasoning_effort = 'low';
    agent.task_time_estimate.label = '~3m left';
    hiddenDetailsButton._updatePanelProgress(hiddenDetailsPayload, false);
    check(content.children[0].children.at(-1).text === '~3m left',
        'changing details are refreshed inside the same open popup');
    if (agent === hiddenCodex)
        check(modelLabel.text === 'gpt-6.2-sol · low', 'the open recovery row refreshes reasoning effort');
}
pressTaskCtrl(hiddenDetailsButton, hiddenVibe.session_id);
check(visibleBars(hiddenDetailsButton._panelProgress).map(bar => bar._amsAgent.session_id).sort().join() === 'vibe-a,vibe-b' &&
    workspaceTarget(hiddenDetailsButton, 5).children[0].text === '1',
    'restoring one Vibe session leaves the other hidden entry in place');
print('PASS: one full detailed recovery entry per hidden task, with live Codex and Vibe details.');
