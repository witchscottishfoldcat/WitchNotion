// Compile with -I pointing to the staged host to exercise the real shape cache.
#include "mac/raster.h"
int main(void) {
    @autoreleasepool {
        NSString *sample = @"中文排版，逐字对齐。";
        for (int mode = 0; mode < 4; mode++) {
            Draw d = {.op = 2,
                      .w = 716,
                      .size = 16,
                      .flags = (unsigned)mode << 24,
                      .text = (const uint8_t *)sample.UTF8String,
                      .len = [sample lengthOfBytesUsingEncoding:NSUTF8StringEncoding]};
            WUIShapedLines *layout = shape(&d);
            CTLineRef line = (__bridge CTLineRef)layout.single;
            if (!line)
                return 2;
            CTRunRef first = CFArrayGetValueAtIndex(CTLineGetGlyphRuns(line), 0);
            CTFontRef f = CFDictionaryGetValue(CTRunGetAttributes(first), kCTFontAttributeName);
            NSString *name = CFBridgingRelease(CTFontCopyPostScriptName(f));
            printf("%d %s", mode, name.UTF8String);
            if (mode && ![name isEqualToString:(mode == 2 ? @"SourceHanSansCN-Regular"
                                                          : @"PingFangSC-Regular")])
                return 3;
            for (int i = 0; i < sample.length; i++) {
                CGFloat dx = CTLineGetOffsetForStringIndex(line, i + 1, NULL) -
                             CTLineGetOffsetForStringIndex(line, i, NULL);
                printf(" %.3f", dx);
                if (mode && fabs(dx - 16.) > 0.01)
                    return 4;
            }
            puts("");
        }
    }
}
