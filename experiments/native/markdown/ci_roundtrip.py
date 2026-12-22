"""Run the shipped CLI on deterministic UTF-8 documents in a scratch directory."""

import os
import subprocess
import tempfile
from pathlib import Path

from fixtures import generate


def main():
    root = Path(os.environ["WN_SYNC_FIXTURES"])
    target = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
    editor = target / "release" / ("editor.exe" if os.name == "nt" else "editor")
    with tempfile.TemporaryDirectory() as tmp:
        for count in (10_000, 50_000):
            generate(root, count)
            source = next(root.glob(f"{count} *.md"))
            original = source.read_bytes()
            copy = Path(tmp) / source.name
            subprocess.run([editor, "--md-roundtrip", source, copy], check=True, timeout=90)
            if original != copy.read_bytes() or original != source.read_bytes():
                raise RuntimeError(f"Markdown bytes changed for {count} blocks")


if __name__ == "__main__":
    main()
