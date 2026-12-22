// Read native captures, never resize. 1190x785 @1x, 16pt, ink threshold 165.
#import <Cocoa/Cocoa.h>
static NSBitmapImageRep *readImage(NSString *path, int w, int h) {
    NSBitmapImageRep *p = [NSBitmapImageRep imageRepWithData:[NSData dataWithContentsOfFile:path]];
    if (!p || p.pixelsWide != w || p.pixelsHigh != h || p.isPlanar || p.bitsPerSample != 8 ||
        p.samplesPerPixel < 3) {
        fprintf(stderr, "Bad input %s\n", path.UTF8String);
        exit(2);
    }
    return p;
}
static unsigned char *pixel(NSBitmapImageRep *p, int x, int y) {
    return p.bitmapData + y * p.bytesPerRow + x * (p.bitsPerPixel / 8);
}
int main(int argc, char **argv) {
    @autoreleasepool {
        NSString *chars = [NSString stringWithContentsOfFile:@"chars.txt"
                                                    encoding:NSUTF8StringEncoding
                                                       error:NULL];
        if (chars.length != 111)
            return 2;
        NSBitmapImageRep *web = argc > 1 ? readImage(@(argv[1]), 1520, 4920) : nil;
        puts("glyph,mode,x_before,x_after,diff_outside_first,raw_diff_vs_A,web_min_mae,y_offset");
        for (int k = 0; k < 4; k++) {
            NSBitmapImageRep *sample =
                readImage([NSString stringWithFormat:@"sample/key-%d.png", k], 1190, 785);
            int repeatDiff = 0;
            for (int y = 466; y < 490; y++)
                for (int x = 355; x < 883; x++)
                    repeatDiff += memcmp(pixel(sample, x, y), pixel(sample, x, y + 40), 3) != 0;
            fprintf(stderr, "Mode %d repeated row delta %d\n", k, repeatDiff);
            if (repeatDiff)
                return 3;
            for (int b = 0; b < 111; b += 14)
                @autoreleasepool {
                    NSBitmapImageRep *imgs[3];
                    for (int r = 0; r < 3; r++) {
                        NSString *name =
                            [NSString stringWithFormat:@"ink-%d/%@-%d.png", b,
                                                       r == 1 ? @"toggle" : @"key", r == 2 ? 0 : k];
                        imgs[r] = readImage(name, 1190, 785);
                    }
                    for (int j = 0; j < 14 && j + b < 111; j++) {
                        int left[] = {1000, 1000}, changed = 0, versus = 0;
                        int error[7] = {0};
                        for (int i = 0; i < 24; i++)
                            for (int x = 356; x < 683; x++) {
                                int y = 172 + j * 40 + i;
                                for (int r = 0; r < 2; r++) {
                                    unsigned char *p = pixel(imgs[r], x, y);
                                    if (p[0] < 165 && p[1] < 165 && p[2] < 165)
                                        left[r] = MIN(x, left[r]);
                                }
                                if (x >= 375)
                                    changed +=
                                        memcmp(pixel(imgs[0], x, y), pixel(imgs[1], x, y), 3) != 0;
                                versus +=
                                    memcmp(pixel(imgs[0], x, y), pixel(imgs[2], x, y), 3) != 0;
                                if (web && x >= 375 && x < 583 && i >= 3 && i <= 20)
                                    for (int dy = -3; dy <= 3; dy++)
                                        error[dy + 3] +=
                                            abs((int)pixel(imgs[0], x, y)[1] -
                                                (int)pixel(web, x - 340, (b + j) * 40 + i + dy)[1]);
                            }
                        int best = 3;
                        for (int i = 0; i < 7; i++)
                            if (error[i] < error[best])
                                best = i;
                        printf("%s,%d,%d,%d,%d,%d,%.3f,%d\n",
                               [chars substringWithRange:NSMakeRange(b + j, 1)].UTF8String, k,
                               left[0], left[1], changed, versus, error[best] / (18. * 208),
                               best - 3);
                    }
                }
        }
    }
}
