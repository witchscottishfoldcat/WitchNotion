static NSFont *wnChinese(CGFloat size, BOOL bold) {
    static NSFont *cache[2][65];
    if (size > 0 && size <= 64 && size == floor(size)) {
        unsigned k = (unsigned)size;
        if (!cache[bold][k]) cache[bold][k] = [NSFont fontWithName:bold ?
            @"PingFangSC-Semibold" : @"PingFangSC-Regular" size:size];
        return cache[bold][k];
    }
    return [NSFont fontWithName:bold ? @"PingFangSC-Semibold" : @"PingFangSC-Regular" size:size];
}
#include "cjk.inc"
#include "skia.inc"
static CGFloat wnAdjust(CTLineRef line, NSString *s, NSUInteger start, Draw *d, CGFloat scale) {
    if (!(d->flags & (8u << 24)) || start >= s.length || !wnHan([s characterAtIndex:start]) ||
        scale <= 0)
        return 0;
    CFArrayRef runs = CTLineGetGlyphRuns(line);
    if (!CFArrayGetCount(runs))
        return 0;
    CTRunRef first = CFArrayGetValueAtIndex(runs, 0);
    if (CTRunGetStatus(first) || !CTRunGetGlyphCount(first) ||
        CTRunGetStringRange(first).location != (CFIndex)start)
        return 0;
    NSFont *font = ((__bridge NSDictionary *)CTRunGetAttributes(first))[NSFontAttributeName];
    if (![font.fontName hasPrefix:@"PingFangSC-"] ||
        [s rangeOfComposedCharacterSequenceAtIndex:start].length != 1)
        return 0;
    CGGlyph g;
    CTRunGetGlyphs(first, CFRangeMake(0, 1), &g);
    static NSFont *faces[64];
    static CGGlyph glyphs[64];
    static CGRect inks[64];
    unsigned slot = (g ^ ((unsigned)font.pointSize << 3)) & 63;
    if (faces[slot] != font || glyphs[slot] != g) {
        faces[slot] = font;
        glyphs[slot] = g;
        inks[slot] = CTFontGetBoundingRectsForGlyphs((__bridge CTFontRef)font,
                                                     kCTFontOrientationHorizontal, &g, NULL, 1);
    }
    CGRect ink = inks[slot];
    CGFloat size = font.pointSize;
    return round(MAX(-size * 0.14, MIN(0., size / 16. + .15 / scale - ink.origin.x)) * scale) /
           scale;
}
// Use Skia for supported PingFang runs and Core Text for all other runs.
static void wnDrawLine(CTLineRef line, CGContextRef ctx, NSString *s, NSUInteger start,
                       NSUInteger stop, Draw *d, CGFloat scale) {
    if (!(d->flags & (4u << 24)) || start >= stop) {
        CTLineDraw(line, ctx);
        return;
    }
    CGFloat dx = wnAdjust(line, s, start, d, scale);
    CFArrayRef runs = CTLineGetGlyphRuns(line);
    WNLineTarget target = {0};
    for (CFIndex i = 0; i < CFArrayGetCount(runs); i++) {
        CTRunRef run = CFArrayGetValueAtIndex(runs, i);
        CFIndex n = CTRunGetGlyphCount(run);
        if (wnSkRun(run, ctx, scale, i ? 0 : dx, &target))
            continue;
        CFIndex from = (!i && dx != 0);
        if (from) {
            CGContextSetTextPosition(ctx, dx, 0);
            CTRunDraw(run, ctx, CFRangeMake(0, 1));
        }
        if (n > from) {
            CGContextSetTextPosition(ctx, 0, 0);
            CTRunDraw(run, ctx, CFRangeMake(from, n - from));
        }
    }
    if (target.surface)
        sk_surface_unref(target.surface);
}
