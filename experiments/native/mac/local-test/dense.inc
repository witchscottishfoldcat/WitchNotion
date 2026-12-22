// A single ordered list with 1,000 cells is a different workload from
// 10,000 short blocks. Use only the diagnostic pasteboard.
static void exerciseDenseList(NSWindow *w, WUIContent *v) {
    if (!getenv("WITCHUI_HARNESS"))
        abort();
    tap(v, 100, 195);
    NSMutableArray *items = [NSMutableArray array];
    for (int i = 0; i < 1000; i++) {
        [items addObject:@{
            @"s" : [NSString stringWithFormat:@"第 %d 项 · 嵌套列表", i + 1],
            @"runs" : @[],
            @"checked" : @NO,
            @"depth" : @(i % 4)
        }];
    }
    NSDictionary *doc = @{
        @"version" : @1,
        @"inline" : @NO,
        @"blocks" : @[
            @{@"kind" : @"Numbers",
              @"cells" : items,
              @"open" : @YES,
              @"extras" : NSNull.null}
        ]
    };
    NSData *json = [NSJSONSerialization dataWithJSONObject:doc options:0 error:nil];
    NSPasteboard *pb = [NSPasteboard pasteboardWithName:@"local.witchnotion.testing"];
    [pb clearContents];
    [pb setData:json forType:@"local.witchcat.fragment.v1"];
    commandKey(v, 9);
    [pb releaseGlobally];
    assertText(v, @"第 1000 项 · 嵌套列表");
    [v send:WUI_KEY_DOWN code:WUI_TOP flags:8 at:NSZeroPoint delta:NSZeroPoint value:nil];
    [v displayIfNeeded];
    assertText(v, @"第 1 项 · 嵌套列表");
    statline("dense-start");
    for (int i = 0; i < 120; i++)
        @autoreleasepool {
            [v send:WUI_SCROLL
                 code:0
                flags:0
                   at:NSMakePoint(580, 430)
                delta:NSMakePoint(0, 120)
                value:nil];
            [v displayIfNeeded];
        }
    statline("dense-middle");
    shot(v, "dense");
    tap(v, 503, 183);
    assertText(v, @"第 481 项 · 嵌套列表");
    wnTypeText(v, @"测");
    commandKey(v, 6);
    assertText(v, @"第 481 项 · 嵌套列表");
    puts("DENSE HIT EDIT UNDO OK");
    [w close];
}
