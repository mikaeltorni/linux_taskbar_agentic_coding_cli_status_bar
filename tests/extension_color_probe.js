const DEFAULTS = {codex: true, claude_code: false, grok: false, opencode_go: false, openrouter: false, cursor: false};
const GLib = imports.gi.GLib;
const NOW = 1783158600;
const launchCalls = [];
const logCalls = [];
const Gio = {AppInfo: {
  launch_default_for_uri_async(uri, context, cancellable, callback) {
    launchCalls.push(['launch', uri, context, cancellable]);
    callback(null, {uri});
  },
  launch_default_for_uri_finish(result) {
    launchCalls.push(['finish', result.uri]);
  },
}};
function log(level, message) {
  logCalls.push([level, message]);
}
const validForecastLaunch = openExternalUrl(
  'https://polymarket.com/event/openai-resets-codex-weekly-limit-onptptpt', 'Polymarket');
const referenceForecastLaunches = [
  ['https://whenreset.dev/codex', 'WhenReset'],
  ['https://willcodexreset.org/', 'Will Codex Reset'],
].map(([url, name]) => openExternalUrl(url, name));
const rejectedForecastLaunch = openExternalUrl(
  'javascript:alert(1)', 'Unsafe');
const results = {
  missing_forecast_volume: formatForecastVolume(undefined),
  invalid_forecast_volume: formatForecastVolume(-5),
  clutter_markup_prefix: CLUTTER_MARKUP_PREFIX,
  color_100: percentColor(100),
  color_1: percentColor(1),
  color_0: percentColor(0),
  color_50: percentColor(50),
  color_99: percentColor(99),
  color_2: percentColor(2),
  color_26: percentColor(26),
  color_48: percentColor(48),
  left_clamped: percentLeft({used_percent: 130}),
  dash: segmentMarkup('CX', {windows: []}),
  errored_stale_segment: segmentMarkup('CC', {
    error: 'HTTP 429', stale: true, windows: [
      {label: '5h', used_percent: 40, resets_at: NOW + 3600},
      {label: 'week', used_percent: 14, resets_at: NOW + 100000}]
  }, NOW),
  segment: segmentMarkup('CC', {windows: [
    {used_percent: 0}, {used_percent: 99}, {used_percent: 100}]}),
  weekly_exhausted_grok: segmentMarkup('GK', {windows: [
    {label: 'week', used_percent: 100, resets_at: 1783617000}]
  }, NOW),
  weekly_exhausted_codex: segmentMarkup('CX', {windows: [
    {label: '5h', used_percent: 100, resets_at: NOW + 17940},
    {label: 'week', used_percent: 100, resets_at: 1783617000}]
  }, NOW),
  ag_3p_week_exhausted: segmentMarkup('AG', {windows: [
    {label: '5h', used_percent: 0, resets_at: NOW + 17940},
    {label: 'week', used_percent: 61, resets_at: NOW + 200000},
    {label: 'Claude/GPT 5h', used_percent: 0, resets_at: NOW + 7200},
    {label: 'Claude/GPT week', used_percent: 100, resets_at: 1783617000}]
  }, NOW),
  ag_3p_week_healthy: segmentMarkup('AG', {windows: [
    {label: '5h', used_percent: 0, resets_at: NOW + 17940},
    {label: 'week', used_percent: 61, resets_at: NOW + 200000},
    {label: 'Claude/GPT 5h', used_percent: 20, resets_at: NOW + 7200},
    {label: 'Claude/GPT week', used_percent: 35, resets_at: 1783617000}]
  }, NOW),
  ag_3p_both_exhausted: segmentMarkup('AG', {windows: [
    {label: '5h', used_percent: 0, resets_at: NOW + 17940},
    {label: 'week', used_percent: 61, resets_at: NOW + 200000},
    {label: 'Claude/GPT 5h', used_percent: 100, resets_at: NOW + 7200},
    {label: 'Claude/GPT week', used_percent: 100, resets_at: 1783617000}]
  }, NOW),
  ag_primary_week_exhausted_with_3p: segmentMarkup('AG', {windows: [
    {label: '5h', used_percent: 0, resets_at: NOW + 17940},
    {label: 'week', used_percent: 100, resets_at: 1783617000},
    {label: 'Claude/GPT 5h', used_percent: 0, resets_at: NOW + 7200},
    {label: 'Claude/GPT week', used_percent: 35, resets_at: NOW + 400000}]
  }, NOW),
  five_hour_exhausted_codex: segmentMarkup('CX', {windows: [
    {label: '5h', used_percent: 100, resets_at: NOW + 17940},
    {label: 'week', used_percent: 59, resets_at: 1783617000}]
  }, NOW),
  five_hour_exhausted_claude: segmentMarkup('CC', {windows: [
    {label: '5h', used_percent: 100, resets_at: NOW + 17940},
    {label: 'week', used_percent: 59, resets_at: 1783617000},
    {label: 'fable', used_percent: 59, resets_at: 1783617000}]
  }, NOW),
  credit_block_team: creditDetailText({
    has_credits: false, unlimited: false, balance: null,
    reached_type: 'workspace_member_credits_depleted', blocked: true}),
  credit_block_generic: creditDetailText({
    has_credits: false, unlimited: false, balance: '0',
    reached_type: 'user_credits_depleted', blocked: true}),
  credit_balance_only: creditDetailText({
    has_credits: false, unlimited: false, balance: '0',
    reached_type: null, blocked: false}),
  credit_zero_formatted: creditDetailText({
    has_credits: false, unlimited: false, balance: '$0.00',
    reached_type: null, blocked: false}),
  // An account that really does carry credits keeps reporting a zero balance.
  credit_zero_with_facility: creditDetailText({
    has_credits: true, unlimited: false, balance: '0',
    reached_type: null, blocked: false}),
  // A non-zero balance is still worth saying regardless of the facility flag.
  credit_nonzero_without_facility: creditDetailText({
    has_credits: false, unlimited: false, balance: '12.50',
    reached_type: null, blocked: false}),
  credit_unlimited: creditDetailText({unlimited: true, balance: null}),
  credit_absent: creditDetailText(null),
  credit_blocked_true: creditBlocked({blocked: true}),
  credit_blocked_false: creditBlocked({blocked: false, balance: '0'}),
  // A healthy-looking window set still flags the credit block.
  credit_marked_segment: segmentMarkup('CX1', {windows: [
    {label: '5h', used_percent: 20, resets_at: NOW + 3600},
    {label: 'week', used_percent: 10, resets_at: 1783617000}],
    credits: {blocked: true, reached_type: 'workspace_member_credits_depleted'}
  }, NOW),
  credit_unmarked_segment: segmentMarkup('CX1', {windows: [
    {label: '5h', used_percent: 20, resets_at: NOW + 3600},
    {label: 'week', used_percent: 10, resets_at: 1783617000}],
    credits: {blocked: false, balance: '0'}
  }, NOW),
  countdown_59m: resetCountdown(NOW + 3540, NOW),
  countdown_60m: resetCountdown(NOW + 3600, NOW),
  rounded_reset_clock: resetClock(1783259999),
  rounded_details_reset: resetsText(1783259999),
  grok_details_reset: resetsText(1783577040, 'week'),
  details_reset_sub_hour: resetsText(NOW + 1785, '5h', NOW),
  details_reset_hours: resetsText(NOW + 15900, '5h', NOW),
  details_reset_days: resetsText(NOW + 190800, 'week', NOW),
  details_reset_month_countdown: resetsText(NOW + 2588400, 'month', NOW),
  one_reset_available: resetAvailabilityText(1),
  multiple_resets_available: resetAvailabilityText(2),
  missing_resets_available: resetAvailabilityText(undefined),
  zero_resets_available: resetAvailabilityText(0),
  team_instance_heading: cliSectionHeading(
    codexInstanceTitle({id: 1, plan: 'team', resets_available: 2}),
    {plan: 'team', resets_available: 2}),
  personal_instance_heading: cliSectionHeading(
    codexInstanceTitle({id: 2, label: 'main', resets_available: 1}),
    {plan: 'team', resets_available: 1}),
  missing_instance_heading: cliSectionHeading(
    codexInstanceTitle({id: 1}), {plan: 'team'}),
  zero_instance_heading: cliSectionHeading(
    codexInstanceTitle({id: 1}), {plan: 'team', resets_available: 0}),
  fable_exhausted: segmentMarkup('CC', {windows: [
    {label: '5h', used_percent: 100, resets_at: NOW + 3300},
    {label: 'week', used_percent: 59, resets_at: 1783617000},
    {label: 'fable', used_percent: 100, resets_at: 1783259999}]
  }, NOW),
  reset_passed_left_full: percentLeft(
    {used_percent: 100, resets_at: NOW - 60}, NOW),
  reset_future_left_exhausted: percentLeft(
    {used_percent: 100, resets_at: NOW + 60}, NOW),
  five_hour_window_exhausted: fiveHourExhaustedWindow({windows: [
    {label: '5h', used_percent: 100, resets_at: NOW + 3600},
    {label: 'week', used_percent: 10, resets_at: NOW + 100000}]}, NOW)?.label ?? null,
  rolling_window_exhausted: fiveHourExhaustedWindow({windows: [
    {label: 'rolling', used_percent: 100, resets_at: NOW + 3600}]}, NOW)?.label ?? null,
  five_hour_window_budget: fiveHourExhaustedWindow({windows: [
    {label: '5h', used_percent: 40, resets_at: NOW + 3600}]}, NOW),
  five_hour_window_replenished: fiveHourExhaustedWindow({windows: [
    {label: '5h', used_percent: 100, resets_at: NOW - 60}]}, NOW),
  five_hour_window_luna_reserve_ignored: fiveHourExhaustedWindow({windows: [
    {label: 'luna_reserve', used_percent: 100, resets_at: NOW + 3600},
    {label: 'week', used_percent: 10, resets_at: NOW + 100000}]}, NOW),
  boot_stale_five_hour_replenished: segmentMarkup('CX', {windows: [
    {label: '5h', used_percent: 100, resets_at: NOW - 3600},
    {label: 'week', used_percent: 82, resets_at: NOW + 100000}]
  }, NOW),
  boot_stale_weekly_replenished: segmentMarkup('CX', {windows: [
    {label: '5h', used_percent: 40, resets_at: NOW + 3600},
    {label: 'week', used_percent: 100, resets_at: NOW - 60}]
  }, NOW),
  opencode_go_segment: segmentMarkup('OG', {windows: [
    {label: 'rolling', used_percent: 0, resets_at: NOW + 17820},
    {label: 'week', used_percent: 83, resets_at: NOW + 234000},
    {label: 'month', used_percent: 92, resets_at: NOW + 2588400}]
  }, NOW),
  opencode_go_month_exhausted: segmentMarkup('OG', {windows: [
    {label: 'rolling', used_percent: 0, resets_at: NOW + 17820},
    {label: 'week', used_percent: 83, resets_at: NOW + 234000},
    {label: 'month', used_percent: 100, resets_at: NOW + 2588400}]
  }, NOW),
  monthly_reset_date: resetDate(NOW + 2588400),
  monthly_details_reset: resetsText(NOW + 2588400, 'month'),
  openrouter_segment: segmentMarkup('OR', {windows: [
    {label: 'day', used_percent: 42, resets_at: NOW + 52000}]
  }, NOW),
  cursor_segment: cursorBarMarkup('CRS', {windows: [
    {label: 'cursor_models', used_percent: 23.1, resets_at: 1791763200},
    {label: 'other_models', used_percent: 45.0, resets_at: 1791763200},
    {label: 'grok_bot', used_percent: 12.0, resets_at: NOW + 259200}],
    usage_limit_reset: 1791763200,
    included_fields: [
      {label: 'cursor_models remaining', text: '$15.38 of $20.00'},
      {label: 'onDemandUsage', text: '$999.00'}],
  }, NOW),
  cursor_submenu_extras: cursorExtraDetailTexts({
    usage_limit_reset: 1791763200,
    included_fields: [
      {label: 'cursor_models remaining', text: '$15.38 of $20.00'},
      {label: 'usage limit reset', text: 'resets 14 Oct'},
      {label: 'onDemandUsage', text: '$999.00'}],
  }),
  cursor_on_demand_absent: cursorBarMarkup('CRS', {windows: [
    {label: 'cursor_models', used_percent: 23.1, resets_at: 1791763200},
    {label: 'other_models', used_percent: 45.0, resets_at: 1791763200},
    {label: 'grok_bot', used_percent: 12.0, resets_at: NOW + 259200}],
    usage_limit_reset: 1791763200,
    included_fields: [{label: 'on-demand usage', text: '99.9%'}],
    onDemandUsage: {usedPercent: 99.9},
  }, NOW),
  two_codex_accounts: codexBarMarkup('CX', {
    selected: 2,
    instances: [
      {id: 1, windows: [
        {label: '5h', used_percent: 57, resets_at: NOW + 3600},
        {label: 'week', used_percent: 43, resets_at: NOW + 100000}]},
      {id: 2, label: 'trial', selected: true, windows: [
        {label: 'month', used_percent: 12, resets_at: NOW + 2588400}]},
    ]
  }, NOW),
  luna_reserve_on_cx3: codexBarMarkup('CX', {
    selected: 3,
    instances: [
      {id: 1, windows: [
        {label: '5h', used_percent: 20},
        {label: 'week', used_percent: 10}]},
      {id: 3, windows: [
        {label: '5h', used_percent: 100},
        {label: 'week', used_percent: 32},
        {label: 'luna_reserve', used_percent: 8}]},
    ]
  }, NOW),
  luna_reserve_direct_on_selected_cx3: codexBarMarkup('CX', {
    selected: 3,
    windows: [
      {label: 'week', used_percent: 32},
      {label: 'luna_reserve', used_percent: 8},
    ],
    instances: [
      {id: 1, windows: [{label: 'week', used_percent: 10}]},
      {id: 3, windows: [{label: 'week', used_percent: 32}]},
    ],
  }, NOW),
  depleted_luna_reserve_markup: lunaReserveMarkup(
    {label: 'luna_reserve', used_percent: 100}, NOW),
  luna_reserve_window_title: codexWindowTitle({label: 'luna_reserve'}),
  first_codex_account: codexBarMarkup('CX', {
    selected: 1,
    instances: [
      {id: 1, windows: [
        {label: '5h', used_percent: 57, resets_at: NOW + 3600},
        {label: 'week', used_percent: 43, resets_at: NOW + 100000}]},
      {id: 2, label: 'trial', windows: [
        {label: 'month', used_percent: 12, resets_at: NOW + 2588400}]},
    ]
  }, NOW),
  codex_with_forecast: codexBarWithForecastMarkup(
    {enabled: true, consensus_percent: 64.4},
    'CX',
    {selected: 1, windows: [{label: 'week', used_percent: 43}]},
    NOW),
  codex_with_stale_forecast: codexBarWithForecastMarkup(
    {enabled: true, consensus_percent: 64.4, stale: true},
    'CX',
    {selected: 1, windows: [{label: 'week', used_percent: 43}]},
    NOW),
  codex_without_forecast: codexBarWithForecastMarkup(
    {enabled: false, consensus_percent: 64.4},
    'CX',
    {selected: 1, windows: [{label: 'week', used_percent: 43}]},
    NOW),
  codex_without_consensus: codexBarWithForecastMarkup(
    {enabled: true, consensus_percent: null},
    'CX',
    {selected: 1, windows: [{label: 'week', used_percent: 43}]},
    NOW),
  codex_with_24_48_forecast: codexBarWithForecastMarkup(
    {
      enabled: true,
      consensus_percent: 26,
      consensus_percent_24h: 26,
      consensus_percent_48h: 48,
    },
    'CX',
    {selected: 1, windows: [{label: 'week', used_percent: 43}]},
    NOW),
  codex_with_only_48h_forecast: codexBarWithForecastMarkup(
    {
      enabled: true,
      horizon: '48h',
      consensus_percent: 48,
    },
    'CX',
    {selected: 1, windows: [{label: 'week', used_percent: 43}]},
    NOW),
  forecast_menu_entries: codexResetForecastMenuEntries({
    enabled: true,
    horizon: '24h',
    consensus_percent: 26,
    sites: [
      {id: 'polymarket', name: 'Polymarket', url: 'https://polymarket.com/event/openai-resets-codex-weekly-limit-onptptpt', predictions: [
        {label: 'September 23', percent: 24, volume_usd: 1234.56},
        {label: 'September 24', percent: 15, volume_usd: 0}]},
      {name: 'codex-reset.com', url: 'https://codex-reset.com/', predictions: [
        {label: '24h', percent: 24}, {label: '48h', percent: 42}]},
      {name: 'Will Codex Reset', url: 'https://willcodexreset.org/',
        reference: true, detail: '24h 20% · 48h 35%', predictions: []},
      {name: 'codexreset.org', url: 'https://codexreset.org/', predictions: [], error: 'HTTP 503'},
      {name: 'WhenReset', url: 'https://whenreset.dev/codex',
        reference: true, detail: 'latest banked reset · Sep 22 18:23 UTC', predictions: []},
    ],
  }),
  forecast_menu_weekly_questions: codexResetForecastMenuEntries({
    enabled: true,
    horizon: '24h',
    sites: [{id: 'polymarket', name: 'Polymarket', url: 'https://polymarket.com/event/openai-resets-codex-weekly-limit-onptptpt', predictions: [
      {label: 'Will there be no Codex weekly usage limit reset in the week of September 21', percent: 21},
      {label: 'Will there be exactly 1 Codex weekly usage limit reset in the week of September 21', percent: 14},
    ]}],
  }),
  forecast_menu_count_market: codexResetForecastMenuEntries({
    enabled: true,
    horizon: '24h',
    sites: [{id: 'polymarket', name: 'Polymarket', url: 'https://polymarket.com/event/openai-resets-codex-weekly-limit-onptptpt', predictions: [
      {label: 'at least 1 reset', percent: 86},
    ]}],
  }),
  forecast_menu_no_open_market: codexResetForecastMenuEntries({
    enabled: true,
    sites: [{id: 'polymarket', name: 'Polymarket', url: 'https://polymarket.com/event/openai-resets-codex-weekly-limit-onptptpt',
      detail: 'no open market', predictions: []}],
  }),
  forecast_menu_stale_market: codexResetForecastMenuEntries({
    enabled: true,
    sites: [{id: 'polymarket', name: 'Polymarket', url: 'https://polymarket.com/event/openai-resets-codex-weekly-limit-onptptpt',
      error: 'network timeout', predictions: [{label: 'September 23', percent: 57}]}],
  }),
  disabled_forecast_menu_entries: codexResetForecastMenuEntries({
    enabled: false,
    horizon: '24h',
    consensus_percent: 26,
  }),
  forecast_menu_24_48: codexResetForecastMenuEntries({
    enabled: true,
    horizon: '24h',
    consensus_percent: 26,
    consensus_percent_24h: 26,
    consensus_percent_48h: 48,
    sites: [
      {name: 'codexreset.org', url: 'https://codexreset.org/', predictions: [
        {label: '24h', percent: 24}, {label: '48h', percent: 42}]},
      {name: 'WhenReset', url: 'https://whenreset.dev/codex', reference: true,
        detail: 'latest banked reset · Oct 8 18:23 UTC', predictions: []},
    ],
  }),
  forecast_menu_only_48h: codexResetForecastMenuEntries({
    enabled: true,
    horizon: '48h',
    consensus_percent: 48,
    consensus_percent_48h: 48,
  }),
  forecast_market_counts: codexResetForecastMenuEntries({enabled: true, sites: [{id:'polymarket', name:'Polymarket', detail:'weekly-count markets · Yes price', predictions:[{label:'0',percent:37},{label:'1',percent:46},{label:'4+',percent:33}]}]}),
  forecast_menu_markup: forecastMenuMarkup('Codex & reset <0%-100%> · 50%'),
  valid_forecast_launch: validForecastLaunch,
  reference_forecast_launches: referenceForecastLaunches,
  rejected_forecast_launch: rejectedForecastLaunch,
  forecast_launch_calls: launchCalls,
  forecast_launch_logs: logCalls,
  second_codex_title: codexInstanceTitle({id: 2, label: 'trial', selected: true}),
  primary_codex_title: codexInstanceTitle({id: 1, label: ''}),
  instance_tag_first: instanceTagColor(1, 3),
  instance_tag_mid: instanceTagColor(2, 3),
  instance_tag_last: instanceTagColor(3, 3),
  instance_tag_only: instanceTagColor(1, 1),
  cold_start_defaults: cliEnabledFromConfig(null, DEFAULTS),
  cold_start_opt_in: cliEnabledFromConfig(
    {clis: {claude_code: {enabled: true}, openrouter: {enabled: true}, opencode_go: {enabled: true}, cursor: {enabled: true}, grok: {enabled: true}}}, DEFAULTS),
  cold_start_opt_out: cliEnabledFromConfig(
    {clis: {grok: {enabled: false}}}, DEFAULTS),
  cursor_codex_with_grok_off: {
    enabled: cliEnabledFromConfig(
      {clis: {codex: {enabled: true}, cursor: {enabled: true}, grok: {enabled: false}}}, DEFAULTS),
    codex_markup: codexBarMarkup('CX', {
      selected: 2,
      instances: [
        {id: 1, windows: [
          {label: '5h', used_percent: 57, resets_at: NOW + 3600},
          {label: 'week', used_percent: 43, resets_at: NOW + 100000}]},
        {id: 2, label: 'trial', selected: true, windows: [
          {label: 'month', used_percent: 12, resets_at: NOW + 2588400}]},
      ],
    }, NOW),
    cursor_markup: cursorBarMarkup('CRS', {windows: [
      {label: 'cursor_models', used_percent: 23.1, resets_at: NOW + 3600},
      {label: 'other_models', used_percent: 45, resets_at: NOW + 3600},
    ]}, NOW),
  },
  cold_start_garbage: cliEnabledFromConfig({clis: {openrouter: {enabled: 'yes'}}}, DEFAULTS),
  failover_arrow_set: failoverTargetMarkup(1),
  failover_arrow_off: failoverTargetMarkup(0),
  failover_arrow_null: failoverTargetMarkup(null),
  failover_arrow_string: failoverTargetMarkup('2'),
  failover_arrow_tag: failoverTargetMarkup('VB1'),
  failover_tag_text_int: failoverTagText(2),
  failover_tag_text_cx_string: failoverTagText('CX3'),
  failover_tag_text_vibe: failoverTagText('VB1'),
  failover_tag_text_off: failoverTagText(0),
  instance_title_failover_tag: codexInstanceTitle({id: 2, label: 'main', selected: true, failover_target: 'VB1'}),
  tile_with_failover: codexInstanceTileMarkup(
    {id: 2, label: 'main', failover_target: 1, failover_on_5h: true,
      windows: [{label: '5h', used_percent: 57, resets_at: NOW + 3600}]},
    {selected: 2, instances: [
      {id: 1, windows: [{label: '5h', used_percent: 43, resets_at: NOW + 3600}]},
      {id: 2, windows: [{label: '5h', used_percent: 57, resets_at: NOW + 3600}]},
    ]},
    2, NOW),
  tile_without_failover: codexInstanceTileMarkup(
    {id: 1, windows: [{label: '5h', used_percent: 43, resets_at: NOW + 3600}]},
    {selected: 1}, 1, NOW),
  tile_blocked_hides_failover: codexInstanceTileMarkup(
    {id: 2, label: 'main', failover_target: 1,
      windows: [{label: '5h', used_percent: 57, resets_at: NOW + 3600}]},
    {selected: 2, instances: [
      {id: 1, windows: [{label: '5h', used_percent: 43, resets_at: NOW + 3600}]},
      {id: 2, windows: [{label: '5h', used_percent: 57, resets_at: NOW + 3600}]},
    ]},
    2, NOW, true),
  tile_unblocked_keeps_failover: codexInstanceTileMarkup(
    {id: 2, label: 'main', failover_target: 1,
      windows: [{label: '5h', used_percent: 57, resets_at: NOW + 3600}]},
    {selected: 2, instances: [
      {id: 1, windows: [{label: '5h', used_percent: 43, resets_at: NOW + 3600}]},
      {id: 2, windows: [{label: '5h', used_percent: 57, resets_at: NOW + 3600}]},
    ]},
    2, NOW, false),
  combined_bar_with_failover: codexBarMarkup('CX', {
    selected: 2,
    instances: [
      {id: 1, windows: [{label: '5h', used_percent: 43, resets_at: NOW + 3600}]},
      {id: 2, failover_target: 1, windows: [{label: '5h', used_percent: 57, resets_at: NOW + 3600}]},
    ],
  }, NOW),
  click_hit_second_tile: codexInstanceIdAtX(
    [{id: '1', x: 0, width: 50}, {id: '2', x: 54, width: 50}], 70),
  click_hit_first_tile_edge: codexInstanceIdAtX(
    [{id: '2', x: 54, width: 50}, {id: '1', x: 0, width: 50}], 0),
  click_miss_outside_tiles: codexInstanceIdAtX([{id: '1', x: 0, width: 50}], 80),
  click_argv_low: codexFailoverClickArgv("poller", 2, false, true),
  menu_suffix_5h: failover5hMenuSuffix({failover_on_5h: true, failover_target: 1}, 'CX2'),
  menu_suffix_weekly_only: failover5hMenuSuffix({failover_target: 1}, 'CX2'),
  menu_suffix_self_target: failover5hMenuSuffix({failover_on_5h: true, failover_target: 2}, 'CX2'),
  menu_suffix_no_target: failover5hMenuSuffix({failover_on_5h: true, failover_target: 0}, 'CX2'),
  heading_5h_failover: cliSectionHeading(
    codexInstanceTitle({id: 2, label: 'main', selected: true, failover_target: 1}),
    {plan: 'team', resets_available: 2, failover_on_5h: true, failover_target: 1}, 'CX2'),
  heading_weekly_only: cliSectionHeading(
    codexInstanceTitle({id: 2, label: 'main', selected: true, failover_target: 1}),
    {plan: 'team', resets_available: 2, failover_target: 1}, 'CX2'),
  click_argv_account: codexFailoverClickArgv('/home/x/.local/bin/agentic-cli-status', 2, false),
  click_argv_provider: codexFailoverClickArgv('/home/x/.local/bin/agentic-cli-status', 2, true),
  records_apply_tag: applyFailoverRecords({clis: {codex: {selected: 1, instances: [{id: 1, failover_target: 2}]}}}, [{from: 'CX1', target: 'VB1'}]).clis.codex.instances[0].failover_target,
  records_apply_off: applyFailoverRecords({clis: {codex: {selected: 1, instances: [{id: 1, failover_target: 2}]}}}, [{from: 'CX1', target: 0}]).clis.codex.instances[0].failover_target,
  records_apply_int: applyFailoverRecords({clis: {codex: {selected: 1, instances: [{id: 1, failover_target: null}]}}}, [{from: 'CX1', target: 2}]).clis.codex.instances[0].failover_target,
  records_ignore_garbage: applyFailoverRecords({clis: {codex: {selected: 1, instances: [{id: 1, failover_target: 2}]}}}, [{from: 'XX', target: 9}, null]).clis.codex.instances[0].failover_target,
  records_apply_single_account: applyFailoverRecords({clis: {codex: {selected: 2, failover_target: 1}}}, [{from: 'CX2', target: 'VB1'}]).clis.codex.failover_target,
  forecast_prefix_on: codexForecastPrefixMarkup({enabled: true, consensus_percent: 26}),
  forecast_prefix_off: codexForecastPrefixMarkup({enabled: false}),
  forecast_prefix_empty: codexForecastPrefixMarkup({enabled: true}),
  instance_title_failover: codexInstanceTitle({id: 2, label: 'main', selected: true, failover_target: 1}),
  flash_chunk_brightens_idle_full: flashCodexInstanceChunk(
    codexInstanceTileMarkup(
      {id: 1, home: '/h/.codex', windows: [{label: '5h', used_percent: 0, resets_at: NOW + 3600}]},
      {selected: 1}, 1, NOW),
    {id: 1, home: '/h/.codex', windows: [{label: '5h', used_percent: 0, resets_at: NOW + 3600}]},
    {selected: 1}, NOW,
    new Map([['1:/h/.codex:5h', {idle: true, latest: NOW}]])),
  mod1_mask_const: MOD1_MASK,
  failover_subcommand_const: CODEX_FAILOVER_SUBCOMMAND,
  poller_bin_const: POLLER_BIN,
};
print(JSON.stringify(results));
