#include "raster.h"
static void emit(void *p, Draw *d) { raster(p,d,nil); }
@interface Jobs : NSView {
@public
    void *queue;
    NSPoint point;
    float motion;
    BOOL clicked;
    unsigned frames, maxRows;
}
@end
@implementation Jobs
- (BOOL)isFlipped {return YES;}
- (void)dealloc {queue_free(queue);}
- (void)mouseDown:(NSEvent *)event {
    point = [self convertPoint:event.locationInWindow fromView:nil];
    clicked=YES;
    [self setNeedsDisplay:YES];
    [self displayIfNeeded];
}
- (void)scrollWheel:(NSEvent *)event {
    motion-=event.scrollingDeltaY*(event.hasPreciseScrollingDeltas?1:32);
    [self setNeedsDisplay:YES];
}
- (void)drawRect:(NSRect)dirty {
    NSSize size=self.bounds.size;
    Canvas c={NSGraphicsContext.currentContext.CGContext, NO, 0, size.height, self.window.backingScaleFactor};
    beginTextFrame();
    unsigned rows=queue_frame(queue,&c,emit,size.width,size.height,point.x,point.y,motion,clicked);
    finishTextFrame();
    motion=0;
    clicked=NO;
    maxRows=MAX(rows,maxRows);
    frames++;
}
@end
@interface Owner:NSObject<NSApplicationDelegate>
@property(strong) NSWindow *window;
@end
@implementation Owner
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)sender{return YES;}
- (void)applicationDidFinishLaunching:(NSNotification *)event {
    BOOL probe=getenv("QUEUE_PROBE")!=NULL;
    NSRect r=NSMakeRect(0,0,640,660);
    self.window=[[NSWindow alloc] initWithContentRect:r styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskResizable|NSWindowStyleMaskMiniaturizable backing:NSBackingStoreBuffered defer:NO];
    self.window.releasedWhenClosed=NO;
    self.window.title=@"Queue · UI study";
    self.window.contentMinSize=NSMakeSize(430,260);
    Jobs *j=[[Jobs alloc] initWithFrame:r];
    j->queue=queue_new();
    self.window.contentView=j;
    [self.window center];
    if(probe){
        [self.window orderFront:nil];
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC),dispatch_get_main_queue(),^{
            double idle, peak, cur;
            memory(&idle,&peak);
            unsigned start=j->frames;
            for(int i=0;i<200;i++) @autoreleasepool {
                j->motion=i<100?208:-208;
                [j setNeedsDisplay:YES];
                [j displayIfNeeded];
            }
            memory(&cur,&peak);
            printf("idle_MB=%.4f peak_MB=%.4f frames=%u max_visible=%u scale=%.1f\n",idle,peak,j->frames-start,j->maxRows,j.window.backingScaleFactor);
            exit(j->frames-start==200 && j->maxRows>0 && j->maxRows<=14?0:1);
        });
    } else {
        [self.window makeKeyAndOrderFront:nil];
        [NSApp activateIgnoringOtherApps:YES];
    }
}
@end
int main(void){
    @autoreleasepool{
        NSApplication *app=NSApplication.sharedApplication;
        [app setActivationPolicy:getenv("QUEUE_PROBE")?NSApplicationActivationPolicyAccessory:NSApplicationActivationPolicyRegular];
        __attribute__((objc_precise_lifetime)) Owner *owner=[Owner new];
        app.delegate=owner;
        [app run];
    }
}
