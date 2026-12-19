// Run the real taskbar rendering owners under gjs with isolated actor stubs.
//
// Thin entry: the shared harness (tests/panel_progress_harness.js) and the
// scenario suites (tests/panel_progress_<area>.js) are concatenated and
// evaluated together in one scope, in order, exactly like the former single
// file. Run with: gjs tests/panel_progress.js <repo-root>
const Gio = imports.gi.Gio;
const root = ARGV[0] || '.';
const testsDir = `${root}/tests`;
const scenarioFiles = [
    'panel_progress_harness.js',
    'panel_progress_bars.js',
    'panel_progress_workspace.js',
    'panel_progress_logo.js',
    'panel_progress_estimate.js',
    'panel_progress_runtime.js',
    'panel_progress_countdown.js',
    'panel_progress_hover.js',
    'panel_progress_forecast.js',
    'panel_progress_completion.js',
    'panel_progress_harbor.js',
    'panel_progress_recovery.js',
    'panel_progress_search.js',
];
const readText = path => new TextDecoder().decode(Gio.File.new_for_path(path).load_contents(null)[1]);
const combined = scenarioFiles.map(name => readText(`${testsDir}/${name}`)).join('\n');
eval(combined);
