"""Render a controlled Chromium reference locally, without a user profile."""

from pathlib import Path
import os
import subprocess
import tempfile

stage = Path(__file__).resolve().parents[4] / "target/wn-render"
binaries = sorted(
    (Path.home() / "Library/Caches/ms-playwright").glob(
        "chromium_headless_shell-*/chrome-headless-shell-mac-*/chrome-headless-shell"
    )
)
exe = os.environ.get("CHROME_HEADLESS_SHELL", binaries[-1] if binaries else None)
if not exe:
    raise SystemExit("Set CHROME_HEADLESS_SHELL to a local Chromium headless shell")
chars = (stage / "chars.txt").read_text() + "日" * 12
page = stage / "reference.html"
doc = """<!doctype html><html lang=zh-CN><meta charset=utf-8><style>
body{background:white;margin:0;display:flex;color:#252933;font:400 16px/24px "PingFang SC",sans-serif}
section{width:380px;box-sizing:border-box;padding-left:19px}div{height:40px;white-space:nowrap}
</style>"""
for style in [
    "",
    "font-kerning:none",
    "font-family:system-ui,sans-serif",
    "font-family:-apple-system,sans-serif;-webkit-font-smoothing:antialiased",
]:
    doc += (
        f'<section style="{style}">'
        + "".join(
            "<div>" + c + "行文字对齐，测试中文标点。ABC 123</div>" for c in chars
        )
        + "</section>"
    )
page.write_text(doc)
subprocess.run([exe, "--version"], check=True)
with tempfile.TemporaryDirectory(dir=stage) as profile:
    subprocess.run(
        [
            exe,
            "--headless",
            "--disable-background-networking",
            f"--user-data-dir={profile}",
            "--hide-scrollbars",
            "--force-device-scale-factor=1",
            "--window-size=1520,4920",
            f"--screenshot={stage / 'reference.png'}",
            page.as_uri(),
        ],
        check=True,
        timeout=30,
    )
