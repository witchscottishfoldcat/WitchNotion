#include "../native.h"
#import <Cocoa/Cocoa.h>
static NSString *const fragment = @"local.witchcat.fragment.v1";
static NSData *packet(Wn *e, const uint8_t *(*get)(Wn *, size_t *)) {
    size_t n = 0;
    const uint8_t *b = get(e, &n);
    return n ? [NSData dataWithBytes:b length:n] : nil;
}
static NSURL *localFile(NSPasteboard *p) {
    return [p readObjectsForClasses:@[ NSURL.class ]
                            options:@{
                                NSPasteboardURLReadingFileURLsOnlyKey : @YES
                            }]
        .firstObject;
}
static BOOL paste(Wn *e, NSPasteboard *p) {
    for (NSString *type in @[ fragment, NSPasteboardTypeHTML, NSPasteboardTypeRTF ]) {
        NSData *d = [p dataForType:type];
        int mode = [type isEqual:fragment] ? 1 : ([type isEqual:NSPasteboardTypeHTML] ? 2 : 3);
        if (d.length && d.length <= 16 * 1024 * 1024 && wn_paste(e, d.bytes, d.length, mode))
            return YES;
    }
    NSURL *url = localFile(p);
    NSNumber *size;
    NSData *img = [p dataForType:NSPasteboardTypePNG] ?: [p dataForType:NSPasteboardTypeTIFF];
    if (!img && url && [url getResourceValue:&size forKey:NSURLFileSizeKey error:nil] &&
        size.unsignedLongLongValue <= 32 * 1024 * 1024)
        img = [NSData dataWithContentsOfURL:url options:NSDataReadingMappedIfSafe error:nil];
    if (img && wn_attach(e, img.bytes, img.length))
        return YES;
    NSData *text =
        [[p stringForType:NSPasteboardTypeString] dataUsingEncoding:NSUTF8StringEncoding];
    return text.length && wn_paste(e, text.bytes, text.length, 0);
}
int wn_local_clip(Wn *e, int key) {
    @autoreleasepool {
        NSPasteboard *p = NSPasteboard.generalPasteboard;
        if (getenv("WITCHNOTION_HOME") && getenv("WITCHUI_HARNESS"))
            p = [NSPasteboard pasteboardWithName:@"local.witchnotion.testing"];
        if (key == 'V')
            return paste(e, p);
        NSData *json = packet(e, wn_rich);
        if (!json)
            return 0;
        NSData *html = packet(e, wn_html), *rtf = packet(e, wn_rtf);
        size_t n = 0;
        const uint8_t *b = wn_text(e, &n, 1);
        NSData *plain = [NSData dataWithBytes:b length:n];
        wn_release_text(e);
        [p clearContents];
        BOOL ok = [p setData:json forType:fragment];
        if (html)
            [p setData:html forType:NSPasteboardTypeHTML];
        if (rtf)
            [p setData:rtf forType:NSPasteboardTypeRTF];
        [p setData:plain forType:NSPasteboardTypeString];
        NSData *png = packet(e, wn_media_png);
        if (png)
            [p setData:png forType:NSPasteboardTypePNG];
        if (ok && key == 'X')
            wn_key(e, BACKSPACE, 0);
        return ok;
    }
}
// The host owns this view. Bridge a file drop into its existing OpenFile event.
@interface WUIContent : NSView
- (void)send:(int)kind
        code:(unsigned)code
       flags:(unsigned)flags
          at:(NSPoint)p
       delta:(NSPoint)d
       value:(NSString *)value;
@end
@interface WUIContent (WNMedia) <NSDraggingDestination>
@end
@implementation WUIContent (WNMedia)
- (NSDragOperation)draggingEntered:(id<NSDraggingInfo>)sender {
    return localFile(sender.draggingPasteboard) ? NSDragOperationCopy : NSDragOperationNone;
}
- (BOOL)performDragOperation:(id<NSDraggingInfo>)sender {
    NSURL *file = localFile(sender.draggingPasteboard);
    if (!file)
        return NO;
    [self send:16 code:0 flags:0 at:NSZeroPoint delta:NSZeroPoint value:file.path];
    return YES;
}
@end
void wn_local_drops(void) {
    for (NSWindow *window in NSApp.windows)
        if ([window.contentView isKindOfClass:WUIContent.class])
            [window.contentView registerForDraggedTypes:@[ NSPasteboardTypeFileURL ]];
}
void wn_local_take_drop(Wn *e) { (void)e; }

// Use the system's language-aware word boundaries for double clicks.
int wn_word(const unsigned char *data, size_t len, unsigned offset, unsigned *lo, unsigned *hi) {
    @autoreleasepool {
        NSString *s = [[NSString alloc] initWithBytes:data
                                               length:len
                                             encoding:NSUTF8StringEncoding];
        if (!s.length)
            return 0;
        NSUInteger at = MIN(offset, s.length - 1);
        NSRange span = [[[NSAttributedString alloc] initWithString:s] doubleClickAtIndex:at];
        if (!span.length || NSMaxRange(span) > s.length)
            return 0;
        *lo = (unsigned)span.location;
        *hi = (unsigned)NSMaxRange(span);
        return 1;
    }
}
