"""Build the application-specific macOS renderer without editing WitchUI."""
import shutil
import sys
from pathlib import Path

here = Path(__file__).resolve().parent
sdk = here.parents[1] / "WitchUI"
dest = Path(sys.argv[1])
mac = dest / "mac"
shutil.copytree(sdk / "native", dest, dirs_exist_ok=True)
for name in ["render.inc", "cjk.inc", "skia.inc"]:
    shutil.copyfile(here / name, mac / name)


def patch(name, old, new):
    p = mac / name
    body = p.read_text()
    if body.count(old) != 1:
        raise ValueError("Review " + name + " before staging " + old[:48])
    p.write_text(body.replace(old, new))


patch("raster.h", "static WUIShapedLines *shape(Draw *d) {",
      '#include "render.inc"\nstatic WUIShapedLines *shape(Draw *d) {')
patch("raster.h", "if (!d->flags && !d->count)\n        applyFallback(a, f);",
      "if (d->flags >> 24) wnSetFace(a,d);\n    else if (!d->flags && !d->count) applyFallback(a, f);")
# A paragraph can cross several 56pt strips. Keep caret geometry for
# every line, but rasterize only the lines touching this plane.
patch("raster.h", "    for (NSUInteger j = 0; j < count; j++) {", """    CGFloat firstY = v->minY, lastY = v->maxY;
if (c && count > 1) {
    CGRect clip = CGContextGetClipBoundingBox(c);
    firstY = MAX(firstY, CGRectGetMinY(clip));
    lastY = MIN(lastY, CGRectGetMaxY(clip));
}
for (NSUInteger j = 0; j < count; j++) {""")
patch("raster.h", "y + d->h + 5 >= v->minY && y - 5 <= v->maxY",
      "y + d->h + 5 >= firstY && y - 5 <= lastY")
patch("raster.h",
    "CTLineDraw(line, c);",
    "wnDrawLine(line,c,str,start,stop,d,v->scale);",
)
# Keep existing CA fill layers intact when an edit does not change the fill.
patch(
    "planes.h",
    "    l.frame = [stack->owner convertRectToLayer:NSMakeRect(d->x, d->y, d->w, d->h)];\n    l.backgroundColor = rgb(d->color).CGColor;\n    l.opacity = d->op == 10 ? d->size : 1;\n    l.cornerRadius = d->op == 1 ? d->size : 0;",
    """
    CGRect frame = [stack->owner convertRectToLayer:NSMakeRect(d->x, d->y, d->w, d->h)];
    if (!CGRectEqualToRect(l.frame, frame)) l.frame = frame;
    uint64_t key = (uint64_t)d->color + 1;
    if (l.stamp != key) {
        l.backgroundColor = rgb(d->color).CGColor;
        l.stamp = key;
    }
    float opacity = d->op == 10 ? d->size : 1;
    CGFloat radius = d->op == 1 ? d->size : 0;
    if (l.opacity != opacity) l.opacity = opacity;
    if (l.cornerRadius != radius) l.cornerRadius = radius;""",
)
# Skip Core Animation geometry conversion and property reads for the common
# case of an edit inside an otherwise stationary viewport.
patch(
    "planes.h",
    "@interface WUIPlane : CALayer",
    """@interface WUIPlane : CALayer {
@public
    CGRect wnRect, wnVisible, wnBounds;
    size_t wnWidth, wnHeight;
    CGFloat wnScale;
}""",
)
patch(
    "planes.h",
    "        item.kind = type;",
    """        item.kind = type;
        item->wnScale = 0;""",
)
patch(
    "planes.h",
    """    WUIPlane *l = [stack acquire:3];
    CGRect dst""",
    """    WUIPlane *l = [stack acquire:3];
    CGRect bounds = view.bounds;
    if (v->id && l.stamp == v->id && l->wnScale == scale &&
        w == l->wnWidth && h == l->wnHeight && CGRectEqualToRect(r,l->wnRect) &&
        CGRectEqualToRect(visible,l->wnVisible) && CGRectEqualToRect(bounds,l->wnBounds) &&
        (row || scalable || CGRectContainsRect(bounds,b)) && l.contents) {
        stack->used += w*h*4;
        return 2;
    }
    l->wnWidth = w; l->wnHeight = h; l->wnRect = r;
    l->wnVisible = visible; l->wnBounds = bounds; l->wnScale = scale;
    CGRect dst""",
)

# Retain shaped lines across small incremental redraws. Keep the cost cap.
patch("raster.h", "#ifdef WUI_VIEW\n    // A small edit", "#if defined(WUI_VIEW) || defined(WUI_VECTOR)\n    // A small edit")

if len(sys.argv) > 2 and sys.argv[2] == "test":
    tests = here.parents[1] / "tools" / "macos"
    for name in ("benchmark.inc", "motion.inc", "sync.inc"):
        shutil.copyfile(tests / name, dest / name)
    shutil.copyfile(tests / "window.m", dest / "mac.m")
else:
    (dest / "mac.m").write_text('#include "mac/window.m"\n')
