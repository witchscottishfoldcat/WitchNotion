"""Check bidirectional M1 compatibility. Only isolated copies are opened."""

import os
import sqlite3
import subprocess
import sys
import tempfile
from pathlib import Path

stage = Path(__file__).resolve().parents[3] / "target" / "wn-md"
old = Path(sys.argv[1]).resolve()
new = stage / "test"
env = {
    k: v
    for k, v in os.environ.items()
    if not k.startswith(("WUI_", "WN_", "WITCHNOTION_"))
}
env.update(MallocNanoZone="0", MallocMaxMagazines="1", MallocSpaceEfficient="1")
for n in [10000, 50000]:
    sample = next((stage / "samples").glob(f"{n}*.md"))
    contents = sample.read_bytes()
    with tempfile.TemporaryDirectory(dir=stage) as tmp:
        root = Path(tmp)
        db = root / "db"
        files = root / "files"
        files.mkdir()
        source = files / sample.name
        source.write_bytes(contents)
        base = dict(env, WITCHNOTION_HOME=str(db), WN_MD_SAMPLES=str(files))
        if n == 50000:
            base["WN_MD_BIG"] = "1"
        for binary in [old, new]:
            dst = root / f"copy-{binary.name}.md"
            subprocess.run([binary, "--md-export", "1", dst], env=base, check=True)
            assert dst.read_bytes() == contents
        first, second = (old, new) if n == 10000 else (new, old)
        for binary, reopen in [(first, False), (second, True)]:
            params = dict(base, WN_MD_RUN="1")
            if reopen:
                params["WN_MD_REOPEN"] = "1"
            subprocess.run(
                [binary], env=params, timeout=45, check=True, stdout=subprocess.DEVNULL
            )
        expected = contents.decode().splitlines(keepends=True)
        expected[31 * 499 + 29] = "跳转" + expected[31 * 499 + 29]
        expected[-2] = "末尾汉字🌿" + expected[-2]
        for binary in [old, new]:
            dst = root / f"edited-{binary.name}.md"
            subprocess.run([binary, "--md-export", "1", dst], env=base, check=True)
            assert dst.read_bytes() == "".join(expected).encode()
        assert source.read_bytes() == contents
        con = sqlite3.connect(db / "workspace.sqlite3")
        assert con.execute("pragma quick_check").fetchone() == ("ok",)
        assert con.execute("select count(*) from blocks").fetchone()[0] <= 3
        con.close()
        print(
            f"PASS {n} {first.name} -> {second.name}: unedited / edited / source / SQLite"
        )
