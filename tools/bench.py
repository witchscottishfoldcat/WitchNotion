"""macOS release, real files and window. Each round starts in an empty workspace."""

import csv
import math
import os
import sqlite3
import statistics
import subprocess
import sys
import time
from pathlib import Path
from tempfile import TemporaryDirectory

root = Path(__file__).resolve().parents[1]
target = Path(os.environ.get("CARGO_TARGET_DIR", root / "target"))
base = Path(os.environ.get("WN_STAGE", target / "macos")).resolve()
binary = base / "test"
env = {
    k: v
    for k, v in os.environ.items()
    if not k.startswith(("WN_", "WUI_", "WITCHNOTION_"))
}
env.update(
    MallocNanoZone="0",
    MallocMaxMagazines="1",
    MallocSpaceEfficient="1",
)
repeat = int(os.environ.get("ROUNDS", "4"))
long = "--long" in sys.argv
prefix = "long" if long else "short"
if long:
    env["WN_LONG"] = "1"
rows = []
columns = "blocks round first_idle_ms idle_MB peak_MB scroll_cpu_ms input_p50_ms input_p95_ms scroll_p50_ms scroll_p95_ms reopen_idle_ms reopen_peak_MB".split()


def run(home, n, reopen):
    var = dict(
        env,
        WN_MD_RUN="1",
        WN_MD_SAMPLES=str(home / "files"),
        WITCHNOTION_HOME=str(home / "db"),
    )
    if n == 50000:
        var["WN_MD_BIG"] = "1"
    if reopen:
        var["WN_MD_REOPEN"] = "1"
    t = time.monotonic()
    with subprocess.Popen(
        [binary], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, env=var
    ) as proc:
        lines = []
        elapsed = None
        for line in proc.stdout:
            if line.startswith("STAT,idle,"):
                elapsed = 1000 * (time.monotonic() - t)
            lines.append(line.strip().split(","))
        logfile = base / f"{prefix}-{n}-{round_no}-{'reopen' if reopen else 'run'}.log"
        logfile.write_text("".join(",".join(line) + "\n" for line in lines))
        assert proc.wait() == 0 and elapsed is not None, (logfile, lines[-4:])
    d = {r[1]: list(map(float, r[2:])) for r in lines if r[0] == "STAT"}
    if reopen:
        return [elapsed, d["reopened"][2]]
    result = [elapsed, d["idle"][1], d["jump"][2], d["scrolled"][3] - d["typed"][3]]
    for k, count in [("EDIT", 90), ("SCROLL", 1800 if long else 180)]:
        samples = sorted(float(r[2]) for r in lines if r[0] == k)
        assert len(samples) == count
        result.extend(
            [statistics.median(samples), samples[math.ceil(count * 0.95) - 1]]
        )
    return result


for round_no in range(1, repeat + 1):
    for n in [10000, 50000] if round_no % 2 else [50000, 10000]:
        with TemporaryDirectory(dir=base) as tmp:
            home = Path(tmp)
            folder = home / "files"
            folder.mkdir()
            src = next((base / "samples").glob(f"{n}*.md"))
            data = src.read_bytes()
            f = folder / src.name
            f.write_bytes(data)
            metrics = run(home, n, False) + run(home, n, True)
            con = sqlite3.connect(home / "db/workspace.sqlite3")
            assert con.execute(
                "SELECT length(layout)/4 FROM docs WHERE page=1"
            ).fetchone() == (n,)
            dirty = con.execute(
                "SELECT count(*) FROM blocks WHERE page=1"
            ).fetchone()[0]
            con.close()
            assert 2 <= dirty <= 3, dirty
            dst = home / "out.md"
            subprocess.run(
                [binary, "--md-export", "1", dst],
                env=dict(env, WITCHNOTION_HOME=str(home / "db")),
                check=True,
                stdout=subprocess.DEVNULL,
            )
            expected = data.decode().splitlines(keepends=True)
            expected[31 * 499 + 29] = "跳转" + expected[31 * 499 + 29]
            expected[-2] = "末尾汉字🌿" + expected[-2]
            published = home / "db" / "Notes" / src.name
            assert published.read_bytes() == "".join(expected).encode(), published
            assert (
                f.read_bytes() == data
                and dst.read_bytes() == "".join(expected).encode()
            ), n
            row = [n, round_no] + [round(x, 5) for x in metrics]
            print(row, flush=True)
            rows.append(row)
with (base / f"{prefix}.csv").open("w", newline="") as stream:
    writer = csv.writer(stream)
    writer.writerow(columns)
    writer.writerows(rows)
for n in (10000, 50000):
    group = [r for r in rows if r[0] == n]
    print(n, "median", dict(zip(columns, map(statistics.median, zip(*group)))), "peak", max(r[4] for r in group))
