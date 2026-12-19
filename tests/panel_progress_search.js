// panel_progress_search.js - Search hotkey bar, filtering and hidden-match recovery state.
// Evaluated in the shared panel_progress harness scope, in file order.


// Drive the same toggle invoked by the registered search accelerator.
const searchPayload = {providers: [{kind: 'codex', label: 'Codex', agents: [
    {session_id: 'alpha', title: 'Fix alpha', workspace: 4, monitor: 1, windowSequence: 11},
    {session_id: 'beta', title: 'Fix beta', workspace: 4, monitor: 2, windowSequence: 12},
    {session_id: 'gamma', title: 'Build gamma', workspace: 5, monitor: 2, windowSequence: 13},
]}]};
const searchActivations = [];
const searchButton = Object.assign({_box: new Actor(), _iconsDir: iconsDir, _syncTaskHover: () => {},
    menu: {close: () => {}}, _focusAgent: sequence => searchActivations.push(sequence),
    get_transformed_position: () => [1900, 850], get_height: () => 45,
    _file: {get_parent: () => ({get_child: () => null})}, _openWindowDescriptors: () => [],
}, owners.updater);
searchButton._updatePanelProgress(searchPayload, false);
searchButton._toggleSearch();
const searchBar = searchChrome.at(-1);
const searchField = searchBar.children.find(child => child instanceof SearchEntry);
const searchStatus = searchBar.children.find(child => child.style_class === 'ams-search-empty');
const searchKeys = () => visibleBars(searchButton._panelProgress).map(bar => bar._amsAgent.session_id).join();
const searchKey = key => captured['captured-event'](captured,
    {type: () => Clutter.EventType.KEY_PRESS, get_key_symbol: () => key});
check(searchField && searchField.focused && searchField.get_text() === '' && searchBar.children.length === 2,
    'search hotkey should open just the focused field and its inline status');
check(searchBar.x + searchBar.width / 2 === searchMonitor.x + searchMonitor.width / 2 &&
    searchBar.y + searchBar.get_preferred_height()[1] < 850, 'bar is centered on the taskbar monitor above its bottom panel');
check(searchKeys() === 'alpha,beta,gamma' && !searchStatus.visible, 'opening is initially unfiltered');
searchField.set_text('  CODEX   beta  ');
check(searchKeys() === 'beta' && !searchStatus.visible, 'typed terms filter the real taskbar icons');
searchField.set_text('fix');
check(searchKeys() === 'alpha,beta', 'all matching tiles stay in their normal order');
searchField.set_text('nonexistent');
check(searchKeys() === '' && searchStatus.visible && searchStatus.text === 'No results', 'empty state appears in the bar');
searchKey(Clutter.KEY_Return);
check(!searchBar.destroyed && searchActivations.length === 0, 'Enter with zero matches keeps the bar open');
const [, searchCssBytes] = Gio.File.new_for_path(`${root}/acc-model-status@local/stylesheet.css`).load_contents(null);
check(/\.ams-search-empty\s*\{[^}]*color:\s*#ff7b72\b/.test(new TextDecoder().decode(searchCssBytes)),
    'the inline No results text is red');
searchField.set_text('   ');
check(searchKeys() === 'alpha,beta,gamma' && !searchStatus.visible, 'clearing to whitespace restores the taskbar');
searchField.set_text('beta');
check(searchKey(Clutter.KEY_Escape) === Clutter.EVENT_STOP && searchBar.destroyed && searchKeys() === 'alpha,beta,gamma',
    'Escape destroys the bar and restores normal tiles');
searchButton._toggleSearch();
const reopenedSearch = searchChrome.at(-1);
check(reopenedSearch !== searchBar && reopenedSearch.children[0].get_text() === '', 'reopening starts with a clear field');
reopenedSearch.children[0].set_text('fix');
searchKey(Clutter.KEY_Down);
searchKey(Clutter.KEY_Down);
check(searchButton._panelProgressBars.get('beta').get_parent().pseudoClass === 'search-selected',
    'the keyboard highlight is on the matching taskbar icon');
searchKey(Clutter.KEY_Return);
check(searchActivations.join() === '12' && reopenedSearch.destroyed && searchKeys() === 'alpha,beta,gamma',
    'keyboard selection focuses the matching tile and restores the normal taskbar');
searchButton._toggleSearch();
searchChrome.at(-1).children[0].set_text('gamma');
const gammaTile = searchButton._panelProgressBars.get('gamma').get_parent();
check(captured['captured-event'](captured, {type: () => Clutter.EventType.BUTTON_PRESS, target: gammaTile}) ===
    Clutter.EVENT_PROPAGATE, 'the search grab passes matching tile clicks to the taskbar');
gammaTile['button-press-event'](gammaTile, leftClick);
check(searchActivations.join() === '12,13' && searchChrome.at(-1).destroyed && searchKeys() === 'alpha,beta,gamma',
    'clicking the matching tile focuses that session and clears the filter');
searchButton.get_transformed_position = () => [1900, searchMonitor.y];
searchButton._toggleSearch();
const topSearch = searchChrome.at(-1);
check(topSearch.x + topSearch.width / 2 === searchMonitor.x + searchMonitor.width / 2 &&
    topSearch.y > searchMonitor.y + searchButton.get_height(), 'top panels open the centered bar on the screen side');
searchButton._toggleSearch();
check(topSearch.destroyed && !captured['captured-event'], 'toggling the hotkey releases the search handler');
print('PASS: the taskbar search hotkey opens one centered bar and filters the existing tiles.');

// Hide a session using the real tile gesture, then search for it by itself and alongside a visible session.
pressTaskCtrl(searchButton, 'beta');
check(searchKeys() === 'alpha,gamma', 'Ctrl+click keeps beta hidden outside search');
searchButton._toggleSearch();
const hiddenSearch = searchChrome.at(-1);
const hiddenField = hiddenSearch.children[0];
const hiddenStatus = hiddenSearch.children[1];
check(searchKeys() === 'alpha,gamma', 'opening the empty field leaves hidden sessions in recovery');
hiddenField.set_text('beta');
check(searchKeys() === 'beta' && !hiddenStatus.visible,
    'a hidden-only result appears as a regular taskbar tile and suppresses No results');
hiddenField.set_text('fix');
check(searchKeys() === 'alpha,beta', 'mix visible and hidden matches in normal taskbar order');
hiddenField.set_text('');
check(searchKeys() === 'alpha,gamma', 'clearing the search restores the saved hidden state');
hiddenField.set_text('beta');
searchKey(Clutter.KEY_Return);
check(searchActivations.join() === '12,13,12' && hiddenSearch.destroyed && searchKeys() === 'alpha,gamma',
    'activating a hidden match closes search and leaves the session hidden in the normal taskbar');
const betaRecovery = workspaceTarget(searchButton, 4);
check(betaRecovery.children[0].text === '1', 'the original hidden session is still counted in recovery');
betaRecovery['button-press-event'](betaRecovery, leftClick);
check(recoveryCells(searchButton._panelRecoveryPopup)[0]._amsBar._amsAgent.session_id === 'beta',
    'search leaves the original hidden session available in workspace recovery');
print('PASS: hidden matches appear temporarily and retain their original recovery state.');
