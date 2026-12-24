static inline BOOL wnHan(UniChar c) {
    return (c >= 0x3400 && c <= 0x9fff) || (c >= 0xf900 && c <= 0xfaff);
}
static inline BOOL wnCJK(UniChar c) {
    return wnHan(c) || (c >= 0x3000 && c <= 0x303f) || (c >= 0xff01 && c <= 0xff60) ||
           c == 0x2018 || c == 0x2019 || c == 0x201c || c == 0x201d || c == 0x2026 || c == 0x2014;
}
static void wnSetFace(NSMutableAttributedString *a, Draw *d) {
    if (d->flags & 4)
        return;
    NSString *s = a.string;
    NSUInteger len = s.length;
    for (NSUInteger i = 0; i < len;) {
        UniChar ch = [s characterAtIndex:i];
        if (!wnCJK(ch)) {
            i++;
            continue;
        }
        NSRange span;
        NSFont *old = [a attribute:NSFontAttributeName atIndex:i effectiveRange:&span];
        NSUInteger end = i + 1;
        while (end < NSMaxRange(span) && wnCJK([s characterAtIndex:end]))
            end++;
        if (old && !old.isFixedPitch) {
            BOOL bold = (d->flags & 1) != 0;
            for (size_t j = 0; j < d->count; j++)
                if (d->styles[j].a <= i && i < d->styles[j].b && (d->styles[j].flags & 1))
                    bold = YES;
            NSFont *face = wnChinese(old.pointSize, bold);
            if (face) {
                if (CTFontGetSymbolicTraits((__bridge CTFontRef)old) & kCTFontItalicTrait) {
                    static NSFont *regular[8], *slanted[8];
                    unsigned slot = (((unsigned)face.pointSize * 3) + bold) % 8;
                    if (regular[slot] != face) {
                        regular[slot] = face;
                        CTFontRef italic = CTFontCreateCopyWithSymbolicTraits(
                            (__bridge CTFontRef)face, 0, NULL, kCTFontItalicTrait, kCTFontItalicTrait);
                        slanted[slot] = italic ? CFBridgingRelease(italic) : face;
                    }
                    face = slanted[slot];
                }
                NSRange range = NSMakeRange(i, end - i);
                [a addAttribute:NSFontAttributeName value:face range:range];
                [a addAttribute:NSKernAttributeName value:@0 range:range];
            }
        }
        i = end;
    }
}
