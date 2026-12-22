#import <Cocoa/Cocoa.h>
// READ ONLY: compare native 1190 x 785 screenshots at 1x. Third column
// counts changed pixels to the right of the first em vs explicit PingFang.
int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 6)
            return 2;
        NSBitmapImageRep *images[4];
        for (int k = 0; k < 4; k++) {
            images[k] =
                [NSBitmapImageRep imageRepWithData:[NSData dataWithContentsOfFile:@(argv[k + 2])]];
            if (images[k].pixelsWide != 1190 || images[k].pixelsHigh != 785 ||
                images[k].bitsPerPixel != 32 || images[k].isPlanar)
                return 3;
        }
        for (int i = 0; i < atoi(argv[1]); i++)
            for (int k = 0; k < 4; k++) {
                int x0 = 999, delta = 0;
                for (int y = 172 + 40 * i; y < 196 + 40 * i; y++)
                    for (int x = 354; x < 1060; x++) {
                        unsigned char *p = images[k].bitmapData + y * images[k].bytesPerRow + x * 4;
                        if (p[0] < 165 && p[1] < 165 && p[2] < 165)
                            x0 = MIN(x0, x);
                        if (x >= 375 &&
                            memcmp(p, images[1].bitmapData + y * images[1].bytesPerRow + x * 4, 4))
                            delta++;
                    }
                printf("%d,%d,%d\n", k, x0, delta);
            }
    }
}
