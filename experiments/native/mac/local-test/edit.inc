static void pointerAt(WUIContent *v, int kind, int x, int y) {
    [v send:kind code:0 flags:0 at:NSMakePoint(x, y) delta:NSZeroPoint value:nil];
    [v displayIfNeeded];
}
static void exerciseBlocks(NSWindow *w, WUIContent *v) {
    tap(v, 100, 195);
    NSString *wrapped =
        [@"中文编辑" stringByPaddingToLength:130 withString:@"测试行文" startingAtIndex:0];
    wnTypeText(v, wrapped);
    press(v, WUI_TOP);
    NSUInteger up = v.selectedRange.location;
    if (up == 0 || up >= 130)
        exit(54);
    press(v, WUI_BOTTOM);
    if (v.selectedRange.location != 130)
        exit(55);
    printf("WRAP %lu to %lu\n", up, v.selectedRange.location);
    commandKey(v, 6);
    wnTypeText(v, @"编辑体验");
    tap(v, 365, 186);
    tap(v, 365, 186);
    if (v.selectedRange.length == 0)
        exit(56);
    printf("CJK %lu\n", v.selectedRange.length);
    commandKey(v, 6);
    wnTypeText(v, @"Alpha beta");
    [v send:WUI_KEY_DOWN code:WUI_RETURN flags:1 at:NSZeroPoint delta:NSZeroPoint value:nil];
    [v displayIfNeeded];
    wnTypeText(v, @"第二行");
    assertText(v, @"Alpha beta\n第二行");
    press(v, WUI_TOP);
    printf("VERTICAL %lu\n", v.selectedRange.location);
    if (v.selectedRange.location >= 11)
        exit(51);
    press(v, WUI_BOTTOM);
    press(v, WUI_END);
    press(v, WUI_RETURN);
    wnTypeText(v, @"笔记 B");
    press(v, WUI_RETURN);
    wnTypeText(v, @"笔记 C");
    tap(v, 373, 183);
    tap(v, 373, 183);
    printf("DOUBLE %lu,%lu\n", v.selectedRange.location, v.selectedRange.length);
    if (v.selectedRange.length != 5)
        exit(52);
    shot(v, "selected");
    tap(v, 373, 183);
    if (v.selectedRange.length != 14)
        exit(53);
    tap(v, 441, 182);
    pointerAt(v, WUI_MOVE, 344, 247);
    shot(v, "handles");
    tap(v, 344, 247);
    shot(v, "actions");
    press(v, WUI_RETURN);
    shot(v, "turn");
    press(v, WUI_BOTTOM);
    press(v, WUI_RETURN);
    shot(v, "heading");
    commandKey(v, 6);
    pointerAt(v, WUI_DOWN, 344, 247);
    pointerAt(v, WUI_DRAG, 474, 313);
    shot(v, "drag");
    pointerAt(v, WUI_UP, 474, 313);
    shot(v, "moved");
    commandKey(v, 6);
    pointerAt(v, WUI_DOWN, 344, 247);
    pointerAt(v, WUI_DRAG, 1071, 295);
    shot(v, "column-drop");
    pointerAt(v, WUI_UP, 1071, 295);
    shot(v, "columns");
    commandKey(v, 6);
    tap(v, 320, 247);
    shot(v, "insert");
    press(v, WUI_ESC);
    commandKey(v, 6);
    tap(v, 500, 538);
    wnTypeText(v, @"文档末尾");
    assertText(v, @"文档末尾");
    shot(v, "tail");
    [w close];
    puts("INTERACTION OK");
}
