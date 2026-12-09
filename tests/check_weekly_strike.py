"""Check rendered Codex strike pixels in a fresh GNOME Shell session.

Run with bash scripts/run_nested_desktop_test.sh -- python3 tests/check_weekly_strike.py.
Requires ffmpeg and Pillow for the X11 pixel comparison.
"""

import io
import json
import os
import shutil
import subprocess
import time
from pathlib import Path

from PIL import Image


def capture_panel():
    """Read the real GNOME panel pixels from the isolated display.

    Parameters: none.
    Returns: the top panel as an RGB image.
    """
    print("parameters=none")
    result = subprocess.run(
        ["ffmpeg", "-v", "error", "-f", "x11grab", "-draw_mouse", "0",
         "-video_size", "500x32", "-i", f"{os.environ['DISPLAY']}+780,0",
         "-frames:v", "1", "-threads", "1", "-f", "image2pipe", "-vcodec", "png", "-"],
        check=True, capture_output=True,
    )
    panel = Image.open(io.BytesIO(result.stdout)).convert("RGB")
    print(panel)
    return panel


def strike_rows(marked, unmarked):
    """Find red pixels matching 40% opacity over the same unmarked tile.

    Parameters: marked - captured restricted panel; unmarked - panel after the weekly reset.
    Returns: matching pixel counts per scanline across the width of the stripe.
    """
    print(f"marked={marked} unmarked={unmarked}")
    foreground = (255, 60, 60)
    result = {}
    for y in range(marked.height):
        columns = []
        for x in range(marked.width):
            plain = unmarked.getpixel((x, y))
            painted = marked.getpixel((x, y))
            if max(plain) > 80 or painted[0] - plain[0] < 60:
                continue
            if all(abs(actual - (0.4 * red + 0.6 * base)) <= 2
                   for actual, red, base in zip(painted, foreground, plain)):
                columns.append(x)
        if len(columns) >= 20 and columns[-1] - columns[0] >= 55:
            result[y] = len(columns)
    print(result)
    return result


assert os.environ.get("GSETTINGS_BACKEND") == "keyfile"
runtime = Path(os.environ["RUNTIME_DIRECTORY"])
assert os.stat(runtime).st_uid == os.getuid() and Path(os.environ["HOME"]).is_relative_to(runtime)

uuid = "agentic-cli-status@local"
repository = Path(__file__).resolve().parents[1]
extension = Path(os.environ["XDG_DATA_HOME"]) / "gnome-shell/extensions" / uuid
extension.parent.mkdir(parents=True)
shutil.copytree(repository / uuid, extension)
for schema, key, value in (
    ("org.gnome.shell", "enabled-extensions", f"['{uuid}']"),
    ("org.gnome.shell", "disable-user-extensions", "false"),
    ("org.gnome.desktop.interface", "enable-animations", "false"),
):
    subprocess.run(["gsettings", "set", schema, key, value], check=True)

now = time.time()
deadline = now + 86400
status_path = Path(os.environ["XDG_STATE_HOME"]) / "agentic-cli-status/status.json"
status_path.parent.mkdir()
status_path.write_text(json.dumps({
    "generated_at": now, "poll_interval_seconds": 1,
    "clis": {"codex": {"enabled": True, "selected": 1, "instances": [
        {"id": 1, "available": True, "windows": [
            {"label": "week", "used_percent": 25, "resets_at": deadline},
        ]},
        {"id": 2, "available": True, "windows": [
            {"label": "5h", "used_percent": 0, "resets_at": deadline},
            {"label": "week", "used_percent": 95, "resets_at": deadline},
        ], "failover_target": 1},
    ]}},
}))

acc_path = Path(os.environ["CODEX_AGENT_TRACKER_STATE_DIR"]) / "agent_status_snapshot.json"
acc_path.parent.mkdir()
acc_path.write_text(json.dumps({"codex_weekly_restricted": {"2": deadline}}))
shell_log = runtime / "shell.log"
with shell_log.open("wb") as stream:
    shell = subprocess.Popen(["gnome-shell", "--x11", "--sm-disable"], stdout=stream, stderr=stream)
try:
    for _ in range(120):
        diagnostic = shell_log.read_text(errors="replace")
        if f'restrictions={{"2":{deadline}' in diagnostic:
            break
        assert shell.poll() is None, diagnostic[-6000:]
        time.sleep(0.1)
    else:
        raise AssertionError(f"GNOME never loaded the saved restriction. {diagnostic[-6000:]}")
    marked_panel = capture_panel()

    # Publish a passed deadline while keeping the poller frame identical so the
    # before/after comparison measures only the strike.
    elapsed = 1
    acc_path.write_text(json.dumps({"codex_weekly_restricted": {"2": elapsed}}))
    for _ in range(100):
        if 'restrictions={"2":1}' in shell_log.read_text(errors="replace"):
            break
        time.sleep(0.1)
    else:
        raise AssertionError("GNOME did not refresh the passed restriction.")
    plain_panel = capture_panel()

    rows = strike_rows(marked_panel, plain_panel)
    assert len(rows) == 2 and max(rows) - min(rows) == 1, (
        f"Expected two adjacent scanlines of 40%-opacity red across CX2, got {rows}"
    )
finally:
    shell.terminate()
