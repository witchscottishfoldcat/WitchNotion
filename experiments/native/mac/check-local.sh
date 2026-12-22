#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/../../target/native/rust}"
export WITCHUI_HARNESS="$PWD/mac/local-test"
export MallocMaxMagazines=1 MallocNanoZone=0 MallocSpaceEfficient=1
export WITCHNOTION_HOME="$(mktemp -d "${TMPDIR:-/tmp}/witch-local.XXXXXX")"
trap 'rm -rf "$WITCHNOTION_HOME"' EXIT
cargo build --release --locked --features local --bin editor
"$CARGO_TARGET_DIR/release/editor"
if [[ -n "${WN_DENSE:-}" ]]; then
    python3 - "$WITCHNOTION_HOME" <<'DENSE'
import json,sqlite3,sys
from pathlib import Path
con=sqlite3.connect(Path(sys.argv[1])/'workspace.sqlite3')
block=json.loads(con.execute("select data from blocks where page=2 and slot=0").fetchone()[0])
assert block["kind"]=="Numbers" and len(block["cells"])==1000
assert block["cells"][480]["s"]=="第 481 项 · 嵌套列表"
print("DENSE SAVE OK")
DENSE
elif [[ -n "${WN_INPUT:-}" ]]; then
    WN_INPUT_REOPEN=1 "$CARGO_TARGET_DIR/release/editor"
elif [[ -n "${WN_LISTS:-}" ]]; then
    python3 - "$WITCHNOTION_HOME" <<'LISTS'
import json,sqlite3,sys
from pathlib import Path
con=sqlite3.connect(Path(sys.argv[1])/'workspace.sqlite3')
data=json.loads(con.execute("select data from blocks where page=2 and slot=0").fetchone()[0])
assert data['kind']=='Numbers'
assert [c['s'] for c in data['cells']]==['旅行准备','购买车票','预订住处','出发'],data
assert [c['depth'] for c in data['cells']]==[0,1,1,0],data
print('LIST UNDO OK')
LISTS
elif [[ -n "${WN_PAGE:-}" ]]; then
    python3 - "$WITCHNOTION_HOME" <<'PAGE'
import json,sqlite3,sys
from pathlib import Path
db=sqlite3.connect(Path(sys.argv[1])/'workspace.sqlite3')
tree=json.loads(db.execute('select tree from workspace').fetchone()[0])
page=tree['pages'][1]
print(page)
assert page['icon'] and page['cover']=='scene-0' and page['name']=='春日旅行计划'
blocks=[json.loads(row[0]) for row in db.execute('select data from blocks where page=2 order by slot')]
assert blocks[0]['kind']=='H2' and len(blocks)==3,blocks
PAGE
    WN_CHECK_PAGE=1 "$CARGO_TARGET_DIR/release/editor"
elif [[ -n "${WN_EDIT:-}" ]]; then
    python3 - "$WITCHNOTION_HOME" <<'CHECK'
import json, sqlite3, sys
from pathlib import Path
db=sqlite3.connect((Path(sys.argv[1])/'workspace.sqlite3').as_uri()+'?mode=ro',uri=True)
data=[json.loads(r[0]) for r in db.execute("select data from blocks where page=2 order by slot")]
assert [b["cells"][0]["s"] for b in data]==["Alpha beta\n第二行","笔记 B","笔记 C","文档末尾"],data
print("EDIT SAVE OK")
CHECK
elif [[ -n "${WN_LIBRARY:-}" ]]; then
    python3 - "$WITCHNOTION_HOME" <<'PYTHON'
from pathlib import Path
import json,sqlite3,sys
root=Path(sys.argv[1])
backup=next((root/"Backups").glob("*-manual.sqlite3"))
con=sqlite3.connect(backup)
assert con.execute("select count(*) from media").fetchone()[0]==1
blocks=[json.loads(row[0]) for row in con.execute("select data from blocks where page=2 order by slot")]
assert any(b['kind']=='Picture' and b['extras']['asset'] for b in blocks)
assert any(c.get('annotations') and c['annotations'][0]['target']=='page:3' for b in blocks for c in b['cells'])
assert any(c['runs'] for b in blocks for c in b['cells'])
print("Snapshot contains image, formatting and page reference")
PYTHON
elif [[ -z "${WN_PERF:-}" ]]; then
    python3 - "$WITCHNOTION_HOME" <<'PYTHON'
import json, sqlite3, sys
from pathlib import Path
db = sqlite3.connect((Path(sys.argv[1]) / 'workspace.sqlite3').as_uri()+'?mode=ro',uri=True)
page = json.loads(db.execute("SELECT tree FROM workspace").fetchone()[0])['active']
block = json.loads(db.execute("SELECT data FROM blocks WHERE page=? AND slot=0",(page,)).fetchone()[0])
assert block['cells'][0]['s'] == '重开测试退出前输入', block
print('SQLITE OK')
PYTHON
    WN_REOPEN=1 "$CARGO_TARGET_DIR/release/editor"
fi
