// Isolated macOS window probe. Take samples on the native display clock.
if(getenv("WN_MOTION_WINDOW")){
    void (^sample)(const char *) = ^(const char *name) {
        [v displayIfNeeded];
        statline(name);
        if (getenv("WUI_SHOTS")) shot(v,name);
    };
    sample("start");
    tap(v,267,24);
    after(.06, ^{sample("closing");});
    after(.31, ^{sample("collapsed");tap(v,24,24);});
    after(.38, ^{sample("opening");});
    after(.55, ^{sample("expanded");tap(v,371,272);});
    after(.61, ^{sample("task");});
    after(.80, ^{sample("checked");tap(v,88,195);});
    after(.85, ^{sample("page");});
    after(1., ^{sample("garden");tap(v,184,750);});
    after(1.05, ^{sample("sheet");});
    after(1.30, ^{sample("settings");tap(v,879,287);});
    after(1.35, ^{sample("switch");});
    after(1.56, ^{sample("switched");tap(v,295,305);});
    after(1.60, ^{sample("tab");});
    after(1.85, ^{sample("personalize");press(v,WUI_ESC);});
    after(2.08, ^{tap(v,208,30);});
    after(2.13, ^{sample("search");});
    after(2.43, ^{press(v,WUI_ESC);});
    after(2.70, ^{sample("rest");});
    after(3.25, ^{
        statline("idle-end");
        [w close];
    });
    return;
}
