#define WN_RENDER_LAB 1
static NSFont *wnChinese(int mode, CGFloat size, BOOL bold) {
    (void)mode;
    return [NSFont fontWithName:bold ? @"PingFangSC-Semibold" : @"PingFangSC-Regular" size:size];
}
#include "cjk.inc"
#include "skia.inc"
// Keep the block editor's wrap opportunities and caret indices in every mode.
// TextKit lays out and draws each resulting visual line in its own container.
static BOOL wnTextKit(NSAttributedString *attr, NSRange range, CGContextRef ctx, CGFloat dx) {
    static NSTextStorage *storage;
    static NSLayoutManager *manager;
    static NSTextContainer *container;
    if (!storage) {
        storage = [NSTextStorage new];
        manager = [NSLayoutManager new];
        manager.usesFontLeading = NO;
        container = [[NSTextContainer alloc] initWithContainerSize:NSMakeSize(100000, 512)];
        container.lineFragmentPadding = 0;
        [manager addTextContainer:container];
        [storage addLayoutManager:manager];
    }
    [storage setAttributedString:[attr attributedSubstringFromRange:range]];
    [manager ensureLayoutForTextContainer:container];
    NSRange glyphs = [manager glyphRangeForTextContainer:container];
    if (!glyphs.length)
        return NO;
    NSPoint loc = [manager locationForGlyphAtIndex:glyphs.location];
    [NSGraphicsContext saveGraphicsState];
    CGContextSaveGState(ctx);
    CGContextScaleCTM(ctx, 1, -1);
    NSGraphicsContext.currentContext =
        [NSGraphicsContext graphicsContextWithCGContext:ctx flipped:YES];
    if (dx) {
        [manager drawGlyphsForGlyphRange:NSMakeRange(glyphs.location, 1)
                                 atPoint:NSMakePoint(dx, -loc.y)];
        glyphs.location++;
        glyphs.length--;
    }
    if (glyphs.length)
        [manager drawGlyphsForGlyphRange:glyphs atPoint:NSMakePoint(0, -loc.y)];
    CGContextRestoreGState(ctx);
    [NSGraphicsContext restoreGraphicsState];
    return YES;
}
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
    CGRect ink = CTFontGetBoundingRectsForGlyphs((__bridge CTFontRef)font,
                                                 kCTFontOrientationHorizontal, &g, NULL, 1);
    CGFloat size = font.pointSize;
    return round(MAX(-size * 0.14, MIN(0., size / 16. + .15 / scale - ink.origin.x)) * scale) /
           scale;
}
static unsigned wnCounts[6];
static void wnDrawLine(CTLineRef line, CGContextRef ctx, NSString *s, NSUInteger start,
                       NSUInteger stop, Draw *d, CGFloat scale, NSAttributedString *attr) {
    unsigned mode = (d->flags >> 24) & 7;
    if (mode < 1 || mode > 4 || start >= stop) {
        CTLineDraw(line, ctx);
        return;
    }
    CGFloat dx = wnAdjust(line, s, start, d, scale);
    if (mode == 3 && attr && wnTextKit(attr, NSMakeRange(start, stop - start), ctx, dx)) {
        wnCounts[3]++;
        return;
    }
    if (mode < 3)
        wnCounts[mode]++;
    if (!dx && mode != 4) {
        CTLineDraw(line, ctx);
        return;
    }
    CFArrayRef runs = CTLineGetGlyphRuns(line);
    WNLineTarget target = {0};
    for (CFIndex i = 0; i < CFArrayGetCount(runs); i++) {
        CTRunRef run = CFArrayGetValueAtIndex(runs, i);
        CFIndex n = CTRunGetGlyphCount(run);
        if (mode == 4 && wnSkRun(run, ctx, scale, i ? 0 : dx, &target)) {
            wnCounts[4]++;
            continue;
        }
        if (mode == 4)
            wnCounts[5]++;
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
