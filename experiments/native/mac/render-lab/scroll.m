#import <Cocoa/Cocoa.h>
static NSBitmapImageRep *load(NSString *state, int mode) {
    NSString *p = [NSString stringWithFormat:@"%@-%d.png", state, mode];
    NSBitmapImageRep *image = [NSBitmapImageRep imageRepWithData:[NSData dataWithContentsOfFile:p]];
    if (!image || image.pixelsWide != 1190 || image.pixelsHigh != 785 || image.bitsPerPixel != 32)
        exit(2);
    return image;
}
int main() {
    @autoreleasepool {
        int fails = 0;
        for (int i = 0; i < 4; i++) {
            NSBitmapImageRep *base = load(@"toggle", i);
            for (NSString *state in @[ @"roll", @"back" ]) {
                NSBitmapImageRep *other = load(state, i);
                int delta = [state isEqualToString:@"roll"] ? 29 : 0;
                int changes = 0, x1 = 1190, x2 = 0, y1 = 785, y2 = 0;
                // Skip the first row's blinking insertion point and the scrollbar.
                for (int y = 203; y < 742; y++)
                    for (int x = 356; x < 1068; x++) {
                        unsigned char *a = base.bitmapData + y * base.bytesPerRow + x * 4;
                        unsigned char *b =
                            other.bitmapData + (y - delta) * other.bytesPerRow + x * 4;
                        if (memcmp(a, b, 3)) {
                            changes++;
                            x1 = MIN(x1, x);
                            x2 = MAX(x2, x);
                            y1 = MIN(y1, y);
                            y2 = MAX(y2, y);
                        }
                    }
                printf("%d %s changed=%d", i, state.UTF8String, changes);
                if (changes) {
                    printf(" x=%d..%d y=%d..%d", x1, x2, y1, y2);
                    fails++;
                }
                puts("");
            }
        }
        return fails;
    }
}
