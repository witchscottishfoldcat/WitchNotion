#import <Cocoa/Cocoa.h>
#define WUI_TEST 1
static NSApplicationActivationPolicy wui_test_policy(void) {
    return NSApplicationActivationPolicyAccessory;
}
#include "mac/window.m"
// Native integration checks, independent of the application state and model.
#include <libproc.h>
#include <sys/resource.h>
static double cpu(void) { return clock_gettime_nsec_np(CLOCK_PROCESS_CPUTIME_ID) / 1e6; }
static double ticks(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1e6; }
static void statline(const char *tag) {
    struct rusage_info_v4 r = {0};
    if (proc_pid_rusage(getpid(), RUSAGE_INFO_V4, (rusage_info_t *)&r) != 0)
        abort();
    printf("STAT,%s,%u,%.4f,%.4f,%.4f\n", tag, frameCount, r.ri_phys_footprint / 1e6,
           r.ri_lifetime_max_phys_footprint / 1e6, cpu());
    fflush(stdout);
}
static void shot(WUIContent *v, const char *name) {
    if (!getenv("WUI_SHOTS"))
        return;
    NSBitmapImageRep *image = [v bitmapImageRepForCachingDisplayInRect:v.bounds];
    [v cacheDisplayInRect:v.bounds toBitmapImageRep:image];
    NSString *path = [NSString stringWithFormat:@"%s/%s.png", getenv("WUI_SHOTS"), name];
    [[image representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:path
                                                                              atomically:YES];
}
static void tap(WUIContent *v, int x, int y) {
    for (int k = WUI_DOWN; k <= WUI_UP; k += 2) {
        [v send:k code:0 flags:0 at:NSMakePoint(x, y) delta:NSZeroPoint value:nil];
        [v displayIfNeeded];
    }
}
static void press(WUIContent *v, unsigned code) {
    [v send:WUI_KEY_DOWN code:code flags:0 at:NSZeroPoint delta:NSZeroPoint value:nil];
    [v displayIfNeeded];
}
static void wnTypeText(WUIContent *v, NSString *s) {
    [v insertText:s replacementRange:NSMakeRange(NSNotFound, 0)];
    [v displayIfNeeded];
}
static void assertText(WUIContent *v, NSString *wanted) {
    NSRange actual;
    NSString *s =
        [v attributedSubstringForProposedRange:NSMakeRange(0, 4096) actualRange:&actual].string;
    if (![s isEqualToString:wanted]) {
        fprintf(stderr, "Expected %s, got %s\n", wanted.UTF8String, s.UTF8String);
        exit(7);
    }
}
static void after(double delay, void (^body)(void)) {
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, delay * NSEC_PER_SEC),
                   dispatch_get_main_queue(), body);
}
static void scrollCheck(NSWindow *w, WUIContent *v, int i) {
    const int steps = getenv("WN_LONG") ? 1800 : 180;
    if (i == steps) {
        statline("scrolled");
        shot(v, "returned");
        tap(v, 1100, 23);
        wnTypeText(v, @"跳转");
        shot(v, "middle");
        tap(v, 1155, 23);
        wnTypeText(v, @"末尾汉字🌿");
        shot(v, "end");
        tap(v, 993, 23);
        statline("jump");
        [w close];
        return;
    }
    double t = ticks();
    [v send:WUI_SCROLL
         code:0
        flags:0
           at:NSMakePoint(640, 390)
        delta:NSMakePoint(0, i < steps / 2 ? 86 : -86)
        value:nil];
    [v displayIfNeeded];
    if (i == 0 || i == 53 || i == 91) {
        char file[32];
        snprintf(file, sizeof(file), "scroll-%d", i);
        shot(v, file);
    }
    printf("SCROLL,%d,%.5f\n", i, ticks() - t);
    after(1. / 60., ^{
      scrollCheck(w, v, i + 1);
    });
}

void wui_test(NSWindow *w, WUIContent *v) {
    [w orderFront:nil];
    after(0.6, ^{
        statline("idle");
#include "motion.inc"
#include "sync.inc"
#include "benchmark.inc"
        [w close];
    });
}
