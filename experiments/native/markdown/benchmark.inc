// The splash delay in the existing harness is excluded from input/scroll timing.
if (getenv("WN_MD_RUN")) {
    if (getenv("WN_MD_SELECT"))
        tap(v, 88, 195);
    [v displayIfNeeded];
    shot(v, "start");
    if (getenv("WN_MD_VIEW")) {
        tap(v, 1155, 23);
        shot(v, "last");
        tap(v, 993, 23);
        [w close];
        return;
    }
    if (getenv("WN_MD_REOPEN")) {
        assertText(v, @"第 1 站 · 苏州的散步手记");
        tap(v, 1155, 23);
        NSString *wanted = getenv("WN_MD_BIG")
                               ? @"末尾汉字🌿日落时整理第 5000 组照片，最喜欢的一张是旧城的石桥。"
                               : @"末尾汉字🌿日落时整理第 1000 组照片，最喜欢的一张是沿街的灯火。";
        assertText(v, wanted);
        statline("reopened");
        [w close];
        return;
    }
    assertText(v, @"第 1 站 · 苏州的散步手记");
    statline("long");
    for (int i = 0; i < 90; i++)
        @autoreleasepool {
            double t = ticks();
            if (i % 2 == 0)
                wnTypeText(v, @"测");
            else
                press(v, WUI_BACKSPACE);
            printf("EDIT,%d,%.5f\n", i, ticks() - t);
        }
    assertText(v, @"第 1 站 · 苏州的散步手记");
    statline("typed");
    scrollCheck(w, v, 0);
    return;
}
