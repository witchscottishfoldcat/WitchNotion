"""Install Markdown-specific plane and text optimizations in the private host."""

import sys
from pathlib import Path

mac = Path(sys.argv[1]) / "mac"


def patch(name, old, new):
    p = mac / name
    body = p.read_text()
    if body.count(old) != 1:
        raise ValueError("Review " + name + " before staging " + old[:48])
    p.write_text(body.replace(old, new))


# Cache successful AND unavailable italic variants. The system font lookup for
# unsupported synthetic italics is otherwise repeated for each styled Han run.
patch(
    "cjk.inc",
    """                    CTFontRef italic = CTFontCreateCopyWithSymbolicTraits(
                        (__bridge CTFontRef)face, 0, NULL, kCTFontItalicTrait, kCTFontItalicTrait);
                    if (italic)
                        face = CFBridgingRelease(italic);""",
    """                    static NSFont *regular[8], *slanted[8];
                    unsigned slot = (((unsigned)face.pointSize * 3) + bold) % 8;
                    if (regular[slot] != face) {
                        regular[slot] = face;
                        CTFontRef italic = CTFontCreateCopyWithSymbolicTraits(
                            (__bridge CTFontRef)face, 0, NULL, kCTFontItalicTrait, kCTFontItalicTrait);
                        slanted[slot] = italic ? CFBridgingRelease(italic) : face;
                    }
                    face = slanted[slot];""",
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
patch(
    "render.inc",
    """    return [NSFont fontWithName:bold ? @"PingFangSC-Semibold" : @"PingFangSC-Regular" size:size];""",
    """    static NSFont *cache[2][65];
    if (size > 0 && size <= 64 && size == floor(size)) {
        unsigned k = (unsigned)size;
        if (!cache[bold][k]) cache[bold][k] = [NSFont fontWithName:bold ?
            @"PingFangSC-Semibold" : @"PingFangSC-Regular" size:size];
        return cache[bold][k];
    }
    return [NSFont fontWithName:bold ? @"PingFangSC-Semibold" : @"PingFangSC-Regular" size:size];""",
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

# Adjacent text strips frequently draw the same initial glyph. Cache only
# the ink origin, keyed by retained face and glyph. Scale rounding stays live.
if "wn-sync" in str(mac):
    patch("render.inc", """    CGRect ink = CTFontGetBoundingRectsForGlyphs((__bridge CTFontRef)font,
                                                 kCTFontOrientationHorizontal, &g, NULL, 1);""",
          """    static NSFont *faces[64];
    static CGGlyph glyphs[64];
    static CGRect inks[64];
    unsigned slot = (g ^ ((unsigned)font.pointSize << 3)) & 63;
    if (faces[slot] != font || glyphs[slot] != g) {
        faces[slot] = font;
        glyphs[slot] = g;
        inks[slot] = CTFontGetBoundingRectsForGlyphs((__bridge CTFontRef)font,
                                                     kCTFontOrientationHorizontal, &g, NULL, 1);
    }
    CGRect ink = inks[slot];""")
    patch("skia.inc", """    NSColor *color =
        [attrs[NSForegroundColorAttributeName] colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
    uint32_t argb = 0xff000000u | ((uint32_t)round(color.redComponent * 255) << 16) |
                    ((uint32_t)round(color.greenComponent * 255) << 8) |
                    (uint32_t)round(color.blueComponent * 255);""",
          """    static NSColor *sources[16];
    static uint32_t converted[16];
    NSColor *src = attrs[NSForegroundColorAttributeName];
    unsigned index = ((uintptr_t)(__bridge void *)src >> 5) & 15;
    if (!src || src != sources[index]) {
        NSColor *color = [src colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
        converted[index] = 0xff000000u | ((uint32_t)round(color.redComponent * 255) << 16) |
                        ((uint32_t)round(color.greenComponent * 255) << 8) |
                        (uint32_t)round(color.blueComponent * 255);
        sources[index] = src;
    }
    uint32_t argb = converted[index];""")
    # Retain shaped lines across small incremental redraws. Keep the cost cap.
    patch("raster.h", "#ifdef WUI_VIEW\n    // A small edit", "#if defined(WUI_VIEW) || defined(WUI_VECTOR)\n    // A small edit")
