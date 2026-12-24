// panel_progress_forecast.js - Lower forecast text content across suffixes.
// Evaluated in the shared panel_progress harness scope, in file order.


// Keep only the forecast duration; no tail after its minute/hour unit reaches the panel.
const compactForecastAgent = {session_id: 'compact-forecast', workspace: 5, monitor: 0,
    phase: 'RUNNING', run_active: true, task_time_estimate: {status: 'estimated', label: '~7m left'}};
const compactForecastPayload = {providers: [{kind: 'codex', agents: [compactForecastAgent]}]};
button._updatePanelProgress(compactForecastPayload, false);
const compactForecastBar = button._panelProgressBars.get('compact-forecast');
const compactForecastLabel = compactForecastBar._amsEstimateLabel;
for (const [label, expected] of [
    ['~7m left', '~7m'], ['~7m left (historical)', '~7m'], ['~7m remaining', '~7m'],
    ['~7mleft', '~7m'], ['~7m l', '~7m'], ['  ~7m left  ', '~7m'], ['~7m', '~7m'],
    ['~1h 30m left (historical)', '~1h30m'], ['~1h30m left', '~1h30m'],
    ['~1h 1m remaining', '~1h1m'], ['~1h left', '~1h'], ['7m extra text', '7m'],
    ['', ''], ['not available', ''],
]) {
    compactForecastAgent.task_time_estimate.label = label;
    button._updatePanelProgress(compactForecastPayload, false);
    check(compactForecastBar._amsEstimateLabel === compactForecastLabel && compactForecastLabel.text === expected &&
        compactForecastLabel.visible === Boolean(expected), 'only a compact duration appears on the retained forecast label');
}
compactForecastAgent.task_time_estimate.label = '~4m remaining (historical)';
button._updatePanelProgress(compactForecastPayload, false);
snapshot = compactForecastPayload;
button.menu.isOpen = true;
button._refresh();
check(compactForecastLabel.text === '~4m', 'open-menu refresh cannot reintroduce trailing forecast text');
compactForecastAgent.phase = 'DONE';
compactForecastAgent.run_active = false;
button._updatePanelProgress(compactForecastPayload, false);
check(!compactForecastLabel.visible && compactForecastLabel.text === '', 'completed instance still has no remaining estimate');
button.menu.isOpen = false;
button._updatePanelProgress(null, false);
const forecastStyle = stylesheet.match(/\.ams-panel-agent-estimate\s*\{([^}]+)\}/)?.[1] || '';
check(/font-size:\s*13\.5px;/.test(forecastStyle), 'remaining estimate grows from 9px to 13.5px');
check(/text-shadow:\s*0\s+\d+px\s+\d+px\s+rgba\(\s*0,\s*0,\s*0,\s*(?:1|0?\.\d+)\s*\)\s*!important;/.test(forecastStyle),
    'remaining estimate carries a single-value !important dark drop shadow over bright logos');
const footerStyle = stylesheet.match(/\.ams-panel-task-footer\s*\{([^}]+)\}/)?.[1] || '';
check(/font-family:\s*monospace;/.test(forecastStyle) && /margin:\s*0 1px 1px;/.test(footerStyle),
    'larger compact forecast fits below its bar with consistent timer typography');
print('PASS: 1.5x lower forecast text contains only duration, across suffixes and retained refreshes.');
