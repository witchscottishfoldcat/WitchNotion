"""Four balanced rounds. Each process uses a fresh local workspace, no captures."""

import os
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

render = "--render" in sys.argv
stage = Path(__file__).resolve().parents[4] / (
    "target/wn-render" if render else "target/wn-type"
)
env = dict(
    os.environ,
    WN_TYPE_FONTS=str(stage / "font"),
    MallocNanoZone="0",
    MallocMaxMagazines="1",
    MallocSpaceEfficient="1",
    WN_PERF="1",
)
for key in ("WUI_SHOTS", "WN_LONG", "WN_TYPE_TRACE", "WN_TYPE_SHOT"):
    env.pop(key, None)
long = "--long" in sys.argv
reverse = long and "--reverse" in sys.argv
prefix = "reverse-" if reverse else "long-" if long else ""
if render:
    env["WN_OPTICAL"] = "1"
if long:
    env["WN_LONG"] = "1"
data = [[], [], [], []]
rows = [
    "mode,round,idle_MB,peak_MB,scroll_cpu_ms,edit_p50_ms,edit_p95_ms,scroll_p50_ms,scroll_p95_ms"
]
for n, order in enumerate(["30" if reverse else "03"] if long else ["0132", "1203", "2310", "3021"]):
    for m in order:
        with tempfile.TemporaryDirectory(dir=stage) as home:
            log = subprocess.check_output(
                [stage / "probe"],
                text=True,
                timeout=90 if long else 30,
                env=dict(env, WN_TYPE_MODE=m, WITCHNOTION_HOME=home),
            )
        (stage / f"{prefix}perf-{m}-{n}.log").write_text(log)
        records = [line.split(",") for line in log.splitlines()]
        d = {r[1]: list(map(float, r[2:])) for r in records if r[0] == "STAT"}
        values = [d["idle"][1], d["jump"][2], d["scrolled"][3] - d["typed"][3]]
        for k, count in [("EDIT", 90), ("SCROLL", 1800 if long else 180)]:
            times = sorted(float(r[2]) for r in records if r[0] == k)
            assert len(times) == count
            values.extend(
                [statistics.median(times), times[(count * 95 + 99) // 100 - 1]]
            )
        data[int(m)].append(values)
        rows.append(",".join([m, str(n + 1)] + [f"{x:.5f}" for x in values]))
        print(rows[-1], flush=True)
        (stage / f"{prefix}performance.csv").write_text("\n".join(rows) + "\n")
for m, group in enumerate(data):
    if not group:
        continue
    print(
        m,
        [round(statistics.median(c), 4) for c in zip(*group)],
        max(r[1] for r in group),
    )
