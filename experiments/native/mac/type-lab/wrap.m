// Exercise a soft wrap followed by a hard break, with styled and mixed runs.
// Check each physical pixel outside the first cell, plus all caret stops and hits.
#include "mac/raster.h"
int main(void) {
    @autoreleasepool {
        NSString *text = @"日月山川口语AB\n目光中文";
        WuiStyle runs[] = {{1, 2, 1, 0x112233}, {6, 8, 1, 0x56789a}, {10, 11, 1, 0}};
        Draw specimen = {.op = 2,
                         .x = 4,
                         .y = 0,
                         .w = 64,
                         .h = 24,
                         .size = 16,
                         .color = 0x202124,
                         .text = (const uint8_t *)text.UTF8String,
                         .len = [text lengthOfBytesUsingEncoding:NSUTF8StringEncoding],
                         .styles = runs,
                         .count = 3,
                         .head = -1,
                         .anchor = -1};
        CGColorSpaceRef rgbSpace = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
#ifdef WN_RENDER_LAB
        for (int mode = 1; mode <= 4; mode++)
#endif
            for (int scale = 1; scale <= 2; scale++) {
                int width = 72 * scale, height = 72 * scale;
                uint32_t pixels[2][144 * 144];
                Draw commands[2] = {specimen, specimen};
                Canvas canvas = {.scale = scale, .minY = 0, .maxY = 72};
                for (int k = 0; k < 2; k++) {
                    memset(pixels[k], 255, sizeof(pixels[k]));
#ifdef WN_RENDER_LAB
                    commands[k].flags = (mode + (k ? 8 : 0)) << 24;
                    unsigned hits = wnCounts[mode];
#else
                commands[k].flags = (k ? 3 : 1) << 24;
#endif
                    canvas.ctx = CGBitmapContextCreate(
                        pixels[k], width, height, 8, 4 * width, rgbSpace,
                        kCGBitmapByteOrder32Little | (CGBitmapInfo)kCGImageAlphaPremultipliedFirst);
                    if (!canvas.ctx)
                        return 11;
                    CGContextTranslateCTM(canvas.ctx, 0, height);
                    CGContextScaleCTM(canvas.ctx, scale, -scale);
                    raster(&canvas, &commands[k], nil);
#ifdef WN_RENDER_LAB
                    if (wnCounts[mode] == hits)
                        return 17;
                    printf("mode=%d scale=%d opt=%d calls=%u ", mode, scale, k,
                           wnCounts[mode] - hits);
#endif
                    CGContextRelease(canvas.ctx);
                    canvas.ctx = NULL;
                    if (commands[k].height != 72 ||
                        ![shape(&commands[k]).ends isEqualToArray:@[ @4, @9, @13 ]])
                        return 12;
                }
                for (int row = 0; row < 3; row++) {
                    int changed = 0;
                    for (int y = row * 24 * scale; y < (row + 1) * 24 * scale; y++)
                        for (int x = 0; x < width; x++) {
                            int i = y * width + x;
                            if (pixels[0][i] != pixels[1][i]) {
                                if (x < 4 * scale || x >= 20 * scale)
                                    return 13;
                                changed++;
                            }
                        }
                    if (!changed)
                        return 14;
                    for (int x = 0; x < width; x++) {
                        for (int k = 0; k < 2; k++) {
                            commands[k].mx = x / (float)scale;
                            commands[k].my = row * 24 + 10;
                            raster(&canvas, &commands[k], nil);
                        }
                        if (commands[0].hit != commands[1].hit)
                            return 15;
                    }
                }
                for (int i = 0; i <= text.length; i++) {
                    for (int k = 0; k < 2; k++) {
                        commands[k].anchor = commands[k].head = i;
                        raster(&canvas, &commands[k], nil);
                    }
                    if (commands[0].cx != commands[1].cx || commands[0].cy != commands[1].cy)
                        return 16;
                }
                printf("%dx mixed runs, soft wrap, hard break, suffix, caret, hit tests OK\n",
                       scale);
            }
        CGColorSpaceRelease(rgbSpace);
    }
}
