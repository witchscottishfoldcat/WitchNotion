#import <Cocoa/Cocoa.h>
#include <os/lock.h>
#include <malloc/malloc.h>
#include <stdlib.h>
#include <sys/mman.h>
static BOOL isProbe(void) {
    static dispatch_once_t once;
    static BOOL probe;
    dispatch_once(&once, ^{
      probe = getenv("WN_PROBE") || getenv("WN_SMOKE") || getenv("WN_SHOT");
    });
    return probe;
}

#include "../native.h"
#import <Cocoa/Cocoa.h>
#import <CoreText/CoreText.h>
#import <QuartzCore/QuartzCore.h>
#include <libproc.h>
#include <sys/resource.h>
#include "../../../WitchUI/native/mac/raster.h"
static CGImageRef diagram(void) {
    static CGImageRef img;
    if (!img) {
        CGDataProviderRef p = CGDataProviderCreateWithData(NULL, wn_image(), 1120 * 164 * 4, NULL);
        CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        img = CGImageCreate(1120, 164, 8, 32, 1120 * 4, space,
                            kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst, p, NULL,
                            true, kCGRenderingIntentDefault);
        CGColorSpaceRelease(space);
        CGDataProviderRelease(p);
    }
    return img;
}
// The same image can intersect several bands. Resample only when its
// physical dimensions change and retain at most one small immutable result.
static CGImageRef scaledDiagram(CGFloat w, CGFloat h, CGFloat scale) {
    static CGImageRef cached;
    size_t width = llround(w * scale), height = llround(h * scale);
    if (!width || !height || width * height > 135000 || width != w * scale || height != h * scale)
        return diagram();
    if (cached && CGImageGetWidth(cached) == width && CGImageGetHeight(cached) == height)
        return cached;
    CGColorSpaceRef cs = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef bitmap =
        CGBitmapContextCreate(NULL, width, height, 8, 0, cs,
                              kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst);
    CGColorSpaceRelease(cs);
    if (!bitmap)
        return diagram();
    CGContextDrawImage(bitmap, CGRectMake(0, 0, width, height), diagram());
    CGImageRef scaled = CGBitmapContextCreateImage(bitmap);
    CGContextRelease(bitmap);
    if (!scaled)
        return diagram();
    if (cached)
        CGImageRelease(cached);
    cached = scaled;
    return cached;
}
static void paint(void *ptr, Draw *d) {
    if (d->op == 7) {
        widthOf(d);
        return;
    }
    if ((d->op == 2 && d->head < 0 && d->mx < 0) || d->op == 6) {
        d->height = shape(d).lineCount * d->h;
        return;
    }
    raster(ptr, d, nil);
}

// VM-backed larger tiles can be returned to the kernel directly when the
// last Core Animation reader releases them, even during rapid scrolling.
// Published images can outlive the render pass and be released by CA
// on a different thread. Pool only returned pages, never a live provider.
static os_unfair_lock freeLock = OS_UNFAIR_LOCK_INIT;
static void *spare[17][3];
static size_t freeBytes;
static size_t binFor(size_t n) { return (n + 16383) / 16384; }
static void *acquireMap(size_t n) {
    size_t index = binFor(n);
    void *address = NULL;
    if (index <= 16) {
        os_unfair_lock_lock(&freeLock);
        for (int j = 0; j < 3; j++)
            if (spare[index][j]) {
                address = spare[index][j];
                spare[index][j] = NULL;
                freeBytes -= index * 16384;
                break;
            }
        os_unfair_lock_unlock(&freeLock);
    }
    return address
               ?: mmap(NULL, index * 16384, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0);
}
static void releaseMap(void *ref, const void *data, size_t n) {
    size_t index = binFor(n), bytes = index * 16384;
    if (index <= 16) {
        os_unfair_lock_lock(&freeLock);
        if (freeBytes + bytes <= 64 * 1024)
            for (int j = 0; j < 3; j++)
                if (!spare[index][j]) {
                    spare[index][j] = (void *)data;
                    freeBytes += bytes;
                    data = NULL;
                    break;
                }
        os_unfair_lock_unlock(&freeLock);
    }
    if (data)
        munmap((void *)data, bytes);
}
@interface Piece : NSObject {
  @public
    Draw cmd;
    WUIShapedLines *shaped;
    NSData *styles;
    BOOL focus;
}
@end
@implementation Piece
- (BOOL)isEqual:(id)other {
    return [self matches:other shift:0];
}
- (BOOL)matches:(id)other shift:(CGFloat)delta {
    if (!delta && other == self)
        return YES;
    if (![other isKindOfClass:Piece.class])
        return NO;
    Piece *p = other;
    // Retained layout identity includes the source, typography and run colors.
    // Repaint external image commands, whose pixel storage belongs to Rust.
    return !(cmd.op == 3 && cmd.text) && p->shaped == shaped && p->focus == focus &&
           p->cmd.op == cmd.op && p->cmd.x == cmd.x &&
           p->cmd.y == cmd.y + ((cmd.op == 4 || cmd.op == 5) ? 0 : delta) && p->cmd.w == cmd.w &&
           p->cmd.h == cmd.h && p->cmd.size == cmd.size && p->cmd.head == cmd.head &&
           p->cmd.anchor == cmd.anchor && p->cmd.color == cmd.color && p->cmd.flags == cmd.flags;
}
@end
typedef struct {
    __unsafe_unretained NSMutableArray *pieces;
    BOOL focused;
    __unsafe_unretained NSArray *last;
} List;
static void record(void *ptr, Draw *d) {
    List *list = ptr;
    if (d->op == 7) {
        widthOf(d);
        return;
    }
    if (d->op == 6) {
        WUIShapedLines *l = shape(d);
        d->height = l.lineCount * d->h;
        return;
    }
    WUIShapedLines *layout = nil;
    BOOL focus = NO;
    if (d->op == 2) {
        layout = shape(d);
        d->height = layout.lineCount * d->h;
        if (d->head >= 0) {
            Canvas measure = {NULL, list->focused};
            raster(&measure, d, layout);
        }
        focus = list->focused && d->head >= 0;
    }
    // Layout identity already checks the string, font and every run.
    // Reuse immutable entries by position without retaining text pointers.
    NSUInteger k = list->pieces.count;
    if (k < list->last.count && d->op != 3) {
        Piece *prev = list->last[k];
        const Draw *a = &prev->cmd;
        if (prev->shaped == layout && prev->focus == focus && d->op == a->op && d->x == a->x &&
            d->y == a->y && d->w == a->w && d->h == a->h && d->color == a->color &&
            d->size == a->size && d->flags == a->flags && d->anchor == a->anchor &&
            d->head == a->head) {
            [list->pieces addObject:prev];
            return;
        }
    }
    Piece *p = [Piece new];
    p->focus = focus;
    p->shaped = layout;
    // Cached shape identity already owns the run bytes. Keep a separate
    // copy only when the cache is saturated or the slice is misaligned.
    const uint8_t *runs = NULL;
    if (d->count && layout.identity) {
        runs = (const uint8_t *)layout.identity.bytes + layout.identity.length - d->count * sizeof(WuiStyle);
        if ((uintptr_t)runs % _Alignof(WuiStyle)) runs = NULL;
    }
    if (d->count && !runs)
        p->styles = [NSData dataWithBytes:d->styles length:d->count * sizeof(WuiStyle)];
    p->cmd = *d;
    if (d->op == 2) {
        p->cmd.text = NULL;
        p->cmd.styles = runs ? (const WuiStyle *)runs : p->styles.bytes;
    }
    [list->pieces addObject:p];
}
static void replay(CGContextRef ctx, NSArray *list, CGFloat scale, size_t top, size_t rows) {
    CGContextSaveGState(ctx);
    CGContextTranslateCTM(ctx, 0, top + rows);
    CGContextScaleCTM(ctx, scale, -scale);
    CGFloat clipTop = ((CGFloat)top + rows - CGBitmapContextGetHeight(ctx)) / scale;
    for (Piece *p in list) {
        Canvas target = {ctx, p->focus, clipTop, (top + rows) / scale, scale, scaledDiagram};
        Draw d = p->cmd;
        raster(&target, &d, p->shaped);
    }
    CGContextRestoreGState(ctx);
}
static void memory(double *current, double *peak) {
    struct rusage_info_v4 r = {0};
    proc_pid_rusage(getpid(), RUSAGE_INFO_V4, (rusage_info_t *)&r);
    *current = r.ri_phys_footprint / 1e6;
    *peak = r.ri_lifetime_max_phys_footprint / 1e6;
}
@interface Paper : NSView <NSTextInputClient> {
  @public
    Wn *editor;
    NSTrackingArea *track;
    NSPoint mouse;
    NSMutableArray<CALayer *> *tiles;
    CALayer *indicator;
    CGSize indicatorSize;
    NSArray *prior, *lastPieces;
    NSMutableData *scratch;
    CGContextRef stripeContext;
    CGColorSpaceRef displaySpace;
    BOOL invalid, wasFocused;
    NSBitmapImageRep *shot;
    size_t lastWidth, lastHeight;
    CGFloat lastScale, previousOffset;
    NSInteger priorPhase;
    unsigned frames;
    double nextMeter;
    NSData *meterBytes;
    CGFloat meterWidth;
    double lastMs, lastDraw, reportedMemory, reportedPeak;
    double pending;
}
- (void)refresh;
- (void)invalidate;
@end
static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1e6; }
@implementation Paper
- (instancetype)initWithFrame:(NSRect)r {
    if ((self = [super initWithFrame:r])) {
        editor = wn_new();
        [self registerForDraggedTypes:@[
            NSPasteboardTypeFileURL, NSPasteboardTypePNG, NSPasteboardTypeTIFF
        ]];
        self.wantsLayer = YES;
        self.layerContentsRedrawPolicy = NSViewLayerContentsRedrawOnSetNeedsDisplay;
        mouse = NSMakePoint(-1, -1);
    }
    return self;
}
- (void)dealloc {
    if (stripeContext)
        CGContextRelease(stripeContext);
    if (displaySpace)
        CGColorSpaceRelease(displaySpace);
    wn_free(editor);
}
- (BOOL)isFlipped {
    return YES;
}
- (BOOL)isOpaque {
    return YES;
}
- (BOOL)acceptsFirstResponder {
    return YES;
}
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    if (track)
        [self removeTrackingArea:track];
    track = [[NSTrackingArea alloc]
        initWithRect:NSZeroRect
             options:NSTrackingActiveInKeyWindow | NSTrackingMouseMoved |
                     NSTrackingMouseEnteredAndExited | NSTrackingInVisibleRect
               owner:self
            userInfo:nil];
    [self addTrackingArea:track];
}
- (void)send:(int)event shift:(BOOL)shift {
    Canvas v = {event == PAINT ? NSGraphicsContext.currentContext.CGContext : NULL,
                (isProbe() || self.window.isKeyWindow), .fallback = scaledDiagram};
    wn_frame(editor, &v, paint, self.bounds.size.width, self.bounds.size.height,
             event == PREPARE ? -1 : mouse.x, mouse.y, event, shift);
}
- (BOOL)wantsUpdateLayer {
    return YES;
}
- (void)setFrameSize:(NSSize)size {
    if (NSEqualSizes(self.frame.size, size))
        return;
    [super setFrameSize:size];
    [self invalidate];
}
- (void)viewDidChangeBackingProperties {
    [super viewDidChangeBackingProperties];
    [self invalidate];
}
- (void)invalidate {
    invalid = YES;
    [self setNeedsDisplay:YES];
}
- (void)updateLayer {
    BOOL focused = (isProbe() || self.window.isKeyWindow);
    if (!invalid && wasFocused == focused && tiles && lastScale == self.window.backingScaleFactor)
        return;
    invalid = NO;
    wasFocused = focused;
    frames++;
    CGFloat scale = self.window.backingScaleFactor ?: 1.;
    size_t w = ceil(self.bounds.size.width * scale), h = ceil(self.bounds.size.height * scale);
    if (!w || !h)
        return;
    const size_t band = ceil(54 * scale), guard = ceil(8 * scale);
    const NSInteger bodyStart = MIN(h, ceil(50 * scale));
    const NSInteger bodyEnd = MAX(bodyStart, (NSInteger)h - (NSInteger)ceil(35 * scale));
    const size_t stride = (w * 4 + 63) & ~63UL;
    const NSInteger moving = (bodyEnd - bodyStart + band - 1) / band + 1;
    // Keep the toolbar and status bar fixed while rotating document tiles.
    const size_t count = moving + 2;
    beginTextFrame();
    NSMutableArray *pieces = [NSMutableArray arrayWithCapacity:lastPieces.count];
    List scene = {pieces, focused, lastPieces};
    // Record once on the next display pass. If the caret made us scroll,
    // re-record with the final coordinates before publishing the frame.
    if (wn_frame(editor, &scene, record, self.bounds.size.width, self.bounds.size.height, mouse.x,
                 mouse.y, PREPARE, 0)) {
        [pieces removeAllObjects];
        wn_frame(editor, &scene, record, self.bounds.size.width, self.bounds.size.height, mouse.x,
                 mouse.y, PAINT, 0);
    }

    lastDraw = now();
    // Publish only four diagnostic changes per second at most. Input and
    // document painting retain their native cadence.
    if (!meterBytes || lastDraw >= nextMeter) {
        nextMeter = lastDraw + 250;
        memory(&reportedMemory, &reportedPeak);
        NSString *status =
            [NSString stringWithFormat:@"编辑绘制  %.2f ms      内存  %.1f MB    峰值  %.1f MB",
                                       lastMs, reportedMemory, reportedPeak];
        meterBytes = [status dataUsingEncoding:NSUTF8StringEncoding];
        meterWidth = [status sizeWithAttributes:@{NSFontAttributeName : font(12, 0)}].width;
    }
    CGFloat size = meterWidth;
    NSData *bytes = meterBytes;
    Draw footer = {.op = 2,
                   .x = self.bounds.size.width - size - 20,
                   .y = self.bounds.size.height - 27,
                   .w = size + 6,
                   .h = 18,
                   .size = 12,
                   .color = 0x167564,
                   .text = bytes.bytes,
                   .len = bytes.length,
                   .anchor = -1,
                   .head = -1};
    record(&scene, &footer);
    finishTextFrame();
    // Anchor row boundaries to the document rather than the screen. Moving
    // by a whole point preserves raster rounding. Fractional motion always
    // repaints unless the complete command list is unchanged.
    CGFloat offset = wn_origin(editor);
    NSInteger phase = (NSInteger)floor(offset * scale) % (NSInteger)band;
    CGFloat delta = offset - previousOffset;
    NSInteger dy = llround(delta * scale);
    NSInteger rotation = (dy + priorPhase - phase) / (NSInteger)band;
    BOOL integral = delta == round(delta) && dy == delta * scale;
    NSMutableArray *bins = [NSMutableArray arrayWithCapacity:count];
    for (size_t i = 0; i < count; i++)
        [bins addObject:[NSMutableArray array]];
    Draw thumb = {0};
    BOOL document = NO;
    for (Piece *p in pieces) {
        Draw d = p->cmd;
        if (d.op == 8) {
            thumb = d;
            continue;
        }
        BOOL clip = d.op == 4 || d.op == 5;
        if (d.op == 4)
            document = YES;
        CGFloat margin = d.op == 2 ? 5. : 0.;
        CGFloat y0 = (d.y - margin) * scale, y1 = (d.y + MAX(d.height, d.h) + margin) * scale;
        if (!document) {
            if (y0 < bodyStart)
                [bins[0] addObject:p];
            if (y1 > bodyEnd)
                [bins[1] addObject:p];
        }
        if (clip || (y0 < bodyEnd && y1 > bodyStart)) {
            NSInteger first = clip ? 0 : MAX(0., floor((y0 - bodyStart + phase) / band));
            NSInteger end =
                clip ? moving : MIN(moving, MAX(0., ceil((y1 - bodyStart + phase) / band)));
            for (NSInteger i = first; i < end; i++)
                [bins[i + 2] addObject:p];
        }
        if (d.op == 5)
            document = NO;
    }
    if (!displaySpace)
        displaySpace = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGColorSpaceRef space = displaySpace;
    CGBitmapInfo fmt = kCGBitmapByteOrder32Little | kCGImageAlphaNoneSkipFirst;
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    if (!tiles) {
        tiles = [NSMutableArray array];
        self.layer.backgroundColor = rgb(0xffffff).CGColor;
    }
    BOOL changed = lastWidth != w || lastHeight != h || lastScale != scale;
    if (changed || !scratch) {
        if (stripeContext) {
            CGContextRelease(stripeContext);
            stripeContext = NULL;
        }
        scratch = [NSMutableData dataWithLength:stride * (band + guard * 2)];
        lastWidth = w;
        lastHeight = h;
        lastScale = scale;
    }
    while (tiles.count > count) {
        [tiles.lastObject removeFromSuperlayer];
        [tiles removeLastObject];
    }
    if (changed || !integral || labs(rotation) >= moving)
        rotation = 0;
    if (rotation) {
        NSMutableArray *moved = [NSMutableArray arrayWithCapacity:count];
        for (NSInteger i = 0; i < (NSInteger)count; i++) {
            NSInteger source = i < 2 ? i : 2 + (i - 2 + rotation + moving) % moving;
            [moved addObject:tiles[source]];
        }
        tiles = moved;
    }
    NSUInteger dirty = 0;
    if (!stripeContext)
        stripeContext =
            CGBitmapContextCreate(scratch.mutableBytes, w, band + guard * 2, 8, stride, space, fmt);
    CGContextRef ctx = stripeContext;
    for (size_t i = 0; i < count; i++) {
        NSInteger firstRow = bodyStart + ((NSInteger)i - 2) * (NSInteger)band - phase;
        size_t top = i == 0 ? 0 : i == 1 ? bodyEnd : MAX(firstRow, bodyStart);
        size_t rows = i == 0                      ? (size_t)bodyStart
                      : i == 1                    ? h - bodyEnd
                      : (NSInteger)top >= bodyEnd ? 0
                                                  : MIN(bodyEnd, firstRow + (NSInteger)band) - top;
        if (i == tiles.count) {
            CALayer *layer = [CALayer layer];
            layer.opaque = YES;
            [self.layer addSublayer:layer];
            [tiles addObject:layer];
        }
        CALayer *layer = tiles[i];
        if (!rows) {
            layer.contents = nil;
            continue;
        }
        NSInteger j = i < 2 ? (NSInteger)i : (NSInteger)i + rotation;
        if (!changed && j >= 0 && j < (NSInteger)count) {
            if ((!delta || i < 2) && [bins[i] isEqual:prior[j]])
                continue;
            // An already-rendered full document tile may move across the
            // top or bottom edge. Clip the layer to the remaining rows
            // instead of rasterizing that portion a second time.
            NSInteger oldTop = bodyStart + (j - 2) * (NSInteger)band - priorPhase;
            if (i >= 2 && j >= 2 && integral && delta && oldTop >= bodyStart &&
                oldTop + (NSInteger)band <= bodyEnd && oldTop - firstRow == dy) {
                NSArray *before = prior[j], *after = bins[i];
                BOOL same = before.count == after.count;
                for (NSUInteger k = 0; same && k < after.count; k++)
                    same = [(Piece *)after[k] matches:before[k] shift:delta];
                if (same) {
                    if (rows == band) {
                        CGPoint pt = layer.position;
                        pt.y += self.layer.isGeometryFlipped ? -delta : delta;
                        layer.position = pt;
                    } else if (layer.contents) {
                        int imageHeight =
                            (int)CGImageGetHeight((__bridge CGImageRef)layer.contents);
                        NSInteger t = llround(layer.frame.origin.y * scale);
                        if (!self.layer.isGeometryFlipped)
                            t = (NSInteger)h - t - imageHeight;
                        t -= dy;
                        NSInteger lo = MAX(t, (NSInteger)top),
                                  hi = MIN(t + imageHeight, (NSInteger)(top + rows));
                        if (hi <= lo) {
                            layer.contents = nil;
                        } else {
                            CGRect r = layer.frame;
                            layer.contentsRect = CGRectMake(0, (lo - t) / (double)imageHeight, 1,
                                                            (hi - lo) / (double)imageHeight);
                            r.origin.y =
                                (self.layer.isGeometryFlipped ? lo : (NSInteger)h - hi) / scale;
                            r.size.height = (hi - lo) / scale;
                            layer.frame = r;
                        }
                    }
                    continue;
                }
            }
        }
        if (![bins[i] count]) {
            layer.contents = nil;
            continue;
        }
        dirty++;
        if (layer.contentsRect.size.height != 1.)
            layer.contentsRect = CGRectMake(0, 0, 1, 1);
        layer.contentsScale = scale;

        uint8_t *bitmap = scratch.mutableBytes;
        memset(bitmap, 255, scratch.length);
        // Render a small overlap so paths crossing two tiles keep the same antialiasing.
        replay(ctx, bins[i], scale, top, band + guard);
        size_t left = w, right = 0, y0 = rows, y1 = 0;
        for (size_t j = 0; j < rows; j++) {
            const uint32_t *p =
                (const uint32_t *)(bitmap + (guard + j) * stride);
            size_t x = 0;
            static const uint8_t white[64] = {[0 ... 63] = 255};
            while (x + 16 <= w && !memcmp(p + x, white, 64))
                x += 16;
            while (x < w && (p[x] & 0xffffff) == 0xffffff)
                x++;
            if (x == w)
                continue;
            y0 = MIN(y0, j);
            y1 = j + 1;
            left = MIN(x, left);
            x = w;
            while (x >= right + 16 && !memcmp(p + x - 16, white, 64))
                x -= 16;
            while (x > right && (p[x - 1] & 0xffffff) == 0xffffff)
                x--;
            right = MAX(x, right);
        }
        if (left >= right) {
            layer.contents = nil;
            continue;
        }
        size_t row = (right - left) * 4;
        CGFloat origin = self.layer.isGeometryFlipped ? top + y0 : h - top - y1;
        layer.frame =
            CGRectMake(left / scale, origin / scale, (right - left) / scale, (y1 - y0) / scale);
        const uint8_t *src = bitmap;
        size_t n = row * (y1 - y0);
        void *address = n >= 16384 ? acquireMap(n) : MAP_FAILED;
        NSMutableData *heap = address == MAP_FAILED ? [NSMutableData dataWithLength:n] : nil;
        uint8_t *dst = heap ? heap.mutableBytes : address;
        for (size_t j = y0; j < y1; j++)
            memcpy(dst + row * (j - y0), src + (guard + j) * stride + left * 4, row);
        CGDataProviderRef data = heap ? CGDataProviderCreateWithCFData((__bridge CFDataRef)heap)
                                      : CGDataProviderCreateWithData(NULL, address, n, releaseMap);
        if (!data) {
            if (!heap)
                releaseMap(NULL, address, n);
            continue;
        }
        CGImageRef img = CGImageCreate(right - left, y1 - y0, 8, 32, row, space, fmt, data, NULL,
                                       false, kCGRenderingIntentDefault);
        layer.contents = (__bridge id)img;
        CGImageRelease(img);
        CGDataProviderRelease(data);
    }
    // Render this tiny image once per size/scale. Its rounded corners
    // are flattened against the same white backing as the document.
    if (!indicator) {
        indicator = [CALayer layer];
        indicator.zPosition = 1;
        indicator.opaque = YES;
        [self.layer addSublayer:indicator];
    }
    CGSize sz = CGSizeMake(round(thumb.w * scale), round(thumb.h * scale));
    if (changed || !CGSizeEqualToSize(indicatorSize, sz)) {
        CGContextRef small = CGBitmapContextCreate(NULL, sz.width, sz.height, 8, 0, space, fmt);
        if (small) {
            CGContextScaleCTM(small, scale, scale);
            fill(small, CGRectMake(0, 0, thumb.w, thumb.h), 0xffffff, 0);
            CGContextTranslateCTM(small, 0, thumb.h);
            CGContextScaleCTM(small, 1, -1);
            fill(small, CGRectMake(0, 0, thumb.w, thumb.h), thumb.color, thumb.size);
            CGImageRef img = CGBitmapContextCreateImage(small);
            indicator.contentsScale = scale;
            indicator.contents = (__bridge id)img;
            indicatorSize = sz;
            CGImageRelease(img);
            CGContextRelease(small);
        }
    }
    indicator.frame =
        CGRectMake(thumb.x, self.layer.isGeometryFlipped ? thumb.y : h / scale - thumb.y - thumb.h,
                   thumb.w, thumb.h);
    prior = bins;
    lastPieces = pieces;
    previousOffset = offset;
    priorPhase = phase;
    [CATransaction commit];
    if (pending) {
        lastMs = now() - pending;
        pending = 0;
        reportedMemory = -1; // Show the last completed edit on the next idle refresh.
    }
    if (getenv("WN_STEPS") || getenv("WN_SHOT") || getenv("WN_VERIFY")) {
        NSMutableData *actual = [NSMutableData dataWithLength:stride * h];
        memset(actual.mutableBytes, 255, actual.length);
        for (CALayer *layer in [tiles arrayByAddingObject:indicator]) {
            CGImageRef image = (__bridge CGImageRef)layer.contents;
            if (!image)
                continue;
            NSData *raw = CFBridgingRelease(CGDataProviderCopyData(CGImageGetDataProvider(image)));
            size_t row = CGImageGetBytesPerRow(image), x = llround(layer.frame.origin.x * scale);
            size_t y = llround(layer.frame.origin.y * scale),
                   rows = llround(layer.frame.size.height * scale);
            size_t startRow = llround(layer.contentsRect.origin.y * CGImageGetHeight(image));
            if (!self.layer.isGeometryFlipped)
                y = h - y - rows;
            if (!raw || raw.length != row * CGImageGetHeight(image) ||
                startRow + rows > CGImageGetHeight(image) || y + rows > h ||
                x + CGImageGetWidth(image) > w)
                abort();
            for (size_t j = 0; j < rows; j++)
                memcpy((uint8_t *)actual.mutableBytes + (y + j) * stride + x * 4,
                       (const uint8_t *)raw.bytes + (startRow + j) * row,
                       CGImageGetWidth(image) * 4);
        }
        NSMutableData *expected = [NSMutableData dataWithLength:stride * h];
        memset(expected.mutableBytes, 255, stride * h);
        CGContextRef check =
            CGBitmapContextCreate(expected.mutableBytes, w, h, 8, stride, space, fmt);
        replay(check, pieces, scale, 0, h);
        CGContextRelease(check);
        if (![expected isEqualToData:actual]) {
            for (size_t j = 0; j < stride * h; j++) {
                if (((uint8_t *)expected.bytes)[j] != ((uint8_t *)actual.bytes)[j]) {
                    fprintf(stderr, "pixel mismatch %zu %zu c%zu=%d wanted %d\n", j % stride / 4,
                            j / stride, j % 4, ((uint8_t *)actual.bytes)[j],
                            ((uint8_t *)expected.bytes)[j]);
                    break;
                }
            }
            abort();
        }
        printf("VERIFIED,%lu,%zu\n", (unsigned long)dirty, count);
        if (getenv("WN_SHOT") || getenv("WN_STEPS")) {
            CGDataProviderRef dp = CGDataProviderCreateWithCFData((__bridge CFDataRef)actual);
            CGImageRef im = CGImageCreate(w, h, 8, 32, stride, space, fmt, dp, NULL, false,
                                          kCGRenderingIntentDefault);
            shot = [[NSBitmapImageRep alloc] initWithCGImage:im];
            CGImageRelease(im);
            CGDataProviderRelease(dp);
        }
    }
}
- (void)refresh {
    [self invalidate];
}
- (void)point:(NSEvent *)ev event:(int)event {
    mouse = [self convertPoint:ev.locationInWindow fromView:nil];
    [self send:event shift:(ev.modifierFlags & NSEventModifierFlagShift) != 0];
    [self refresh];
}
- (void)mouseDown:(NSEvent *)ev {
    [self.window makeFirstResponder:self];
    [self unmarkText];
    if (ev.clickCount == 2 || (ev.modifierFlags & NSEventModifierFlagCommand)) {
        [self point:ev event:5];
        size_t n;
        const uint8_t *p = wn_link(editor, &n);
        if (n) {
            NSString *s = [[NSString alloc] initWithBytes:p length:n encoding:NSUTF8StringEncoding];
            NSURL *url = [NSURL URLWithString:s];
            if (url && url.host.length)
                [NSWorkspace.sharedWorkspace openURL:url];
            return;
        }
    }
    [self point:ev event:CLICK];
    if (ev.clickCount == 2 || ev.clickCount == 3)
        [self key:(ev.clickCount == 2 ? 34 : 35) shift:NO];
}
- (void)mouseDragged:(NSEvent *)ev {
    NSPoint p = [self convertPoint:ev.locationInWindow fromView:nil];
    if (p.y < 54 || p.y > self.bounds.size.height - 40)
        wn_scroll(editor, p.y < 54 ? -32 : 32);
    [self point:ev event:DRAG];
}
- (void)mouseUp:(NSEvent *)ev {
    [self point:ev event:RELEASE];
}
- (void)mouseMoved:(NSEvent *)ev {
    NSPoint old = mouse;
    mouse = [self convertPoint:ev.locationInWindow fromView:nil];

    if (!NSEqualPoints(old, mouse))
        [self invalidate];
}
- (void)mouseExited:(NSEvent *)ev {
    mouse = NSMakePoint(-1, -1);
    [self invalidate];
}
- (void)scrollWheel:(NSEvent *)ev {
    wn_scroll(editor, -ev.scrollingDeltaY * (ev.hasPreciseScrollingDeltas ? 1 : 25));
    [self invalidate];
}
- (NSString *)text:(BOOL)selected {
    size_t n;
    const uint8_t *p = wn_text(editor, &n, selected);
    NSString *value = [[NSString alloc] initWithBytes:p length:n encoding:NSUTF8StringEncoding];
    wn_release_text(editor);
    return value;
}
- (void)key:(int)k shift:(BOOL)shift {
    pending = now();
    wn_key(editor, k, shift);
    [self refresh];
}
- (BOOL)attach:(NSPasteboard *)pb {
    NSURL *url =
        [[pb readObjectsForClasses:@[ NSURL.class ]
                           options:@{NSPasteboardURLReadingFileURLsOnlyKey : @YES}] firstObject];
    NSData *data =
        url ? [NSData dataWithContentsOfURL:url options:NSDataReadingMappedIfSafe error:nil]
            : ([pb dataForType:NSPasteboardTypePNG] ?: [pb dataForType:NSPasteboardTypeTIFF]);
    if (!data || !wn_attach(editor, data.bytes, data.length))
        return NO;
    [self refresh];
    return YES;
}
- (NSDragOperation)draggingEntered:(id<NSDraggingInfo>)info {
    return NSDragOperationCopy;
}
- (BOOL)performDragOperation:(id<NSDraggingInfo>)info {
    mouse = [self convertPoint:info.draggingLocation fromView:nil];
    if (mouse.y < 50 || mouse.y > self.bounds.size.height - 35)
        return NO;
    [self send:CLICK shift:NO];
    [self send:RELEASE shift:NO];
    return [self attach:info.draggingPasteboard];
}
- (BOOL)copySelection:(NSPasteboard *)pb {
    size_t n = 0;
    const uint8_t *p = wn_rich(editor, &n);
    if (!n)
        return NO;
    NSData *fragment = [NSData dataWithBytes:p length:n];
    wn_release_text(editor);
    p = wn_rtf(editor, &n);
    NSData *rtf = [NSData dataWithBytes:p length:n];
    wn_release_text(editor);
    p = wn_html(editor, &n);
    NSData *html = [NSData dataWithBytes:p length:n];
    wn_release_text(editor);
    NSString *plain = [self text:YES];
    [pb clearContents];
    BOOL success = [pb setData:fragment forType:@"local.witchcat.fragment.v1"];
    [pb setData:rtf forType:NSPasteboardTypeRTF];
    if (html.length)
        [pb setData:html forType:NSPasteboardTypeHTML];
    [pb setString:plain forType:NSPasteboardTypeString];
    return success;
}
- (BOOL)pasteRTF:(NSData *)data {
    NSAttributedString *s = [[NSAttributedString alloc] initWithRTF:data documentAttributes:nil];
    if (!s.length)
        return NO;
    NSMutableArray *runs = [NSMutableArray array], *links = [NSMutableArray array];
    [s enumerateAttributesInRange:NSMakeRange(0, s.length)
                          options:0
                       usingBlock:^(NSDictionary *attrs, NSRange r, BOOL *stop) {
                         NSFont *f = attrs[NSFontAttributeName];
                         NSUInteger traits =
                             f ? [NSFontManager.sharedFontManager traitsOfFont:f] : 0;
                         unsigned bits =
                             (traits & NSBoldFontMask ? 1 : 0) |
                             (traits & NSItalicFontMask ? 2 : 0) |
                             (traits & NSFixedPitchFontMask ? 4 : 0) |
                             (attrs[NSBackgroundColorAttributeName] ? 8 : 0) |
                             ([attrs[NSStrikethroughStyleAttributeName] intValue] ? 16 : 0) |
                             ([attrs[NSUnderlineStyleAttributeName] intValue] ? 32 : 0);
                         if (bits)
                             [runs addObject:@{
                                 @"a" : @(r.location),
                                 @"b" : @(NSMaxRange(r)),
                                 @"flags" : @(bits),
                                 @"color" : @0
                             }];
                         NSString *url = [attrs[NSLinkAttributeName] description];
                         if ([url hasPrefix:@"https://"] || [url hasPrefix:@"http://"])
                             [links addObject:@{
                                 @"a" : @(r.location),
                                 @"b" : @(NSMaxRange(r)),
                                 @"target" : url,
                                 @"mention" : @NO
                             }];
                       }];
    NSDictionary *cell =
        @{@"s" : s.string, @"runs" : runs, @"annotations" : links, @"checked" : @NO, @"depth" : @0};
    NSDictionary *block = @{@"kind" : @"P", @"open" : @NO, @"cells" : @[ cell ]};
    NSData *json = [NSJSONSerialization
        dataWithJSONObject:@{@"version" : @1, @"inline" : @YES, @"blocks" : @[ block ]}
                   options:0
                     error:nil];
    if (!json || !wn_paste(editor, json.bytes, json.length, 1))
        return NO;
    [self refresh];
    return YES;
}
- (BOOL)performKeyEquivalent:(NSEvent *)e {
    if (!(e.modifierFlags & NSEventModifierFlagCommand))
        return [super performKeyEquivalent:e];
    if (e.keyCode == 36) {
        [self key:(e.modifierFlags & NSEventModifierFlagShift) ? 36 : 30 shift:NO];
        return YES;
    }
    NSString *key = e.charactersIgnoringModifiers.lowercaseString;
    if ([key isEqual:@"q"]) {
        [NSApp terminate:nil];
        return YES;
    }
    if ([key isEqual:@"w"]) {
        [self.window performClose:nil];
        return YES;
    }
    NSPasteboard *pb = NSPasteboard.generalPasteboard;
    if ([key isEqual:@"v"]) {
        NSData *custom = [pb dataForType:@"local.witchcat.fragment.v1"];
        if (custom && wn_paste(editor, custom.bytes, custom.length, 1)) {
            [self refresh];
            return YES;
        }
        if ([self attach:pb])
            return YES;
        NSData *html = [pb dataForType:NSPasteboardTypeHTML];
        if (html.length && wn_paste(editor, html.bytes, html.length, 2)) {
            [self refresh];
            return YES;
        }
        NSData *rtf = [pb dataForType:NSPasteboardTypeRTF];
        if (rtf && [self pasteRTF:rtf])
            return YES;
        NSData *text =
            [[pb stringForType:NSPasteboardTypeString] dataUsingEncoding:NSUTF8StringEncoding];
        if (text && wn_paste(editor, text.bytes, text.length, 0))
            [self refresh];
        return YES;
    }
    if ([key isEqual:@"c"] || [key isEqual:@"x"]) {
        if ([self copySelection:pb] && [key isEqual:@"x"])
            [self key:BACKSPACE shift:NO];
        return YES;
    }
    NSNumber *a = @{
        @"a" : @(SELECTALL),
        @"[" : @31,
        @"]" : @32,
        @"k" : @27,
        @"=" : @28,
        @"+" : @28,
        @"-" : @29,
        @"m" : @26,
        @"b" : @(BOLD),
        @"i" : @(ITALIC),
        @"u" : @19,
        @"s" : @20,
        @"e" : @21,
        @"z" : @(e.modifierFlags & NSEventModifierFlagShift ? REDO_KEY : UNDO_KEY),
        @"h" : @(HIGHLIGHT)
    }[key];
    if (a) {
        [self key:a.intValue shift:NO];
        return YES;
    }
    return [super performKeyEquivalent:e];
}
- (void)keyDown:(NSEvent *)e {
    if (e.keyCode == 36 && (e.modifierFlags & NSEventModifierFlagShift) && !self.hasMarkedText) {
        [self key:33 shift:NO];
        return;
    }
    [self interpretKeyEvents:@[ e ]];
}
- (void)doCommandBySelector:(SEL)selector {
    NSString *cmd = NSStringFromSelector(selector);
    BOOL shift = [cmd containsString:@"AndModifySelection"];
    cmd = [cmd stringByReplacingOccurrencesOfString:@"AndModifySelection" withString:@""];
    NSNumber *n = @{
        @"moveLeft:" : @1,
        @"moveRight:" : @2,
        @"moveUp:" : @3,
        @"moveDown:" : @4,
        @"moveToBeginningOfLine:" : @5,
        @"moveToEndOfLine:" : @6,
        @"insertNewline:" : @7,
        @"deleteBackward:" : @8,
        @"deleteForward:" : @9,
        @"cancelOperation:" : @16,
        @"insertTab:" : @17,
        @"insertBacktab:" : @17
    }[cmd];
    if (n)
        [self key:n.intValue shift:shift || [cmd isEqual:@"insertBacktab:"]];
    else
        [super doCommandBySelector:selector];
}
- (void)input:(id)value mark:(BOOL)mark range:(NSRange)r cursor:(int)caret {
    NSString *s = [value isKindOfClass:NSAttributedString.class] ? [value string] : value;
    NSData *bytes = [s dataUsingEncoding:NSUTF8StringEncoding];
    pending = now();
    wn_input(editor, bytes.bytes, bytes.length, mark,
             r.location == NSNotFound ? -1 : (int)r.location, (int)r.length, caret);
    [self refresh];
}
- (void)insertText:(id)s replacementRange:(NSRange)r {
    [self input:s mark:NO range:r cursor:0];
}
- (void)setMarkedText:(id)s selectedRange:(NSRange)sel replacementRange:(NSRange)r {
    [self input:s mark:YES range:r cursor:(int)NSMaxRange(sel)];
}
- (void)unmarkText {
    if (self.hasMarkedText)
        [self key:UNMARK shift:NO];
}
- (BOOL)hasMarkedText {
    return wn_info(editor).marked >= 0;
}
- (NSRange)markedRange {
    Info i = wn_info(editor);
    return i.marked < 0 ? NSMakeRange(NSNotFound, 0) : NSMakeRange(i.marked, i.marklen);
}
- (NSRange)selectedRange {
    Info i = wn_info(editor);
    return NSMakeRange(MIN(i.anchor, i.head), abs(i.head - i.anchor));
}
- (NSArray *)validAttributesForMarkedText {
    return @[];
}
- (NSAttributedString *)attributedSubstringForProposedRange:(NSRange)r
                                                actualRange:(NSRangePointer)actual {
    NSString *s = [self text:NO];
    if (r.location > s.length)
        return nil;
    r.length = MIN(r.length, s.length - r.location);
    if (actual)
        *actual = r;
    return [[NSAttributedString alloc] initWithString:[s substringWithRange:r]];
}
- (NSUInteger)characterIndexForPoint:(NSPoint)p {
    return wn_info(editor).head;
}
- (NSRect)firstRectForCharacterRange:(NSRange)r actualRange:(NSRangePointer)a {
    if (invalid)
        [self send:PREPARE shift:NO];
    Info i = wn_info(editor);
    if (a)
        *a = NSMakeRange(i.head, 0);
    return [self.window convertRectToScreen:[self convertRect:NSMakeRect(i.x, i.y, 2, MAX(18, i.h))
                                                       toView:nil]];
}
@end
static double startTime;
static void sample(const char *tag) {
    double cur, peak;
    memory(&cur, &peak);
    printf("STAT,%s,%.3f,%.3f,%.4f,%.4f\n", tag, now() - startTime,
           clock_gettime_nsec_np(CLOCK_PROCESS_CPUTIME_ID) / 1e6, cur, peak);
    fflush(stdout);
}
static void after(double delay, void (^task)(void)) {
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(MAX(0, delay) * 1e6)),
                   dispatch_get_main_queue(), task);
}
static void snapshot(Paper *view) {
    NSBitmapImageRep *im = view->shot;
    [[im representationUsingType:NSBitmapImageFileTypePNG
                      properties:@{}] writeToFile:[NSString stringWithUTF8String:getenv("WN_SHOT")]
                                       atomically:YES];
}
static void probe(Paper *view, int scenario, int k) {
    static const int targets[][5] = {
        {1, 5000, 10000, 1000, 1}, {11, 5000, 10000, 1000, 11}, {11, 5009, 9969, 1009, 11}};
    @autoreleasepool {
        if (k == 0)
            sample("idle");
        if (k < 150 && k % 30 == 0) {
            wn_jump(view->editor, targets[scenario][k / 30]);
            [view refresh];
            [view displayIfNeeded];
            if (wn_info(view->editor).h <= 0) {
                fprintf(stderr, "target not drawn %d\n", k);
                exit(2);
            }
        }
        if (k == 150)
            sample("edited");
        if (k == 230) {
            sample("scrolled");
            if (!wn_check(view->editor, scenario)) {
                fprintf(stderr, "document mismatch\n");
                exit(3);
            }
            sample("verified");
            puts("OK");
            [NSApp terminate:nil];
            return;
        }
        unsigned frames = view->frames;
        double before = now();
        if (k < 150)
            [view insertText:@"测" replacementRange:NSMakeRange(NSNotFound, 0)];
        else {
            wn_scroll(view->editor, 208.);
            [view invalidate];
        }
        double handled = now() - before;
        [view displayIfNeeded];
        double drawn = now() - before;
        if (frames == view->frames) {
            fprintf(stderr, "missing draw %d\n", k);
            exit(4);
        }
        printf("%s,%d,%.4f,%.4f\n", k < 150 ? "EDIT" : "SCROLL", k, handled, drawn);
        if (k == 29)
            sample("first30");
        after(10. - drawn, ^{
          probe(view, scenario, k + 1);
        });
    }
}
static void require(BOOL pass, const char *name) {
    if (!pass) {
        fprintf(stderr, "FAIL %s\n", name);
        exit(1);
    }
    printf("PASS %s\n", name);
}
static void captureStep(Paper *view, NSString *key) {
    [view refresh];
    [view displayIfNeeded];
    if (getenv("WN_STEPS")) {
        NSString *dir = [NSString stringWithUTF8String:getenv("WN_STEPS")];
        [[view->shot representationUsingType:NSBitmapImageFileTypePNG properties:@{}]
            writeToFile:[dir stringByAppendingPathComponent:[key stringByAppendingString:@".png"]]
             atomically:YES];
    }
}
static void smoke(Paper *v) {
    NSRange automatic = NSMakeRange(NSNotFound, 0);
    [v setMarkedText:@"zhong" selectedRange:NSMakeRange(5, 0) replacementRange:automatic];
    require(v.hasMarkedText && v.markedRange.length == 5, "preedit");
    [v insertText:@"中🦀" replacementRange:automatic];
    [v displayIfNeeded];
    require(!v.hasMarkedText && [v text:NO].length > 3 && v.selectedRange.location == 3, "commit");
    [v key:UNDO_KEY shift:NO];
    require([[v text:NO] isEqual:@"写作体验研究计划"], "undo");
    v->mouse = NSMakePoint(164, 102);
    [v send:CLICK shift:NO];
    v->mouse = NSMakePoint(244, 102);
    [v send:DRAG shift:NO];
    [v send:RELEASE shift:NO];
    require([v text:YES].length > 0, "Core Text selection");
    captureStep(v, @"format");
    NSPasteboard *isolated = [NSPasteboard pasteboardWithUniqueName];
    require([v copySelection:isolated] && [isolated dataForType:NSPasteboardTypeRTF].length > 0,
            "rich clipboard write");
    NSString *selected = [v text:YES];
    NSData *payload = [isolated dataForType:@"local.witchcat.fragment.v1"];
    require(wn_paste(v->editor, payload.bytes, payload.length, 1) &&
                [[v text:NO] hasPrefix:selected],
            "rich clipboard read");
    [v key:UNDO_KEY shift:NO];
    require([v pasteRTF:[isolated dataForType:NSPasteboardTypeRTF]], "external RTF");
    [v key:UNDO_KEY shift:NO];
    [isolated releaseGlobally];
    [v key:BOLD shift:NO];
    [v key:UNDO_KEY shift:NO];
    v->mouse = NSMakePoint(200, 600);
    [v send:CLICK shift:NO];
    [v send:RELEASE shift:NO];
    require(wn_info(v->editor).active == 8, "table hit");
    [v key:TAB_KEY shift:NO];
    require([[v text:NO] isEqual:@"时长"], "next cell");
    v->mouse = NSMakePoint(995, 28);
    [v send:CLICK shift:NO];
    [v refresh];
    [v displayIfNeeded];
    require(wn_info(v->editor).active == 10000 && wn_info(v->editor).h > 0, "jump to end");
    wn_jump(v->editor, 5);
    [v refresh];
    [v insertText:@"/" replacementRange:automatic];
    captureStep(v, @"slash");
    [v key:UP shift:NO];
    [v key:RETURN_KEY shift:NO];
    [v key:TAB_KEY shift:NO];
    [v insertText:@"表格" replacementRange:automatic];
    require([[v text:NO] isEqual:@"表格"], "slash");
    [v key:UNDO_KEY shift:NO];
    [v key:UNDO_KEY shift:NO];
    wn_jump(v->editor, 1);
    [v refresh];
    [v displayIfNeeded];
    v->mouse = NSMakePoint(163, 103);
    [v send:CLICK shift:NO];
    v->mouse = NSMakePoint(275, 151);
    [v send:DRAG shift:NO];
    [v send:RELEASE shift:NO];
    require([[v text:YES] containsString:@"研究计划\n这"], "drag across blocks");
    [v key:19 shift:NO];
    [v displayIfNeeded];
    [v key:UNDO_KEY shift:NO];
    [v key:SELECTALL shift:NO];
    require([[v text:YES] containsString:@"文档中点"], "select across viewport");
    wn_jump(v->editor, 5);
    [v refresh];
    [v displayIfNeeded];
    [v insertText:@"/" replacementRange:automatic];
    [v insertText:@"table" replacementRange:automatic];
    [v key:RETURN_KEY shift:NO];
    [v key:24 shift:NO];
    [v key:22 shift:NO];
    [v displayIfNeeded];
    [v key:TAB_KEY shift:NO];
    [v insertText:@"B" replacementRange:automatic];
    require([[v text:NO] isEqual:@"B"], "grid commands");
    [v key:UNDO_KEY shift:NO];
    wn_jump(v->editor, 8);
    [v refresh];
    [v displayIfNeeded];
    v->mouse = NSMakePoint(314, 120);
    [v send:CLICK shift:NO];
    v->mouse = NSMakePoint(354, 120);
    [v send:DRAG shift:NO];
    [v send:RELEASE shift:NO];
    [v refresh];
    [v displayIfNeeded];
    v->mouse = NSMakePoint(342, 122);
    [v send:CLICK shift:NO];
    [v send:RELEASE shift:NO];
    require([[v text:NO] isEqual:@"阶段"], "resize column");
    [v key:UNDO_KEY shift:NO];
    wn_jump(v->editor, 11);
    [v refresh];
    [v displayIfNeeded];
    [v setMarkedText:@"zhong" selectedRange:NSMakeRange(5, 0) replacementRange:automatic];
    [v displayIfNeeded];
    [v insertText:@"中文🦀" replacementRange:automatic];
    [v displayIfNeeded];
    require([[v text:NO] hasPrefix:@"中文🦀fn"], "code IME");
    [v key:UNDO_KEY shift:NO];
    [v displayIfNeeded];
    require([[v text:NO] hasPrefix:@"fn"], "code undo");
    wn_free(v->editor);
    v->editor = wn_new();
    wn_jump(v->editor, 1);
    captureStep(v, @"start");
    v->mouse = NSMakePoint(201, 601);
    [v send:CLICK shift:NO];
    v->mouse = NSMakePoint(385, 635);
    [v send:DRAG shift:NO];
    [v send:RELEASE shift:NO];
    captureStep(v, @"rectangle");
    require([[v text:YES] containsString:@"阶段\t时长"], "cell rectangle");
    [v key:26 shift:NO];
    captureStep(v, @"merge");
    require([[v text:NO] containsString:@"准备"], "merge");
    [v key:26 shift:NO];
    [v key:TAB_KEY shift:NO];
    require([v text:NO].length == 0, "split");
    [v key:UNDO_KEY shift:NO];
    [v key:UNDO_KEY shift:NO];
    wn_jump(v->editor, 5);
    [v insertText:@"/" replacementRange:automatic];
    [v insertText:@"math" replacementRange:automatic];
    [v key:RETURN_KEY shift:NO];
    [v insertText:@"\\frac{1}{2} + x^{2}" replacementRange:NSMakeRange(0, 5)];
    captureStep(v, @"formula");
    require([[v text:NO] containsString:@"frac"], "formula source");
    wn_jump(v->editor, 1);
    captureStep(v, @"rendered-formula");
    v->mouse = NSMakePoint(95, 102);
    [v send:CLICK shift:NO];
    v->mouse = NSMakePoint(275, 150);
    [v send:DRAG shift:NO];
    [v send:RELEASE shift:NO];
    captureStep(v, @"box");
    require([[v text:YES] containsString:@"研究计划\n这"], "block range");
    [v key:BACKSPACE shift:NO];
    require(wn_info(v->editor).total == 9998, "block removal");
    [v key:UNDO_KEY shift:NO];
    require(wn_info(v->editor).total == 10000, "block restore");
    sample("features");
    wn_free(v->editor);
    v->editor = wn_new();
    wn_jump(v->editor, 5);
    [v insertText:@"线性函数  $$y=2x+1$$  的斜率是 2。  面积  $$S=\\pi r^2$$"
        replacementRange:automatic];
    captureStep(v, @"inline");
    require(v.selectedRange.location > 20 && wn_info(v->editor).h > 0, "inline caret");
    [v key:UNDO_KEY shift:NO];
    require(![v text:NO].length, "inline undo");
    [v key:REDO_KEY shift:NO];
    wn_jump(v->editor, 1);
    captureStep(v, @"inline-flow");
    [v key:30 shift:NO];
    [v insertText:@"子项 · 排期与分工" replacementRange:automatic];
    [v key:30 shift:NO];
    [v insertText:@"/" replacementRange:automatic];
    [v insertText:@"table" replacementRange:automatic];
    [v key:RETURN_KEY shift:NO];
    [v insertText:@"阶段" replacementRange:automatic];
    [v key:TAB_KEY shift:NO];
    [v insertText:@"时长" replacementRange:automatic];
    captureStep(v, @"nested");
    require(wn_info(v->editor).total == 10002 && [[v text:NO] isEqual:@"时长"], "nested table");
    wn_jump(v->editor, 7);
    [v key:6 shift:NO];
    [v key:7 shift:NO];
    [v refresh];
    [v displayIfNeeded];
    NSData *html =
        [@"<h2>素材整理</h2><p><b>提纲</b> · <a "
         @"href='https://example.org/'>资料链接</a></p><ul><li>正文</li><li>复核</li></ul>"
            dataUsingEncoding:NSUTF8StringEncoding];
    require(wn_paste(v->editor, html.bytes, html.length, 2), "HTML import");
    captureStep(v, @"html");
    wn_jump(v->editor, 9);
    [v key:6 shift:NO];
    [v key:5 shift:YES];
    NSPasteboard *testPasteboard = [NSPasteboard pasteboardWithUniqueName];
    require([v copySelection:testPasteboard] && [[testPasteboard stringForType:NSPasteboardTypeHTML]
                                                    containsString:@"<strong>提纲</strong>"],
            "HTML export");
    [testPasteboard releaseGlobally];
    [v key:10 shift:NO];
    require(wn_info(v->editor).total == 10003, "HTML undo");
    sample("expanded");
    wn_free(v->editor);
    v->editor = wn_new();
    wn_jump(v->editor, 8);
    [v key:36 shift:NO];
    require(wn_info(v->editor).total == 1, "open cell editor");
    [v key:6 shift:NO];
    [v key:7 shift:NO];
    [v insertText:@"/" replacementRange:automatic];
    [v insertText:@"todo" replacementRange:automatic];
    [v key:7 shift:NO];
    [v insertText:@"确认输入样式" replacementRange:automatic];
    captureStep(v, @"cell-content");
    require(wn_info(v->editor).total == 2, "nested task");
    [v key:16 shift:NO];
    captureStep(v, @"cell-summary");
    require([[v text:NO] containsString:@"确认输入样式"], "nested task committed");
    [v key:10 shift:NO];
    require(![[v text:NO] containsString:@"确认输入样式"], "cell history");
    v->mouse = NSMakePoint(1034, 62);
    [v send:CLICK shift:NO];
    v->mouse = NSMakePoint(1034, 780);
    [v send:DRAG shift:NO];
    [v send:RELEASE shift:NO];
    captureStep(v, @"scroll-end");
    require(wn_origin(v->editor) > 400000, "scroll thumb end");
    v->mouse = NSMakePoint(1034, 772);
    [v send:CLICK shift:NO];
    v->mouse = NSMakePoint(1034, 50);
    [v send:DRAG shift:NO];
    [v send:RELEASE shift:NO];
    captureStep(v, @"scroll-top");
    require(wn_origin(v->editor) == 0, "scroll thumb top");
    wn_jump(v->editor, 5);
    [v refresh];
    [v displayIfNeeded];
    [v insertText:@"/" replacementRange:automatic];
    [v insertText:@"2col" replacementRange:automatic];
    [v key:RETURN_KEY shift:NO];
    [v key:36 shift:NO];
    [v insertText:@"左栏" replacementRange:automatic];
    [v key:7 shift:NO];
    [v insertText:@"/" replacementRange:automatic];
    [v insertText:@"table" replacementRange:automatic];
    [v key:RETURN_KEY shift:NO];
    [v insertText:@"表格内容" replacementRange:automatic];
    captureStep(v, @"column-editor");
    require(wn_info(v->editor).total == 2 && [[v text:NO] isEqual:@"表格内容"], "table in column");
    [v key:16 shift:NO];
    [v key:TAB_KEY shift:NO];
    [v insertText:@"右栏" replacementRange:automatic];
    captureStep(v, @"columns");
    require([[v text:NO] isEqual:@"右栏"], "column focus");
    [v key:10 shift:NO];
    [v key:10 shift:NO];
    [v key:10 shift:NO];
    require(wn_info(v->editor).total == 10000, "nested undo");
    wn_jump(v->editor, 5);
    [v refresh];
    [v displayIfNeeded];
    NSData *table = [@"<table><tr><th colspan='2'>项目计划</th><td "
                     @"rowspan='2'><h3>进度</h3><p>未完成</p></td></tr><tr><td>准备</td><td>3 "
                     @"分钟</td></tr></table>" dataUsingEncoding:NSUTF8StringEncoding];
    require(wn_paste(v->editor, table.bytes, table.length, 2), "HTML merged table");
    captureStep(v, @"imported");
    [v key:10 shift:NO];
    require(wn_info(v->editor).total == 10000, "HTML table undo");
    sample("complete");
    [NSApp terminate:nil];
}
// A regular resizable NSWindow with a lightweight title view. The content
// still gets the complete 1040 x 817 points used by the original prototype.
@interface NativeWindow : NSWindow
@end
@implementation NativeWindow
- (BOOL)canBecomeKeyWindow {
    return !isProbe();
}
- (BOOL)canBecomeMainWindow {
    return YES;
}
- (void)performClose:(id)sender {
    [self close];
}
- (void)performMiniaturize:(id)sender {
    [self miniaturize:sender];
}
@end
// The title controls use standard NSButton focus and accessibility behavior.
// Their appearance is drawn directly into the existing title surface.
@interface WindowButton : NSButton
@property(nonatomic) NSInteger slot;
@property(nonatomic) BOOL over;
@end
@implementation WindowButton
- (BOOL)wantsUpdateLayer {
    return YES;
}
- (BOOL)acceptsFirstMouse:(NSEvent *)event {
    return YES;
}
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    for (NSTrackingArea *a in self.trackingAreas.copy)
        if (a.owner == self)
            [self removeTrackingArea:a];
    [self addTrackingArea:[[NSTrackingArea alloc]
                              initWithRect:NSZeroRect
                                   options:NSTrackingActiveAlways |
                                           NSTrackingMouseEnteredAndExited | NSTrackingInVisibleRect
                                     owner:self
                                  userInfo:nil]];
}
- (void)mouseEntered:(NSEvent *)e {
    self.over = YES;
    [self setNeedsDisplay:YES];
}
- (void)mouseExited:(NSEvent *)e {
    self.over = NO;
    [self setNeedsDisplay:YES];
}
- (void)updateLayer {
    CGFloat scale = self.window.backingScaleFactor ?: 1.;
    size_t size = ceil(18 * scale);
    CGColorSpaceRef color = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef c = CGBitmapContextCreate(NULL, size, size, 8, 0, color,
                                           kCGBitmapByteOrder32Little | kCGImageAlphaNoneSkipFirst);
    CGColorSpaceRelease(color);
    if (!c)
        return;
    CGContextScaleCTM(c, scale, scale);
    fill(c, CGRectMake(0, 0, 18, 18), 0xffffff, 0);
    unsigned colors[] = {0xff5f57, 0xfebc2e, 0x28c840};
    fill(c, CGRectMake(2.5, 2.5, 13, 13), colors[self.slot], 6.5);
    if (self.over) {
        CGContextSetLineWidth(c, 1.25);
        CGContextSetRGBStrokeColor(c, .15, .15, .15, .75);
        if (self.slot == 0) {
            CGContextMoveToPoint(c, 6, 6);
            CGContextAddLineToPoint(c, 12, 12);
            CGContextMoveToPoint(c, 6, 12);
            CGContextAddLineToPoint(c, 12, 6);
        } else {
            CGContextMoveToPoint(c, 5, 9);
            CGContextAddLineToPoint(c, 13, 9);
            if (self.slot == 2) {
                CGContextMoveToPoint(c, 9, 5);
                CGContextAddLineToPoint(c, 9, 13);
            }
        }
        CGContextStrokePath(c);
    }
    CGImageRef img = CGBitmapContextCreateImage(c);
    self.layer.contentsScale = scale;
    self.layer.contents = (__bridge id)img;
    CGImageRelease(img);
    CGContextRelease(c);
}
@end
@interface TitleView : NSView
@end
@implementation TitleView
- (BOOL)wantsUpdateLayer {
    return YES;
}
- (BOOL)acceptsFirstMouse:(NSEvent *)event {
    return YES;
}
- (void)mouseDown:(NSEvent *)event {
    if (event.clickCount == 2) {
        [self.window zoom:self];
        return;
    }
    [self.window performWindowDragWithEvent:event];
}
- (void)updateLayer {
    CGFloat scale = self.window.backingScaleFactor ?: 1.;
    size_t w = ceil(254 * scale), h = ceil(32 * scale);
    CGColorSpaceRef color = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef c = CGBitmapContextCreate(NULL, w, h, 8, 0, color,
                                           kCGBitmapByteOrder32Little | kCGImageAlphaNoneSkipFirst);
    CGColorSpaceRelease(color);
    if (!c)
        return;
    CGContextScaleCTM(c, scale, scale);
    fill(c, CGRectMake(0, 0, 254, 32), 0xffffff, 0);
    NSAttributedString *a =
        [[NSAttributedString alloc] initWithString:self.window.title ?: @""
                                        attributes:@{
                                            NSFontAttributeName : font(13, 1),
                                            NSForegroundColorAttributeName : rgb(0x545655)
                                        }];
    CTLineRef t = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)a);
    CGContextSetTextPosition(c, 82, 11);
    CTLineDraw(t, c);
    CFRelease(t);
    CGImageRef img = CGBitmapContextCreateImage(c);
    self.layer.contentsScale = scale;
    self.layer.contentsGravity = kCAGravityLeft;
    self.layer.contents = (__bridge id)img;
    CGImageRelease(img);
    CGContextRelease(c);
}
@end
@interface FrameView : NSView
@property(nonatomic, strong) TitleView *strip;
@property(nonatomic, strong) Paper *paper;
@end
@implementation FrameView
- (void)layout {
    [super layout];
    CGFloat w = self.bounds.size.width, h = self.bounds.size.height;
    BOOL full = (self.window.styleMask & NSWindowStyleMaskFullScreen) != 0;
    self.strip.hidden = full;
    self.strip.frame = NSMakeRect(0, h - 32, w, 32);
    self.paper.frame = NSMakeRect(0, 0, w, MAX(0, h - (full ? 0 : 32)));
    self.layer.cornerRadius = full ? 0 : 12;
}
@end

@interface Host : NSObject <NSApplicationDelegate>
@property(strong) NSWindow *window;
@end
@implementation Host
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)app {
    return YES;
}
- (void)applicationDidFinishLaunching:(NSNotification *)note {
    NSRect rect = NSMakeRect(0, 0, 1040, 817);
    NSWindow *window = [[NativeWindow alloc]
        initWithContentRect:NSMakeRect(0, 0, 1040, 849)
                  styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskClosable |
                            NSWindowStyleMaskResizable | NSWindowStyleMaskMiniaturizable
                    backing:NSBackingStoreBuffered
                      defer:NO];
    self.window = window;
    window.releasedWhenClosed = NO;
    [[NSNotificationCenter defaultCenter] addObserverForName:NSWindowDidMiniaturizeNotification
        object:window queue:nil usingBlock:^(NSNotification *note) {
            trimTextCache();
            os_unfair_lock_lock(&freeLock);
            for (unsigned i=1;i<=16;i++) for (unsigned j=0;j<3;j++) {
                if (spare[i][j]) { munmap(spare[i][j], i*16384); spare[i][j]=NULL; }
            }
            freeBytes=0;
            os_unfair_lock_unlock(&freeLock);
        }];
    window.opaque = YES;
    window.animationBehavior = NSWindowAnimationBehaviorNone;
    window.tabbingMode = NSWindowTabbingModeDisallowed;
    window.titlebarAppearsTransparent = YES;
    window.backgroundColor = rgb(0xffffff);
    window.title = @"WitchNotion · WitchUI";
    window.contentMinSize = NSMakeSize(710, 512);
    window.colorSpace = NSColorSpace.sRGBColorSpace;
    Paper *view = [[Paper alloc] initWithFrame:rect];
    window.collectionBehavior = NSWindowCollectionBehaviorFullScreenPrimary;
    FrameView *frame = [[FrameView alloc] initWithFrame:NSMakeRect(0, 0, 1040, 849)];
    frame.wantsLayer = YES;
    frame.layer.masksToBounds = YES;
    frame.layer.backgroundColor = rgb(0xffffff).CGColor;
    window.contentView = frame;
    frame.paper = view;
    [frame addSubview:view];
    TitleView *strip = [[TitleView alloc] initWithFrame:NSMakeRect(0, 817, 1040, 32)];
    frame.strip = strip;
    strip.wantsLayer = YES;
    [frame addSubview:strip];
    strip.layer.backgroundColor = rgb(0xffffff).CGColor;
    SEL commands[] = {@selector(performClose:), @selector(performMiniaturize:),
                      @selector(toggleFullScreen:)};
    NSArray *names = @[ @"关闭", @"最小化", @"全屏" ];
    for (int i = 0; i < 3; i++) {
        WindowButton *b = [[WindowButton alloc] initWithFrame:NSMakeRect(10 + 20 * i, 7, 18, 18)];
        b.slot = i;
        b.title = @"";
        b.bordered = NO;
        b.wantsLayer = YES;
        b.accessibilityLabel = names[i];
        b.target = window;
        b.action = commands[i];
        [strip addSubview:b];
        [b setNeedsDisplay:YES];
    }
    [frame setNeedsLayout:YES];
    [strip setNeedsDisplay:YES];
    [window center];
    if (isProbe()) {
        // Do not take the foreground application's keyboard focus. These
        // windows still paint the caret and present each requested frame.
        [window orderBack:nil];
        [window makeFirstResponder:view];
    } else {
        [window makeKeyAndOrderFront:nil];
        [window makeFirstResponder:view];
        [NSApp activateIgnoringOtherApps:YES];
    }
    if (getenv("WN_PROBE")) {
        // Detect manual interaction without recording any user content.
        [NSEvent
            addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown | NSEventMaskLeftMouseDown |
                                                 NSEventMaskScrollWheel
                                         handler:^NSEvent *(NSEvent *ev) {
                                           fprintf(stderr, "EXTERNAL_EVENT,%ld\n", (long)ev.type);
                                           return ev;
                                         }];
    }
    [view display];
    // Release unused allocator pages once startup temporaries have drained.
    dispatch_async(dispatch_get_main_queue(), ^{ malloc_zone_pressure_relief(NULL,0); });
    // Refresh stale readings after window creation or a burst of edits. During
    // interactive rendering the frame already includes a fresh reading.
    __weak Paper *weakView = view;
    NSTimer *timer = [NSTimer
        scheduledTimerWithTimeInterval:0.8
                               repeats:YES
                                 block:^(NSTimer *timer) {
                                   Paper *p = weakView;
                                   if (!p) {
                                       [timer invalidate];
                                       return;
                                   }
                                   if (!p.window.isVisible || now() - p->lastDraw < 500)
                                       return;
                                   double cur, peak;
                                   memory(&cur, &peak);
                                   if (lround(cur * 10) != lround(p->reportedMemory * 10) ||
                                       lround(peak * 10) != lround(p->reportedPeak * 10))
                                       [p invalidate];
                                 }];
    timer.tolerance = 0.1;
    if (getenv("WN_SMOKE")) {
        after(400, ^{
          smoke(view);
        });
    } else if (getenv("WN_PROBE")) {
        sample("first");
        after(1500, ^{
          probe(view, MAX(0, MIN(2, atoi(getenv("WN_PROBE")))), 0);
        });
    } else if (getenv("WN_SHOT")) {
        after(500, ^{
          if (getenv("WN_JUMP"))
              wn_jump(view->editor, atoi(getenv("WN_JUMP")));
          [view refresh];
          [view display];
          snapshot(view);
          [NSApp terminate:nil];
        });
    }
}
@end
int main(void) {
    @autoreleasepool {
        startTime = now();
        NSApplication *app = NSApplication.sharedApplication;
        [app setActivationPolicy:NSApplicationActivationPolicyRegular];
        Host *host = [Host new];
        app.delegate = host;
        [app run];
        (void)host.window;
    }
    return 0;
}
