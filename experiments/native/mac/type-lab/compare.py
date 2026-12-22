"""Measure physical ink bounds from the real app, with an isolated test DB."""

import json
import os
import sqlite3
import statistics
import subprocess
import tempfile
import sys
from collections import Counter
from pathlib import Path

base = Path(__file__).resolve().parent
render = "--render" in sys.argv
stage = base.parents[3] / ("target/wn-render" if render else "target/wn-type")
chars = "".join(
    dict.fromkeys(
        "上中一小口日目田图国同回大山风今明设计开发清晨月光落在窗台旁"
        "文字排版测试自然换行项目笔记从条竖线开始视觉偏移调整苹果花草"
        "左右我们下北门永人山川湖海读写中文早早高低对齐最先甲乙丙丁"
        "十了三子手水木点白米王品为之丁六新变化彩家天地玄黄宇宙洪荒"
    )
)
subprocess.run(
    [
        "clang",
        "-fobjc-arc",
        "-framework",
        "Cocoa",
        base / "measure.m",
        "-o",
        stage / "measure",
    ],
    check=True,
)
results = [[], [], [], []]
rows = ["glyph,system,pingfang,source_han,pingfang_optical,suffix_changed_pixels"]
with tempfile.TemporaryDirectory(dir=stage) as tmp:
    env = dict(
        os.environ,
        WITCHNOTION_HOME=tmp,
        WN_TYPE_SHOT="1",
        WN_TYPE_MODE="0" if render else "3",
        WN_OPTICAL="0",
        WN_TYPE_FONTS=str(stage / "font"),
        WN_SWITCH="1",
    )

    def capture(folder):
        folder.mkdir(exist_ok=True, parents=True)
        subprocess.run(
            [stage / "probe"],
            env=dict(env, WUI_SHOTS=str(folder)),
            stdout=subprocess.DEVNULL,
            check=True,
            timeout=15,
        )
        for m in range(4):
            assert (folder / f"mouse-{m}.png").read_bytes() == (
                folder / f"key-{m}.png"
            ).read_bytes()

    capture(stage / "sample")
    for start in range(0, len(chars), 14):
        batch = chars[start : start + 14]
        db = sqlite3.connect(Path(tmp) / "workspace.sqlite3")
        with db:
            for slot, ch in enumerate(batch):
                cell = json.loads(
                    db.execute(
                        "SELECT data FROM blocks WHERE page=1 AND slot=?", [slot]
                    ).fetchone()[0]
                )
                cell["kind"] = "P"
                cell["cells"][0]["s"] = ch + "行文字对齐，测试中文标点。ABC 123"
                db.execute(
                    "UPDATE blocks SET data=? WHERE page=1 AND slot=?",
                    [json.dumps(cell, ensure_ascii=False).encode(), slot],
                )
        db.close()
        folder = stage / f"ink-{start}"
        capture(folder)
        if render:
            continue
        lines = subprocess.check_output(
            [
                stage / "measure",
                str(len(batch)),
                *[folder / f"key-{m}.png" for m in range(4)],
            ],
            text=True,
        )
        group = []
        for i, line in enumerate(lines.splitlines()):
            mode, x, diff = map(int, line.split(","))
            assert mode == i % 4 and 359 <= x <= 367
            results[mode].append(x)
            group.append(x)
            if mode == 3:
                rows.append(",".join(map(str, [batch[i // 4], *group, diff])))
                group = []
                assert diff == 0, rows[-1]
if render:
    (stage / "chars.txt").write_text(chars)
    sys.exit(0)
assert len(rows) == len(chars) + 1
for m, xs in enumerate(results):
    print(m, len(xs), Counter(xs), round(statistics.pstdev(xs), 3))
(stage / "ink.csv").write_text("\n".join(rows) + "\n")
