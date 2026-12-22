"""Isolated macOS/CLI round trip through a real external editor (no user config)."""

from pathlib import Path
import os, re, subprocess, sys, tempfile

app = Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    env = dict(os.environ, WITCHNOTION_HOME=str(root / "workspace"))

    def cli(*args, ok=True):
        p = subprocess.run([app, *args], env=env, capture_output=True, text=True)
        assert (p.returncode == 0) == ok, (p.stdout, p.stderr)
        return p.stdout

    for mode in ["yes", "no"]:
        src = root / f"{mode}.md"
        original = "## 春日散步\r\n\r\n**河岸** 的最后一行🌿\r\n".encode()
        src.write_bytes(original)
        page = re.search("page=(\\d+)", cli("--md-import", src))[1]
        assert src.read_bytes() == original
        before = src.stat().st_ino
        subprocess.run(
            [
                "/usr/bin/vim",
                "-Nu",
                "NONE",
                "-i",
                "NONE",
                "-n",
                "-es",
                "--noplugin",
                "--cmd",
                "set nomodeline encoding=utf-8",
                "-c",
                f"set writebackup backupcopy={mode}",
                "-c",
                "%s/河岸/远山/g",
                "-c",
                "wq",
                src,
            ],
            check=True,
            cwd=root,
            timeout=10,
        )
        updated = original.replace("河岸".encode(), "远山".encode())
        assert src.read_bytes() == updated
        cli("--md-export", page, src, ok=False)
        assert src.read_bytes() == updated
        out = root / f"export-{mode}.md"
        cli("--md-export", page, out)
        assert out.read_bytes() == original
        external = re.search("page=(\\d+)", cli("--md-import", src))[1]
        assert external != page
        second = root / f"external-{mode}.md"
        cli("--md-export", external, second)
        assert second.read_bytes() == updated
        print(
            f"Vim backupcopy={mode} file ID changed={src.stat().st_ino != before}, external + local + reimport + no-clobber PASS"
        )
