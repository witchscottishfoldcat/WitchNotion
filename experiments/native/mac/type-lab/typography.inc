// Opt-in macOS typography experiment. The stock SDK never includes this file.
// The high bits are part of both the display-list and the shaping cache keys.
static NSFont *wnChinese(int mode, CGFloat size, BOOL bold) {
    static NSFont *fonts[2][2][64];
    int family = mode == 2;
    unsigned slot = (unsigned)size;
    if (slot >= 64 || size != slot)
        return nil;
    NSFont *face = fonts[family][bold][slot];
    if (face)
        return face;
    if (family) {
        static CGFontRef faces[2];
        if (!faces[bold]) {
            NSString *folder = NSBundle.mainBundle.resourcePath;
            if (getenv("WN_TYPE_FONTS"))
                folder = [NSString stringWithUTF8String:getenv("WN_TYPE_FONTS")];
            NSString *file = bold ? @"SourceHanSansCN-Bold.otf" : @"SourceHanSansCN-Regular.otf";
            NSURL *url = [NSURL fileURLWithPath:[folder stringByAppendingPathComponent:file]];
            CGDataProviderRef provider = CGDataProviderCreateWithURL((__bridge CFURLRef)url);
            if (provider) {
                faces[bold] = CGFontCreateWithDataProvider(provider);
                CGDataProviderRelease(provider);
            }
        }
        if (faces[bold])
            face = CFBridgingRelease(CTFontCreateWithGraphicsFont(faces[bold], size, NULL, NULL));
    } else {
        face =
            [NSFont fontWithName:bold ? @"PingFangSC-Semibold" : @"PingFangSC-Regular" size:size];
    }
    if (!face) {
        NSLog(@"WitchNotion: requested font unavailable (mode %d)", mode);
        return nil;
    }
    if (getenv("WN_TYPE_TRACE"))
        NSLog(@"Font %d: %@ %.2f", mode, face.fontName, size);
    fonts[family][bold][slot] = face;
    return face;
}
#include "cjk.inc"
// Align the ink of only the first visible Han glyph. Never change string
// indices, advances, caret geometry, or the following glyphs in a run.
static void wnDrawLine(CTLineRef line, CGContextRef ctx, NSString *s, NSUInteger start, Draw *d,
                       CGFloat scale) {
    if (((d->flags >> 24) & 3) != 3 || (d->flags & 4) || start >= s.length ||
        !wnHan([s characterAtIndex:start])) {
        CTLineDraw(line, ctx);
        return;
    }
    CFArrayRef runs = CTLineGetGlyphRuns(line);
    if (!CFArrayGetCount(runs))
        return;
    CTRunRef first = CFArrayGetValueAtIndex(runs, 0);
    for (size_t i = 0; i < d->count; i++) {
        WuiStyle t = d->styles[i];
        if (t.a <= start && start < t.b && (t.flags & (4 | 256 | 512))) {
            CTLineDraw(line, ctx);
            return;
        }
    }
    if (!CTRunGetGlyphCount(first) || CTRunGetStringRange(first).location != (CFIndex)start ||
        CTRunGetStatus(first) & (kCTRunStatusRightToLeft | kCTRunStatusNonMonotonic |
                                 kCTRunStatusHasNonIdentityMatrix)) {
        CTLineDraw(line, ctx);
        return;
    }
    CTFontRef face = CFDictionaryGetValue(CTRunGetAttributes(first), kCTFontAttributeName);
    if (!face || scale <= 0 || (CTFontGetSymbolicTraits(face) & kCTFontMonoSpaceTrait)) {
        CTLineDraw(line, ctx);
        return;
    }
    CGGlyph glyph;
    CTRunGetGlyphs(first, CFRangeMake(0, 1), &glyph);
    CGRect ink =
        CTFontGetBoundingRectsForGlyphs(face, kCTFontOrientationHorizontal, &glyph, NULL, 1);
    CGFloat size = CTFontGetSize(face);
    // At 1x a partially covered edge may light up the previous pixel.
    // Keep a small dead zone before shifting a glyph to the left.
    CGFloat target = size / 16. + 0.15 / scale;
    CGFloat correction = MAX(-size * 0.14, MIN(0., target - ink.origin.x));
    CGFloat dx = round(correction * scale) / scale;
    if (!dx || CGRectIsEmpty(ink) || CGRectGetMaxX(ink) + dx > size ||
        (start + 1 < s.length && [s rangeOfComposedCharacterSequenceAtIndex:start].length > 1)) {
        CTLineDraw(line, ctx);
        return;
    }
    CGContextSetTextPosition(ctx, dx, 0);
    CTRunDraw(first, ctx, CFRangeMake(0, 1));
    for (CFIndex i = 0; i < CFArrayGetCount(runs); i++) {
        CTRunRef run = CFArrayGetValueAtIndex(runs, i);
        CFIndex from = (i == 0);
        CFIndex count = CTRunGetGlyphCount(run);
        if (count > from) {
            CGContextSetTextPosition(ctx, 0, 0);
            CTRunDraw(run, ctx, CFRangeMake(from, count - from));
        }
    }
}
