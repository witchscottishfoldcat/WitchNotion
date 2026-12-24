// Small C ABI subset of SkiaSharp.NativeAssets.macOS 3.119.1, not a .NET host.
// CPU raster target shares the temporary BGRA plane, with no extra framebuffer.
#include <stdbool.h>
typedef struct {
    void *space;
    int32_t width, height, colorType, alphaType;
} WNImageInfo;
typedef struct {
    uint16_t *glyphs;
    float *positions;
    void *utf8, *clusters;
} WNRun;
extern void *sk_surface_new_raster_direct(const WNImageInfo *, void *, size_t, void *, void *,
                                          void *);
extern void *sk_surface_get_canvas(void *);
extern void sk_surface_unref(void *);
extern void sk_canvas_clip_rect_with_operation(void *, const float *, int, bool);
extern void sk_canvas_draw_text_blob(void *, void *, float, float, void *);
extern void *sk_fontstyle_new(int, int, int);
extern void sk_fontstyle_delete(void *);
extern void *sk_typeface_create_from_name(const char *, void *);
extern void *sk_typeface_get_family_name(void *);
extern const char *sk_string_get_c_str(void *);
extern void sk_string_destructor(void *);
extern void *sk_font_new_with_values(void *, float, float, float);
extern uint16_t sk_font_unichar_to_glyph(void *, int32_t);
extern void sk_font_set_size(void *, float);
extern void sk_font_set_edging(void *, int);
extern void sk_font_set_subpixel(void *, bool);
extern void sk_typeface_unref(void *);
extern void *sk_textblob_builder_new(void);
extern void sk_textblob_builder_alloc_run_pos(void *, void *, int, const void *, WNRun *);
extern void *sk_textblob_builder_make(void *);
extern void sk_textblob_builder_delete(void *);
extern void sk_textblob_unref(void *);
extern void *sk_paint_new(void);
extern void sk_paint_set_color(void *, uint32_t);
extern void sk_paint_set_antialias(void *, bool);
extern size_t sk_graphics_set_font_cache_limit(size_t);
static void *wnSkFont(NSFont *font, CGFloat scale) {
    static void *fonts[2];
    int bold = [font.fontName isEqualToString:@"PingFangSC-Semibold"];
    if (!bold && ![font.fontName isEqualToString:@"PingFangSC-Regular"])
        return NULL;
    if (!fonts[bold]) {
        sk_graphics_set_font_cache_limit(384 * 1024);
        void *style = sk_fontstyle_new(bold ? 600 : 400, 5, 0);
        void *face = sk_typeface_create_from_name("PingFang SC", style);
        sk_fontstyle_delete(style);
        if (!face)
            return NULL;
        void *family = sk_typeface_get_family_name(face);
        if (getenv("WN_RENDER_TRACE"))
            fprintf(stderr, "SKIA face=%s weight=%d\n", sk_string_get_c_str(family),
                    bold ? 600 : 400);
        bool match = strcmp(sk_string_get_c_str(family), "PingFang SC") == 0;
        sk_string_destructor(family);
        if (match) {
            fonts[bold] = sk_font_new_with_values(face, 16, 1, 0);
            sk_font_set_edging(fonts[bold], 1);
            sk_font_set_subpixel(fonts[bold], true);
        }
        sk_typeface_unref(face);
    }
    if (!fonts[bold])
        return NULL;
    // Validate the paired system face once per weight, not for every run.
    static bool checked[2];
    if (!checked[bold]) {
        CGGlyph refGlyph = 0;
        UniChar han = 0x4e2d;
        if (!CTFontGetGlyphsForCharacters((__bridge CTFontRef)font, &han, &refGlyph, 1) ||
            refGlyph != sk_font_unichar_to_glyph(fonts[bold], han))
            return NULL;
        checked[bold] = true;
    }
    sk_font_set_size(fonts[bold], font.pointSize * scale);
    return fonts[bold];
}
// Borrow the plane pixels only until this visual line finishes drawing.
// Adjacent PingFang runs can share one surface, including mixed-weight lines.
typedef struct {
    void *surface;
    void *canvas;
    CGFloat x, y;
} WNLineTarget;
static bool wnSkRun(CTRunRef run, CGContextRef ctx, CGFloat scale, CGFloat adjust,
                    WNLineTarget *target) {
    CFIndex count = CTRunGetGlyphCount(run);
    if (!count || count > 512 || CTRunGetStatus(run) != 0)
        return false;
    NSDictionary *attrs = (__bridge NSDictionary *)CTRunGetAttributes(run);
    NSFont *font = attrs[NSFontAttributeName];
    void *skfont = wnSkFont(font, scale);
    if (!skfont)
        return false;
    if (!target->surface) {
        CGAffineTransform transform = CGContextGetCTM(ctx);
        if (fabs(transform.a - scale) > 0.001 || fabs(transform.d - scale) > 0.001 || transform.b ||
            transform.c)
            return false;
        uint32_t fmt = CGBitmapContextGetBitmapInfo(ctx);
        if ((fmt & kCGBitmapByteOrderMask) != kCGBitmapByteOrder32Little ||
            CGBitmapContextGetBitsPerPixel(ctx) != 32)
            return false;
        void *bytes = CGBitmapContextGetData(ctx);
        if (!bytes)
            return false;
        size_t height = CGBitmapContextGetHeight(ctx);
        WNImageInfo info = {NULL, (int)CGBitmapContextGetWidth(ctx), (int)height, 6, 2};
        CGContextFlush(ctx);
        void *surface = sk_surface_new_raster_direct(
            &info, bytes, CGBitmapContextGetBytesPerRow(ctx), NULL, NULL, NULL);
        if (!surface)
            return false;
        void *canvas = sk_surface_get_canvas(surface);
        CGRect rect = CGContextConvertRectToDeviceSpace(ctx, CGContextGetClipBoundingBox(ctx));
        float clip[] = {CGRectGetMinX(rect), height - CGRectGetMaxY(rect), CGRectGetMaxX(rect),
                        height - CGRectGetMinY(rect)};
        sk_canvas_clip_rect_with_operation(canvas, clip, 1, false);
        target->surface = surface;
        target->canvas = canvas;
        target->x = transform.tx;
        target->y = height - transform.ty;
    } else {
        CGContextFlush(ctx);
    }
    void *builder = sk_textblob_builder_new();
    WNRun buf = {0};
    sk_textblob_builder_alloc_run_pos(builder, skfont, (int)count, NULL, &buf);
    CTRunGetGlyphs(run, CFRangeMake(0, count), buf.glyphs);
    CGPoint scratch[512];
    const CGPoint *points = CTRunGetPositionsPtr(run);
    if (!points) {
        CTRunGetPositions(run, CFRangeMake(0, count), scratch);
        points = scratch;
    }
    for (CFIndex i = 0; i < count; i++) {
        buf.positions[2 * i] = (points[i].x + (i == 0 ? adjust : 0)) * scale;
        buf.positions[2 * i + 1] = -points[i].y * scale;
    }
    void *blob = sk_textblob_builder_make(builder);
    sk_textblob_builder_delete(builder);
    if (!blob) {
        return false;
    }
    static NSColor *sources[16];
    static uint32_t converted[16];
    NSColor *src = attrs[NSForegroundColorAttributeName];
    unsigned index = ((uintptr_t)(__bridge void *)src >> 5) & 15;
    if (!src || src != sources[index]) {
        NSColor *color = [src colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
        converted[index] = 0xff000000u | ((uint32_t)round(color.redComponent * 255) << 16) |
                        ((uint32_t)round(color.greenComponent * 255) << 8) |
                        (uint32_t)round(color.blueComponent * 255);
        sources[index] = src;
    }
    uint32_t argb = converted[index];
    static void *paint;
    if (!paint) {
        paint = sk_paint_new();
        sk_paint_set_antialias(paint, true);
    }
    sk_paint_set_color(paint, argb);
    sk_canvas_draw_text_blob(target->canvas, blob, target->x, target->y, paint);
    sk_textblob_unref(blob);
    return true;
}
