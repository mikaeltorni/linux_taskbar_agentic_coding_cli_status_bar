/* acc_constants.js - Shared constants: filenames, panel colors, task categories, phase palette.
 *
 * Sibling module of extension.js (acc-model-status@local): GNOME Shell loads
 * extension.js as the entry, which imports this module. Declarations keep
 * their original form; public names are re-exported at the bottom.
 */


/** Document published by the Agent Command Center monitor. */
const PAYLOAD_FILENAME = 'model_status_bar.json';

/** Local acknowledgement state for finished turns. */
const UNREAD_FILENAME = 'model-status-unread.json';

/** Persisted tok/s samples per harness, kept next to the published payload. */
const RATE_HISTORY_FILENAME = 'model-status-rate-history.json';

/** Sliding window over which the tok/s peak average is measured. */
const RATE_WINDOW_MS = 15_000;

/** Panel accent color for the merged running total (matches ``.ams-box``). */
const CHIP_TOTAL_COLOR = '#ffb454';

/** Saved taskbar visibility choices for tracked instances. */
const HIDDEN_PANEL_FILENAME = 'model-status-hidden-instances.json';

const PANEL_SLOT_PREFIX = 'panel-slot:';

/** Refresh Phrase Automation's live hover while the tile stays under the pointer. */
const TASK_HOVER_TARGET_REFRESH_US = 500_000;

/** Grace period before a pointer that left the tile but not the box dismisses the hover. */
const TASK_HOVER_LEAVE_DELAY_MS = 250;

/** Tracker state directory relative to the user's state home. */
const STATE_DIR_NAME = 'codex-agent-tracker';

/** Environment override honored by the tracker (and therefore by us). */
const STATE_DIR_ENV = 'CODEX_AGENT_TRACKER_STATE_DIR';

/** Mutter key names that can alias the physical key above Tab. */
const AGENT_STATUS_MENU_ACCELERATORS = new Set(['<alt>above_tab', '<alt>section', '<alt>grave', '<alt>0x31']);

/** Preserve the user's group-switch accelerators while this extension is active. */
const SWITCH_GROUP_SCHEMA = 'org.gnome.desktop.wm.keybindings';

const SWITCH_GROUP_KEY = 'switch-group';

const MENU_ACCELERATOR_BACKUP_FILENAME = 'model-status-menu-keybinding-backup.json';

/** Safety-net re-read interval (seconds); the file monitor does the real work. */
const POLL_SECONDS = 15;

// Bridge two safety polls if the window title and tracker snapshot update separately.
const RENAME_MATCH_TIMEOUT_MS = 2 * POLL_SECONDS * 1000;

// Mirrors TASK_COLORS in linux_agent_command_center scripts/agent_activity_age.py:
// the first nine entries define the Alt+1..Alt+9 hotkeys in the rename editor below.
const TASK_CATEGORIES = [
    {name: 'feature', color: '#4ade80'},
    {name: 'bugfix', color: '#f87171'},
    {name: 'docs', color: '#60a5fa'},
    {name: 'query', color: '#22d3ee'},
    {name: 'config', color: '#fbbf24'},
    {name: 'refactor', color: '#c084fc'},
    {name: 'test', color: '#f472b6'},
    {name: 'prompt', color: '#2dd4bf'},
    {name: 'other', color: '#cbd5e1'},
    {name: 'performance', color: '#38bdf8'},
];

// Mirrors CATEGORY_AI_HINT in scripts/task_category.py.
const CATEGORY_AI_HINT = "No Alt+number: AI picks the category from the new title and this session's context";

/** How long the chosen-category notice stays at the popup's top-left corner. */
const CATEGORY_NOTICE_MS = 2600;

/** Payload older than this is rendered dimmed — the monitor is not publishing. */
const STALE_SECONDS = 180;

/** Fallback icon for providers this extension ships no artwork for. */
const FALLBACK_ICON = 'acc-provider-generic-symbolic';

/** Phases contributing to the scoped provider counters. */
const RUNNING_PHASES = new Set(['RUNNING']);

const ATTENTION_PHASES = new Set(['WAITING', 'INTERRUPTED']);

/** Keep the CX identity endpoints in sync with agentic-cli-status@local. */
const INSTANCE_TAG_FIRST_RGB = [0x7e, 0xc8, 0xff];

const INSTANCE_TAG_LAST_RGB = [0xa8, 0x56, 0xe8];

/**
 * Agent phase palette — the SAME colors the phrase automation notes menu uses
 * for its agent badges (AGENT_PHASE_BADGE_COLORS in
 * src/overlay/notes_display.py). Keep the two in sync: a status looks the same
 * whether you read it in the notes overlay or in this panel menu.
 */
const PHASE_COLORS = {
    RUNNING: '#e6c200',
    GOAL: '#a855f7',
    QUESTION: '#c084fc',
    ANSWERED: '#5ca8ff',
    RATE: '#f472b6',
    ATTN: '#ffb454',
    WAITING: '#ffb454',
    DONE: '#22c55e',
    DRAFT: '#84c32f',
    QUEUED_RESET: '#b5d747',
    STOPPED: '#ef4444',
    INTERRUPTED: '#ef4444',
    TRANSFERRED: '#c45c5c',
    UNKNOWN: '#7f8ea3',
};



export {PAYLOAD_FILENAME, UNREAD_FILENAME, RATE_HISTORY_FILENAME, RATE_WINDOW_MS, CHIP_TOTAL_COLOR, HIDDEN_PANEL_FILENAME, PANEL_SLOT_PREFIX, TASK_HOVER_TARGET_REFRESH_US, TASK_HOVER_LEAVE_DELAY_MS, STATE_DIR_NAME, STATE_DIR_ENV, AGENT_STATUS_MENU_ACCELERATORS, SWITCH_GROUP_SCHEMA, SWITCH_GROUP_KEY, MENU_ACCELERATOR_BACKUP_FILENAME, POLL_SECONDS, RENAME_MATCH_TIMEOUT_MS, TASK_CATEGORIES, CATEGORY_AI_HINT, CATEGORY_NOTICE_MS, STALE_SECONDS, FALLBACK_ICON, RUNNING_PHASES, ATTENTION_PHASES, INSTANCE_TAG_FIRST_RGB, INSTANCE_TAG_LAST_RGB, PHASE_COLORS};
