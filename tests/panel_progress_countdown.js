// panel_progress_countdown.js - Rate-limit launch countdown above the bar.
// Evaluated in the shared panel_progress harness scope, in file order.


const capacityAgent = {
    session_id: 'capacity-wait',
    workspace: 2,
    phase: 'RATE',
    run_active: false,
    model_at_capacity: true,
    paused_elapsed_seconds: 3287,
    workflow: {phase_completed: 2, phase_total: 3},
};
const capacityProvider = {kind: 'codex', agents: [capacityAgent]};
button._updatePanelProgress({providers: [capacityProvider]}, false);
const capacityTimer = button._panelProgressBars.get('capacity-wait')._amsRuntimeLabel;
const hoverTask = {...capacityAgent, model: 'GPT-6.3 Astra', reasoning_effort: 'high', category: 'bugfix'};
const hoverDetails = button._agentMenuItem(hoverTask, capacityProvider, 1, false)._amsTaskProgress;
check(hoverDetails.modelLabel.clutter_text.use_markup === true &&
    hoverDetails.modelLabel.clutter_text.markup === 'GPT-6.3 Astra · high · <span foreground="#f87171">BUGFIX</span>',
    'hover model line renders the category word in ALL CAPS in its task color via clutter_text.set_markup');
owners.updateTaskProgress(hoverDetails, {...hoverTask, category: 'unknown'});
check(hoverDetails.modelLabel.clutter_text.use_markup === false && hoverDetails.modelLabel.text === 'GPT-6.3 Astra · high',
    'unknown category clears the previous markup and restores plain text');
owners.updateTaskProgress(hoverDetails, {...hoverTask, category: 'config', model: '', reasoning_effort: ''});
check(hoverDetails.modelLabel.visible && hoverDetails.modelLabel.clutter_text.use_markup === true &&
    hoverDetails.modelLabel.clutter_text.markup === '<span foreground="#fbbf24">CONFIG</span>', 'category alone has no separators');
owners.updateTaskProgress(hoverDetails, {...hoverTask, category: 'feature', category_color: '4ade80', model: 'A & B'});
check(hoverDetails.modelLabel.clutter_text.use_markup === true &&
    hoverDetails.modelLabel.clutter_text.markup === 'A &amp; B · high · <span foreground="#4ade80">FEATURE</span>',
    'published category_color wins and model text is markup-escaped');
const capacityBadge = button._agentMenuItem(capacityAgent, capacityProvider, 1, false)._amsTaskProgress.badge;
check(capacityTimer.text === '00:54' && capacityBadge.text === '[2/3] RATE · 54:47',
    `capacity wait keeps its timer on the tile and popup; got ${capacityTimer.text}, ${capacityBadge.text}`);
button._applyPanelProgressPulse(Date.now() + 3600000);
check(capacityTimer.visible && capacityTimer.text === '00:54',
    'capacity clock holds while the model remains unavailable');
button._updatePanelProgress(null, false);

// A rate-limited launch countdown uses the upper timer and leaves the lower estimate blank.
const savedResetNow = Date.now;
const resetReference = Date.parse('2026-10-14T12:00:00Z');
Date.now = () => resetReference;
const resetAgents = [
    {session_id: 'reset-rate', workspace: 2, monitor: 0, window_display_id: 1, phase: 'RATE',
        run_active: false, goal_active: true, queued_reset_at: new Date(resetReference + (2 * 3600 + 45 * 60 + 50) * 1000).toISOString(),
        task_time_estimate: {status: 'estimated', label: '~9m left'}, workflow: {fraction: 0.4}},
    {session_id: 'reset-running', workspace: 2, monitor: 0, window_display_id: 2, phase: 'RUNNING',
        run_active: true, goal_active: false, run_started_at: new Date(resetReference - 60 * 1000).toISOString(),
        task_time_estimate: {status: 'estimated', label: '~5m left'}, workflow: {fraction: 0.2}},
];
const resetPayload = {providers: [{kind: 'codex', agents: resetAgents}]};
button._updatePanelProgress(resetPayload, false);
const resetCell = button._panelProgressBars.get('reset-rate').get_parent();
const runningCell = button._panelProgressBars.get('reset-running').get_parent();
const resetUpper = resetCell._amsBar._amsRuntimeLabel;
const resetLower = resetCell._amsBar._amsEstimateLabel;
const runningUpper = runningCell._amsBar._amsRuntimeLabel;
const runningLower = runningCell._amsBar._amsEstimateLabel;
check(resetUpper.style_class === 'ams-panel-agent-runtime' && resetUpper.y_align === Clutter.ActorAlign.START &&
    resetUpper.visible && resetUpper.text === '-02:45' && resetUpper.style === 'color: #b5d747;',
    'rate-limited launch countdown sits above the bar like the run timer');
check(resetLower.text === '' && !resetLower.visible, 'rate-limited bar does not show time left underneath');
check(runningUpper.text === '00:01' && runningUpper.style === 'color: #e6c200;' &&
    runningLower.text === '~5m' && runningLower.visible,
    'a neighboring run keeps its upper clock and lower remaining estimate');
for (const [seconds, expected] of [[1, '-00:01'], [59, '-00:01'], [60, '-00:01'], [61, '-00:01'],
    [3599, '-00:59'], [3600, '-01:00'], [3661, '-01:01'], [2 * 3600 + 47 * 60 + 55, '-02:47'],
    [100 * 3600, '-100:00']]) {
    resetAgents[0].queued_reset_at = new Date(resetReference + seconds * 1000).toISOString();
    button._updatePanelProgress(resetPayload, false);
    check(resetUpper.text === expected && resetUpper.visible && resetLower.text === '' && !resetLower.visible,
        `launch countdown ${seconds}s renders ${expected} without a lower estimate`);
    check(runningUpper.text === '00:01' && runningLower.text === '~5m',
        'countdown boundaries leave the neighboring run timers unchanged');
}
resetAgents[0].phase = 'INTERRUPTED';
resetAgents[0].queued_reset_at = new Date(resetReference + (2 * 3600 + 45 * 60 + 50) * 1000).toISOString();
button._updatePanelProgress(resetPayload, false);
check(resetUpper.text === '-02:45' && resetUpper.style === 'color: #ef4444;' && !resetLower.visible,
    'an interrupted wait keeps the red countdown and still hides time left');
for (const queued of ['', 'not-a-time', new Date(resetReference).toISOString(), new Date(resetReference - 1000).toISOString()]) {
    resetAgents[0].queued_reset_at = queued;
    resetAgents[0].phase = 'RATE';
    button._updatePanelProgress(resetPayload, false);
    check(resetUpper.text === '' && !resetUpper.visible && resetLower.text === '' && !resetLower.visible,
        'missing, invalid, or expired resets do not invent a countdown or a lower estimate');
    check(runningUpper.text === '00:01' && runningLower.text === '~5m' && runningLower.visible,
        'a rejected reset leaves the running neighbor timers in place');
}
resetAgents[0].queued_reset_at = new Date(resetReference + 125 * 1000).toISOString();
resetAgents[0].phase = 'WAITING';
button._updatePanelProgress(resetPayload, false);
check(resetUpper.text === '-00:02' && resetUpper.style === 'color: #b5d747;', 'two whole minutes remain above the bar');
button._applyPanelProgressPulse(resetReference + 60 * 1000);
check(resetUpper.text === '-00:01' && resetLower.text === '' && runningUpper.text === '00:02' && runningLower.text === '~5m',
    'the launch countdown ticks down a minute while the running estimate stays below its own bar');
button._updatePanelProgress({...resetPayload, updatedAt: new Date(resetReference).toISOString()}, true);
const staleResetText = resetUpper.text;
button._applyPanelProgressPulse(resetReference + 180 * 1000);
check(resetUpper.text === staleResetText && resetUpper.opacity === 128 && !resetLower.visible,
    'a stale launch countdown stays dim and does not keep ticking');
button._updatePanelProgress(resetPayload, false);
check(resetUpper.opacity === 255 && resetUpper.text === '-00:02', 'a fresh snapshot resumes the launch countdown');
Object.assign(resetAgents[0], {phase: 'RATE', run_active: false,
    workflow: {fraction: 1, phase_completed: 6, phase_total: 6},
    queued_reset_at: new Date(resetReference + 7200 * 1000).toISOString(),
    task_time_estimate: {status: 'estimated', label: '~9m left'}});
button._updatePanelProgress(resetPayload, false);
check(resetUpper.text === '' && !resetUpper.visible && resetLower.text === '' && !resetLower.visible,
    'finished work shows neither a launch countdown nor time left underneath');
const finishedBar = button._panelProgressBars.get('reset-rate');
finishedBar.queue_repaint();
const finishedRgb = finishedBar.draws.at(-1).color.slice(0, 3).map(channel => Math.round(channel * 255));
check(JSON.stringify(finishedRgb) !== '[244,114,182]', 'a finished plan is not painted with the rate-limit color');
check(runningUpper.text === '00:01' && runningLower.text === '~5m',
    'marking one plan finished leaves the running neighbor timers alone');
button._updatePanelProgress(null, false);
Date.now = savedResetNow;
print('PASS: rate-limit launch countdown above the bar, with no time left underneath.');
