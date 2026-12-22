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

sync=os.environ.get("WN_SYNC")=="1"
base = Path(__file__).resolve().parents[3] / "target" / ("wn-sync" if sync else "wn-md")
binary = base / "test"
# Supply the previous native probe, with its adjacent Skia dylib, for an
# interleaved same-content regression run. Apply identical checks to both.
baseline = os.environ.get("WN_MD_BASELINE")
if baseline and "--control" in sys.argv:
    raise SystemExit("Choose a baseline executable or a materialized control")
env = {
    k: v
    for k, v in os.environ.items()
    if not k.startswith(("WN_", "WUI_", "WITCHNOTION_"))
}
env.update(
    MallocNanoZone="0",
    MallocMaxMagazines="1",
    MallocSpaceEfficient="1",
    WN_TYPE_MODE="3",
    WN_OPTICAL="1",
)
repeat = int(os.environ.get("ROUNDS", "4"))
long = "--long" in sys.argv
prefix = "long" if long else "short"
if long:
    env["WN_LONG"] = "1"
series = prefix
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


def prepare_control(home, n, control):
    # Preserve the full native model while removing all lazy sources.
    folder = home / "db"
    subprocess.run(
        [binary, "--md-export", "1", home / "seed.md"],
        env=dict(env, WITCHNOTION_HOME=str(folder), WN_MD_SAMPLES=str(home / "files")),
        stdout=subprocess.DEVNULL,
        check=True,
    )
    if not control:
        return
    con = sqlite3.connect(folder / "workspace.sqlite3")
    with con, (base / f"control-{n}.jsonl").open("rb") as rows:
        con.execute("delete from md_pages")
        con.execute("delete from md_source")
        con.execute("UPDATE docs SET layout=? WHERE page=1", (bytes([255]) * 4 * n,))
        con.executemany("INSERT INTO blocks VALUES(1,?,?)", enumerate(rows))
        assert con.execute("select count(*) from blocks where page=1").fetchone() == (
            n,
        )
    con.close()


paired = "--control" in sys.argv or bool(baseline)
for round_no in range(1, repeat + 1):
    for n in [10000, 50000] if round_no % 2 else [50000, 10000]:
        order = [False, True] if paired else [False]
        if paired and round_no % 2 == 0:
            order.reverse()
        for control in order:
            prefix = (
                "control"
                if control
                else ("lazy" if paired else ("long" if long else "short"))
            )
            if baseline:
                binary = Path(baseline) if control else base / "test"
                prefix = ("before-" if control else "after-") + series
            with TemporaryDirectory(dir=base) as tmp:
                home = Path(tmp)
                folder = home / "files"
                folder.mkdir()
                src = next((base / "samples").glob(f"{n}*.md"))
                data = src.read_bytes()
                f = folder / src.name
                f.write_bytes(data)
                if paired and not baseline:
                    prepare_control(home, n, control)
                metrics = run(home, n, False) + run(home, n, True)
                con = sqlite3.connect(home / "db/workspace.sqlite3")
                assert con.execute(
                    "SELECT length(layout)/4 FROM docs WHERE page=1"
                ).fetchone() == (n,)
                dirty = con.execute(
                    "SELECT count(*) FROM blocks WHERE page=1"
                ).fetchone()[0]
                con.close()
                if control and not baseline:
                    assert dirty == n
                else:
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
                    if sync and binary == base / "test":
                        published=home/"db"/"Notes"/src.name
                        assert published.read_bytes()=="".join(expected).encode(),published
                    assert (
                        f.read_bytes() == data
                        and dst.read_bytes() == "".join(expected).encode()
                    ), n
                row = [prefix, n, round_no] + [round(x, 5) for x in metrics]
                print(row, flush=True)
                rows.append(row)
                output = (
                    f"compare-{series}.csv"
                    if baseline
                    else ("paired.csv" if paired else f"{prefix}.csv")
                )
                with (base / output).open("w", newline="") as csv_out:
                    w = csv.writer(csv_out)
                    w.writerow((["mode"] if paired else []) + columns)
                    w.writerows(rows if paired else [item[1:] for item in rows])
for mode in sorted(set(row[0] for row in rows)):
    for n in (10000, 50000):
        group = [a[1:] for a in rows if a[0] == mode and a[1] == n]
        print(
            mode,
            n,
            "median",
            dict(zip(columns, [round(statistics.median(c), 4) for c in zip(*group)])),
            "highest",
            max(a[4] for a in group),
        )
