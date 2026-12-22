"""Prepare an isolated SDK host for this experiment. Leave WitchUI unchanged."""

import shutil
import sys
from pathlib import Path

here = Path(__file__).resolve().parent
sdk = here.parents[3] / "WitchUI"
dest = Path(sys.argv[1])
dest.mkdir(exist_ok=True, parents=True)
shutil.copytree(sdk / "native", dest, dirs_exist_ok=True)
shutil.copyfile(here / "typography.inc", dest / "mac/typography.inc")
shutil.copyfile(here / "cjk.inc", dest / "mac/cjk.inc")
r = dest / "mac/raster.h"
s = r.read_text()


def patch(old, new):
    global s
    if s.count(old) != 1:
        raise ValueError("Review WitchUI host integration for " + old)
    s = s.replace(old, new)


patch(
    "static WUIShapedLines *shape(Draw *d) {",
    '#include "typography.inc"\nstatic WUIShapedLines *shape(Draw *d) {',
)
patch(
    "if (!d->flags && !d->count)\n        applyFallback(a, f);",
    "if (d->flags >> 24) wnSetFace(a,d);\n    else if (!d->flags && !d->count) applyFallback(a, f);",
)
render = sys.argv[3:] == ["render"]
if render:
    kit = here.parent / "render-lab"
    for f in kit.glob("*.inc"):
        shutil.copyfile(f, dest / "mac" / f.name)
    (dest / "mac/typography.inc").write_text('#include "render.inc"\n')
    patch(
        "@property(nonatomic, strong) NSString *str;",
        "@property(nonatomic, strong) NSString *str;\n@property(nonatomic, strong) NSAttributedString *wnAttr;",
    )
    patch(
        "layout.str = str;",
        "layout.str = str; if (((d->flags>>24)&7)==3) layout.wnAttr=a;",
    )
    # A paragraph can cross several 56pt strips. Keep caret geometry for
    # every line, but rasterize only the lines touching this plane.
    patch("    for (NSUInteger j = 0; j < count; j++) {", """    CGFloat firstY = v->minY, lastY = v->maxY;
    if (c && count > 1) {
        CGRect clip = CGContextGetClipBoundingBox(c);
        firstY = MAX(firstY, CGRectGetMinY(clip));
        lastY = MIN(lastY, CGRectGetMaxY(clip));
    }
    for (NSUInteger j = 0; j < count; j++) {""")
    patch("y + d->h + 5 >= v->minY && y - 5 <= v->maxY",
          "y + d->h + 5 >= firstY && y - 5 <= lastY")
    patch(
        "CTLineDraw(line, c);",
        "wnDrawLine(line,c,str,start,stop,d,v->scale,layout.wnAttr);",
    )
else:
    patch("CTLineDraw(line, c);", "wnDrawLine(line,c,str,start,d,v->scale);")
r.write_text(s)
if sys.argv[2] == "test":
    tests = here.parent / "local-test"
    for inc in tests.glob("*.inc"):
        shutil.copy(inc, dest)
    body = (
        (tests / "mac.m")
        .read_text()
        .replace(
            "../../../../WitchUI/tools/harness/desk-probe.m",
            str(sdk / "tools/harness/desk-probe.m"),
        )
    )
    body = body.replace(
        '      statline("idle");',
        """      statline("idle");
      if (getenv("WN_TYPE_SHOT")) {
          [v displayIfNeeded];
          shot(v,"sample");
          if (getenv("WN_SWITCH")) {
              for (int i=0; i<4; i++) {
                  char label[32];
                  tap(v,540+88*i,767);
                  [v displayIfNeeded];
                  snprintf(label,sizeof(label),"mouse-%d",i);
                  shot(v,label);
              }
              for (int i=0; i<4; i++) {
                  char label[32];
                  commandKey(v,18+i);
                  snprintf(label,sizeof(label),"key-%d",i);
                  shot(v,label);
              }
              commandKey(v,5);
              shot(v,"guide");
          }
          [w close];
          return;
      }""",
    )
else:
    body = '#include "mac/window.m"\n'
if render and sys.argv[2] == "test":
    shot_start = body.index('      if (getenv("WN_TYPE_SHOT"))')
    shot_end = body.index('      if (getenv("WN_DENSE"))', shot_start)
    body = body[:shot_start] + (kit / "capture.inc").read_text() + body[shot_end:]
(dest / "mac.m").write_text(body)
