# Harbor benchmark progress in the GNOME taskbar

[Back to the README](../README.md)

Harbor runs benchmark jobs for coding agents. The `model_status_bar` component also installs `harbor-taskbar`, which shows their progress.

## Detect and display Harbor runs

The same `model_status_bar` component installs `harbor-taskbar`, a separate
Rust observer and `harbor-taskbar.service` user service. It detects host-side
Harbor processes owned by your user through `/proc`, reads their job artifacts,
and adds Harbor cells to the existing taskbar workspace groups. ACC can be
stopped or absent: no wrapper, ACC registry entry, programming-prompts hook,
model request or Harbor modification is required.

Desktop bars and completion speech are intended for runs you start directly.
Agent verification should use `run_benchmark.sh --agent-run …` in the
programming-prompts benchmark, or `harbor run --quiet …` for raw Harbor. The
wrapper converts `--agent-run` to native `--quiet`; Harbor saves `quiet: true`
in the job config. Such jobs are excluded from both the taskbar snapshot and
completion announcements, including after completion, observer restarts or
`harbor jobs resume`. Native `--quiet` also suppresses Harbor's terminal progress.

As a backstop, the observer recognizes supported coding-agent executables in
the launch's parent chain (Codex, Claude, Grok, Qwen, Cline, opencode and tracked
provider launchers), including their known Node entrypoints. It remembers agent
origin in `watched.json`, keeping those runs hidden if the parent exits. Always
use the quiet parameter for verification: detached jobs whose agent ancestry
was never observable need the persisted config setting. Ordinary direct-user
launches without quiet mode retain their bars, estimates and completion speech.

Each Harbor cell sits beside agent cells under their shared workspace heading
(for example, `W2`), using the same dimensions, typography and progress-fill
colors. Only the **completed/total count above the bar** is pink, replacing the
agent timer in that position; the fill follows measured instance completion
and the approximate remaining time appears underneath. There is no separate
`H W2` label. Errors count as finished instances once; cancelled or interrupted
runs do not become successful completions. Finished and interrupted tracked
runs remain visible for five minutes. A missing/stale observer snapshot hides
the Harbor cells rather than leaving apparently live bars.

Detection supports direct or Python-script `harbor run`, `harbor jobs start`,
and `harbor jobs resume --job-path DIR` launches. It resolves relative paths
from the process's own working directory, reads YAML/JSON `-c`/`--config`,
honors `-o`/`--jobs-dir` and `--job-name`, and distinguishes concurrent default
timestamp-named jobs. Inaccessible processes or containers outside the host's
process/filesystem view cannot be discovered. Explicit `--jobs-dir` roots also
allow artifact-only monitoring; a stopped job without a previously discovered
process needs Harbor's final result to establish that it has stopped.

Estimates use the median duration per concurrency wave from up to 20 completed
runs with the same task set, agent models/reasoning effort and environment type.
The observer scans known job roots and live Harbor working directories for
history, bounded to five directory levels and 20,000 directory visits, caches
up to 1,000 samples for 60 seconds, and scales the estimate by the current
trial/concurrency wave count. As instances finish, elapsed wall time per
completed instance also projects the remaining work; the estimate uses the
larger of that projection and the historical countdown, so slow runs keep a
positive forecast after exceeding history. Without history, the live completion
pace supplies the forecast. Before the first completion, the observer uses
history when available, otherwise a provisional minute per concurrency wave,
increasing that duration if the first wave takes longer. While Harbor finalizes
its result, the display stays at `~1m` until the terminal status arrives. A
briefly missing estimate also displays a provisional `~1m`.

The bar always shows approximate remaining minutes for running jobs rather
than an overdue label. Early forecasts and runs with slow final instances can
be inaccurate; the observer recalculates every poll. Forecasts never increase
the measured progress fill. Harbor's naive timestamps are read in the machine's
local timezone.

A run observed running and then fully completed queues one announcement:
**“Harbor run on workspace 2 is done.”** Harbor uses the distinct female Kokoro
voice **`af_nicole`**. The persistent completion ledger prevents repeats after
service restarts; runs first discovered already finished are silent. Workspace
identity comes from actual Shell windows, including attached tmux clients;
moving a terminal updates it. Detached, sticky, ambiguous or stale placement
says **“an unknown workspace”**, never the focused workspace.

Speech uses the separately installed `agent-tts` engine and honors its existing
finish-event, silent, speed and volume settings. If the engine is missing,
progress and estimates keep working. Install the engine independently when
needed (no ACC installation or agent hooks are necessary):

```bash
bash ../linux_codex_claude_code_tts_announcements/install.sh --select engine
bash install.sh --select model_status_bar
systemctl --user status harbor-taskbar.service
journalctl --user -u harbor-taskbar.service
```

The service polls every two seconds. Routine observer traces are discarded by
its unit and the Shell rendering callbacks stay quiet. State lives under
`$XDG_STATE_HOME/harbor-taskbar` (default `~/.local/state/harbor-taskbar`):
`status.json`, remembered run paths in `watched.json`, `history.json`, fresh
Shell `placements.json`, `announcements.json`, and the singleton `observer.lock`.
Only one observer can own a state directory. Provider config is normalized to
public workload fields before tracing; credentials are not published or copied
into observer state. Uninstalling `model_status_bar` stops/removes the Harbor
service and executable while preserving this history.

The standalone public CLI accepts:

| Option | Meaning and default |
| --- | --- |
| `--once` | Publish one snapshot, process completion transitions and exit; otherwise monitor continuously. |
| `--jobs-dir DIR` | Additional artifact container, repeatable; default `~/jobs`. Process discovery also runs. |
| `--state-dir DIR` | Observer output directory; default `$XDG_STATE_HOME/harbor-taskbar`. Use a separate directory for diagnostic runs while the service owns the normal one. |
| `--proc-root DIR` | Process filesystem; default `/proc`. Useful for isolated fixtures. |
| `--interval SECONDS` | Finite positive polling interval; default `2`. |
| `--tts-command FILE` | Speech executable; default `~/.local/bin/agent-tts`. An absent engine leaves monitoring silent. |
| `-h`, `--help` | Print CLI usage and exit. |

```bash
harbor-taskbar --help
# Inspect a separate snapshot without touching the installed service's state:
harbor-taskbar --once --jobs-dir "$PWD/jobs" \
  --state-dir /tmp/harbor-inspect --tts-command /nonexistent
cat /tmp/harbor-inspect/status.json
# Continuous monitoring of additional roots in a separate diagnostic instance:
harbor-taskbar --jobs-dir /data/jobs --jobs-dir /other/jobs \
  --state-dir /tmp/harbor-extra --interval 5 --tts-command /nonexistent
# Build either native binary through the shared release builder:
bash scripts/build_agentic_cli_status.sh --bin harbor-taskbar --print
```

The service's delay and options can be changed with a normal user-unit
`ExecStart` override followed by `systemctl --user daemon-reload` and
`systemctl --user restart harbor-taskbar.service`. The GNOME indicator reads
the normal XDG state directory; custom diagnostic state directories do not
replace its input.
