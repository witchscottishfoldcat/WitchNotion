#import <Cocoa/Cocoa.h>
#define WUI_TEST 1
static NSApplicationActivationPolicy wui_test_policy(void) {
    return NSApplicationActivationPolicyAccessory;
}
#include "mac/window.m"
#define wui_test unusedDesk
#include "../../../../WitchUI/tools/harness/desk-probe.m"
#undef wui_test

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
static void commandKey(WUIContent *v, unsigned key) {
    [v send:WUI_KEY_DOWN code:256 + key flags:8 at:NSZeroPoint delta:NSZeroPoint value:nil];
    [v displayIfNeeded];
}
static void exerciseLibrary(NSWindow *w, WUIContent *v) {
    NSPasteboard *pb = [NSPasteboard pasteboardWithName:@"local.witchnotion.testing"];
    if (!getenv("WITCHUI_HARNESS"))
        abort();
    shot(v, "start");
    tap(v, 100, 195);
    [pb clearContents];
    [pb setString:@"<p><b>项目计划</b> <i>Release</i></p>" forType:NSPasteboardTypeHTML];
    commandKey(v, 9);
    assertText(v, @"项目计划 Release");
    commandKey(v, 0);
    commandKey(v, 8);
    if (![pb dataForType:NSPasteboardTypeRTF].length ||
        ![pb dataForType:NSPasteboardTypeHTML].length ||
        ![pb dataForType:@"local.witchcat.fragment.v1"].length)
        exit(13);
    press(v, WUI_END);
    press(v, WUI_RETURN);
    [pb clearContents];
    [pb setData:[NSData
                    dataWithContentsOfFile:[NSString stringWithUTF8String:getenv("WN_LIBRARY")]]
        forType:NSPasteboardTypePNG];
    commandKey(v, 9);
    [pb releaseGlobally];
    wnTypeText(v, @"@");
    wnTypeText(v, @"万块");
    shot(v, "mention");
    press(v, WUI_RETURN);
    shot(v, "picture");
    tap(v, 394, 343);
    assertText(v, @"写作体验研究计划");
    tap(v, 100, 195);
    commandKey(v, 35);
    wnTypeText(v, @"项目");
    after(0.6, ^{
      [v displayIfNeeded];
      shot(v, "results");
      press(v, WUI_RETURN);
      assertText(v, @"项目计划 Release");
      tap(v, 90, 706);
      shot(v, "backup");
      press(v, WUI_RETURN);
      press(v, WUI_RETURN);
      commandKey(v, 1);
      press(v, WUI_END);
      wnTypeText(v, @"改动");
      tap(v, 90, 706);
      press(v, WUI_BOTTOM);
      press(v, WUI_RETURN);
      shot(v, "confirm");
      press(v, WUI_BOTTOM);
      press(v, WUI_RETURN);
      shot(v, "restored");
      press(v, WUI_RETURN);
      assertText(v, @"项目计划 Release");
      puts("LIBRARY OK");
      [w close];
    });
}
#include "edit.inc"
static void exercisePage(NSWindow *w, WUIContent *v) {
    if (getenv("WN_CHECK_PAGE")) {
        shot(v, "reopened");
        assertText(v, @"第一节");
        [w close];
        return;
    }
    shot(v, "initial");
    tap(v, 100, 195);
    tap(v, 407, 127);
    commandKey(v, 0);
    wnTypeText(v, @"春日旅行计划");
    press(v, WUI_RETURN);
    tap(v, 387, 84);
    shot(v, "icons");
    tap(v, 634, 170);
    tap(v, 567, 132);
    shot(v, "gallery");
    tap(v, 402, 216);
    shot(v, "cover");
    wnTypeText(v, @"/");
    shot(v, "commands");
    wnTypeText(v, @"标题");
    shot(v, "filter");
    press(v, WUI_BOTTOM);
    press(v, WUI_RETURN);
    wnTypeText(v, @"第一节");
    press(v, WUI_RETURN);
    wnTypeText(v, @"收集沿途的风景和故事。");
    press(v, WUI_RETURN);
    wnTypeText(v, @"每一段旅程都值得记录。");
    shot(v, "page");
    pointerAt(v, WUI_DOWN, 361, 432);
    pointerAt(v, WUI_DRAG, 505, 474);
    pointerAt(v, WUI_UP, 505, 474);
    shot(v, "span");
    tap(v, 440, 504);
    shot(v, "formatted");
    tap(v, 377, 386);
    [w close];
}
static void exerciseLists(NSWindow *w, WUIContent *v) {
    tap(v, 100, 195);
    wnTypeText(v, @"/");
    wnTypeText(v, @"number");
    press(v, WUI_RETURN);
    wnTypeText(v, @"旅行准备");
    press(v, WUI_RETURN);
    wnTypeText(v, @"购买车票");
    press(v, WUI_TAB);
    press(v, WUI_RETURN);
    wnTypeText(v, @"预订住处");
    press(v, WUI_RETURN);
    [v send:WUI_KEY_DOWN code:WUI_TAB flags:1 at:NSZeroPoint delta:NSZeroPoint value:nil];
    wnTypeText(v, @"出发");
    [v displayIfNeeded];
    shot(v, "list");
    pointerAt(v, WUI_DOWN, 365, 211);
    pointerAt(v, WUI_DRAG, 365, 256);
    shot(v, "list-move");
    pointerAt(v, WUI_UP, 365, 256);
    shot(v, "list-after");
    assertText(v, @"购买车票");
    commandKey(v, 6);
    shot(v, "list-undo");
    [w close];
}
#include "ime.inc"
#include "dense.inc"
void wui_test(NSWindow *w, WUIContent *v) {
    if (!getenv("WITCHNOTION_HOME"))
        abort();
    // Keep unrelated OS input out of synthetic runs.
    w.ignoresMouseEvents = YES;
    w.acceptsMouseMovedEvents = NO;
    [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown | NSEventMaskKeyUp |
                                                  NSEventMaskScrollWheel | NSEventMaskMouseMoved |
                                                  NSEventMaskMouseEntered | NSEventMaskMouseExited
                                          handler:^NSEvent *(NSEvent *event) {
                                            return event.window == w ? nil : event;
                                          }];
    if (getenv("WN_REOPEN")) {
        assertText(v, @"重开测试退出前输入");
        puts("FIRST READ OK");
    }
    [w orderFrontRegardless];
    after(0.6, ^{
      statline("idle");
      if (getenv("WN_DENSE")) {
          exerciseDenseList(w, v);
          return;
      }
      if (getenv("WN_INPUT")) {
          verifyComposition(w, v);
          return;
      }
      if (getenv("WN_LISTS")) {
          exerciseLists(w, v);
          return;
      }
      if (getenv("WN_PAGE")) {
          exercisePage(w, v);
          return;
      }
      if (getenv("WN_EDIT")) {
          exerciseBlocks(w, v);
          return;
      }
      if (getenv("WN_LIBRARY")) {
          exerciseLibrary(w, v);
          return;
      }
      if (getenv("WN_REOPEN")) {
          if (getenv("WN_BACK")) {
              press(v, WUI_BACKSPACE);
              assertText(v, @"重开测试退出前输");
              puts("POST-OPEN DELETE REPRODUCED");
              wnTypeText(v, @"入");
          }
          assertText(v, @"重开测试退出前输入");
          tap(v, 105, 196);
          assertText(v, @"第一篇正文");
          puts("REOPEN OK");
          [w close];
          return;
      }
      shot(v, "welcome");
      tap(v, 100, 195);
      wnTypeText(v, @"第一篇正文");
      tap(v, 100, 81);
      [v setMarkedText:@"草稿"
             selectedRange:NSMakeRange(2, 0)
          replacementRange:NSMakeRange(NSNotFound, 0)];
      wnTypeText(v, @"项目记录");
      press(v, WUI_RETURN);
      wnTypeText(v, @"重开测试");
      assertText(v, @"重开测试");
      shot(v, "draft");
      after(0.8, ^{
        shot(v, "saved");
        statline("saved");
        if (!getenv("WN_PERF")) {
            tap(v, 192, 160);
            wnTypeText(v, @"新的子页面");
            press(v, WUI_RETURN);
            wnTypeText(v, @"页面树测试");
            shot(v, "child");
            tap(v, 220, 160);
            shot(v, "menu");
            tap(v, 500, 212);
            tap(v, 103, 302);
            assertText(v, @"重开测试");
            if (getenv("WN_MARK")) {
                wnTypeText(v, @"退出前输");
                [v setMarkedText:@"入"
                       selectedRange:NSMakeRange(1, 0)
                    replacementRange:NSMakeRange(NSNotFound, 0)];
            } else {
                wnTypeText(v, @"退出前输入");
            }
            assertText(v, @"重开测试退出前输入");
            [w close];
            return;
        }
        tap(v, 102, 230);
        statline("long");
        shot(v, "long");
        for (int i = 0; i < 90; i++)
            @autoreleasepool {
                double t = ticks();
                if (i % 2 == 0)
                    wnTypeText(v, @"测");
                else
                    press(v, WUI_BACKSPACE);
                printf("EDIT,%d,%.5f\n", i, ticks() - t);
            }
        statline("typed");
        scrollCheck(w, v, 0);
      });
    });
}
