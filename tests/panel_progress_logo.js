// panel_progress_logo.js - Background provider logo flash with steady instance number.
// Evaluated in the shared panel_progress harness scope, in file order.


// Running time belongs to its own agent, below that agent's unchanged drawing area.
const estimateAgents = [
    {session_id: 'estimate-a', workspace: 2, monitor: 0, window_display_id: 1, phase: 'RUNNING', run_active: true,
        task_time_estimate: {status: 'estimated', label: '~2m left'}, workflow: {fraction: .3}},
    {session_id: 'estimate-b', workspace: 2, monitor: 0, window_display_id: 2, phase: 'RUNNING', run_active: true,
        task_time_estimate: {status: 'estimated', label: '~1h 1m left'}, workflow: {fraction: .4}},
    {session_id: 'estimate-idle', workspace: 2, monitor: 0, window_display_id: 3, phase: 'DONE', run_active: false,
        task_time_estimate: {status: 'estimated', label: '~9m left'}, workflow: {fraction: 1}},
];
const estimatePayload = {providers: [{kind: 'codex', agents: estimateAgents}]};
button._updatePanelProgress(estimatePayload, false);
const estimateRow = button._panelProgress.children[0].children[1];
const estimateCells = estimateRow.children;
check(estimateCells.every(cell => cell.style_class === 'ams-panel-task-cell' && cell.width === 52 &&
    cell.layout_manager instanceof Clutter.BinLayout && cell.y_expand === true && cell.y_align === Clutter.ActorAlign.FILL && !cell.can_focus),
    'each bar/time cell retains the drawing width and full-height panel allocation');
check(JSON.stringify(estimateCells.map(cell => cell._amsBar._amsEstimateLabel.text)) === '["~2m","~1h1m",""]',
    'each running bar gets its own compact forecast, completed bar gets none');
for (const cell of estimateCells) {
    const bar = cell._amsBar;
    const estimate = bar._amsEstimateLabel;
    check(bar.style_class === 'ams-panel-progress-bar' && bar.width === 52 && bar.height === 11,
        'per-agent estimates preserve existing bar dimensions and pulse owner');
    check(estimate.style_class === 'ams-panel-agent-estimate' && estimate.x_align === Clutter.ActorAlign.END &&
        estimate.y_align === Clutter.ActorAlign.END && estimate.x_expand === true && !estimate.reactive,
        'forecast is right-aligned below its own bar, independent of bar opacity');
}

const progressBarStyle = stylesheet.match(/\.ams-panel-progress-bar\s*\{([^}]+)\}/)?.[1] || '';
check(/box-shadow:\s*0\s+\d+px\s+\d+px\s+0\s+rgba\(\s*0,\s*0,\s*0,\s*0?\.\d+\s*\);/.test(progressBarStyle),
    'panel progress bar carries a dark drop shadow for contrast over bright logos');

const instanceStyle = stylesheet.match(/\.ams-panel-agent-instance\s*\{([^}]+)\}/)?.[1] || '';
check(/font-size:\s*13\.75px;/.test(instanceStyle), 'panel instance numbers grow from 11px to 13.75px');
check(/color:\s*#9ebfec;/.test(instanceStyle), 'the default panel instance number color stays blue');
check(/text-shadow:\s*0\s+\d+px\s+\d+px\s+rgba\(\s*0,\s*0,\s*0,\s*(?:1|0?\.\d+)\s*\)\s*!important;/.test(instanceStyle),
    'panel instance numbers carry a single-value !important dark drop shadow over bright logos');

// Only registered account numbers share the footer with the estimate.
const numberedBase = {project: 'sample', workspace: 2, phase: 'RUNNING', run_active: true,
    task_time_estimate: {status: 'estimated', label: '~1h 1m left'}, workflow: {fraction: .4}};
const numberedCodex = [
    {...numberedBase, session_id: 'cx-one', kind: 'codex', codex_instance: 1, instance: '3'},
    {...numberedBase, session_id: 'cx-two', kind: 'codex', codex_instance: 2, instance: '8'},
    {...numberedBase, session_id: 'cx-unknown', kind: 'codex', instance: '6'},
    {...numberedBase, session_id: 'cx-one-done', kind: 'codex', codex_instance: 1, phase: 'DONE'},
];
const numberedVibe = [
    ...[1, 2, 3, 4, 5, 6].map(number => ({
        ...numberedBase, session_id: `va-${number}`, kind: 'vibe', instance: String(number),
    })),
    {...numberedBase, session_id: 'va-invalid', kind: 'vibe', instance: 'none'},
    {...numberedBase, session_id: 'va-other', kind: 'vibe', instance: '2', project: 'different'},
];
const numberedPayload = {codexInstanceCount: 2, providers: [
    {kind: 'codex', agents: numberedCodex}, {kind: 'vibe', agents: numberedVibe},
    {kind: 'claude', agents: [
        {...numberedBase, session_id: 'cc-one', instance: '1'},
        {...numberedBase, session_id: 'cc-two', instance: '2'},
    ]},
]};
const quotaNow = Math.floor(Date.now() / 1000);
const quotaAccounts = [
    {id: 1, windows: [{label: '5h', used_percent: 100, resets_at: quotaNow + 600}]},
    {id: 2, windows: [{label: 'week', used_percent: 99, resets_at: quotaNow + 600}]},
];
let quotaContents = () => JSON.stringify({clis: {codex: {instances: quotaAccounts}}});
const quotaFile = {load_contents: () => [true, new TextEncoder().encode(quotaContents())]};
const numberedButton = Object.assign({
    _iconsDir: iconsDir, _box: new Actor(), _codexLimitFile: quotaFile,
}, owners.updater);
numberedButton._updatePanelProgress(numberedPayload, false);
for (const [key, expected] of [
    ['cx-one', '1'], ['cx-one-done', '1'], ['cx-two', '2'], ['cx-unknown', ''],
    ...numberedVibe.map(agent => [agent.session_id, '']),
    ['cc-one', ''], ['cc-two', ''],
]) {
    const bar = numberedButton._panelProgressBars.get(key);
    const instance = bar._amsInstanceLabel;
    const estimate = bar._amsEstimateLabel;
    const footer = estimate.get_parent();
    check(footer !== bar.get_parent() && footer.y_align === Clutter.ActorAlign.END &&
        footer.x_align === Clutter.ActorAlign.FILL, 'full-width footer sits below the bar');
    check(instance.text === expected && instance.visible === Boolean(expected),
        `badge for ${key} expected ${JSON.stringify(expected)}, got ${JSON.stringify(instance.text)}`);
    check(footer.children[0] === instance && instance.x_align === Clutter.ActorAlign.START &&
        footer.children[1] === estimate && estimate.x_align === Clutter.ActorAlign.END,
        'instance stays on the left and ETA is anchored to the right within the same footer');
}
const badgeFor = key => numberedButton._panelProgressBars.get(key)._amsInstanceLabel;
check(badgeFor('cx-one').style === 'color: #ef4444;' &&
    badgeFor('cx-one-done').style === 'color: #ef4444;',
    'every badge for an exhausted Codex account is red regardless of task phase');
check(!badgeFor('cx-two').style && !badgeFor('va-1').style,
    'available Codex keeps its usual color and Vibe has no account color');
quotaAccounts[0].windows[0].resets_at = quotaNow - 1;
quotaAccounts[1].windows[0].used_percent = 100;
numberedButton._updatePanelProgress(numberedPayload, false);
check(!badgeFor('cx-one').style && badgeFor('cx-two').style === 'color: #ef4444;',
    'rollover restores the default color and a newly exhausted weekly limit turns red');
quotaAccounts[0].windows = [{label: 'luna_reserve', used_percent: 100, resets_at: quotaNow + 600}];
quotaAccounts[1].windows = [];
quotaAccounts[1].credits = {blocked: true};
numberedButton._updatePanelProgress(numberedPayload, false);
check(!badgeFor('cx-one').style && badgeFor('cx-two').style === 'color: #ef4444;',
    'a supplementary reserve alone leaves the badge normal, and a credit block colors its account red');
quotaContents = () => '{broken';
numberedButton._updatePanelProgress(numberedPayload, false);
check(!badgeFor('cx-one').style && !badgeFor('cx-two').style,
    'an unreadable quota snapshot leaves account colors at their default');
const numberedBar = numberedButton._panelProgressBars.get('cx-two');
const numberedLabel = numberedBar._amsInstanceLabel;
numberedCodex[1].codex_instance = 1;
numberedCodex[1].run_active = false;
numberedButton._updatePanelProgress(numberedPayload, true);
check(numberedButton._panelProgressBars.get('cx-two') === numberedBar && numberedBar._amsInstanceLabel === numberedLabel &&
    numberedLabel.text === '1' && numberedLabel.opacity === 128 && !numberedBar._amsEstimateLabel.visible,
    'retargeting updates the number in place and a missing ETA leaves it visible');
numberedButton._updatePanelProgress({codexInstanceCount: 1, providers: [
    {kind: 'codex', agents: [numberedCodex[1]]},
]}, false);
check(!numberedButton._panelProgressBars.get('cx-two')._amsInstanceLabel.visible,
    'a single Codex login and session needs no instance label');
numberedButton._updatePanelProgress({codexInstanceCount: 1, providers: [
    {kind: 'codex', agents: [numberedCodex[0], numberedCodex[1]]},
]}, false);
check(['cx-one', 'cx-two'].every(key => !badgeFor(key).visible && badgeFor(key).text === ''),
    'multiple Codex sessions sharing one login have no account badges');
numberedButton._updatePanelProgress(null, false);

// The background logo joins its tile's three-second flash while the instance number stays steady.
const logoDateNow = Date.now;
const logoFlashNow = Date.parse('2026-10-14T10:00:00Z');
const waveAt = offset => (1 - Math.cos(2 * Math.PI * ((logoFlashNow + offset) % 3000) / 3000)) / 2;
const flashRunning = {session_id: 'flash-running', kind: 'codex', codex_instance: 1, workspace: 1,
    phase: 'RUNNING', run_active: true, run_started_at: '2026-10-14T09:00:00Z',
    workflow: {available: true, fraction: .5}};
const flashReady = {session_id: 'flash-ready', kind: 'codex', codex_instance: 2, workspace: 1,
    phase: 'DONE', run_active: false, ready_completed_at: '2026-10-14T10:00:00Z',
    unread_completion: true, workflow: {available: true, fraction: 1, task_complete: true}};
const flashPayload = {codexInstanceCount: 2,
    providers: [{kind: 'codex', agents: [flashRunning, flashReady]}]};
const brokenQuotaFile = {load_contents: () => { throw Error('absent'); }};
const flashLogoButton = Object.assign({_iconsDir: iconsDir, _box: new Actor(), _syncTaskHover: () => {},
    _codexLimitFile: brokenQuotaFile}, owners.updater);
Date.now = () => logoFlashNow;
flashLogoButton._updatePanelProgress(flashPayload, false);
const flashBarRunning = flashLogoButton._panelProgressBars.get('flash-running');
const flashBarReady = flashLogoButton._panelProgressBars.get('flash-ready');
const flashLogoRunning = flashBarRunning._amsLogo;
const flashNumberRunning = flashBarRunning._amsInstanceLabel;
const flashNumberReady = flashBarReady._amsInstanceLabel;
check(flashNumberRunning.text === '1' && flashNumberReady.text === '2', 'both codex tiles carry their instance number');
for (const offset of [0, 750, 1500, 2250, 3000]) {
    flashLogoButton._applyPanelProgressPulse(logoFlashNow + offset);
    const wave = waveAt(offset);
    check(flashBarRunning.opacity === 255,
        `running progress bar stays steady at full opacity at offset ${offset}`);
    check(flashLogoRunning.opacity === Math.round(62 + (255 - 62) * 0.35 * wave),
        `running background logo pulses softly without flashing full white at offset ${offset}`);
    check(flashNumberRunning.opacity === 255 && !flashNumberRunning.style,
        `instance number stays steady while the logo flashes at offset ${offset}`);
    check(flashBarReady.opacity === 255, `ready bar keeps full opacity at offset ${offset}`);
    check(flashBarReady._amsLogo.opacity === Math.round(62 + (255 - 62) * wave),
        `ready logo brightens to full white on the same wave at offset ${offset}`);
    check(flashNumberReady.opacity === 255 && !flashNumberReady.style,
        `ready instance number never flashes at offset ${offset}`);
}
check(flashLogoRunning.opacity === 62 && flashBarReady._amsLogo.opacity === 62 && flashBarRunning.opacity === 255,
    'the wave returns to the steady base after a full cycle');
check(owners.panelLogoFlashOpacity({...flashRunning, goal_active: true}, 62, logoFlashNow + 1500, false, false) === 130,
    'an active goal pulses the background logo softly without flashing full white');
check(owners.panelLogoFlashOpacity(flashRunning, 104, logoFlashNow + 1500, false, false) === 157,
    'a tinted running logo pulses softly above its base instead of dimming or flashing full bright');
check(owners.panelLogoFlashOpacity(flashReady, 104, logoFlashNow + 1500, false, true) === 255,
    'a tinted ready logo flashes to full at the wave peak');
flashLogoButton._updatePanelProgress(flashPayload, true);
check(flashLogoRunning.opacity === 31 && flashBarReady._amsLogo.opacity === 31,
    'stale tiles dim the logo to half and stop flashing');
flashLogoButton._applyPanelProgressPulse(logoFlashNow + 1500);
check(flashLogoRunning.opacity === 31 && flashNumberRunning.opacity === 128 && flashBarReady._amsLogo.opacity === 31,
    'stale animation ticks cannot flash the logo or the instance number');
Date.now = logoDateNow;
flashLogoButton._updatePanelProgress(null, false);
print('PASS: the background logo flashes with its tile while the instance number stays steady.');
