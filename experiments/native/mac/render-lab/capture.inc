if (getenv("WN_TYPE_SHOT")) {
    [v displayIfNeeded];
    shot(v, "sample");
    if (getenv("WN_SWITCH")) {
        for (int i = 0; i < 4; i++) {
            char label[32];
            tap(v, 507 + 84 * i, 767);
            [v displayIfNeeded];
            snprintf(label, sizeof(label), "mouse-%d", i);
            shot(v, label);
        }
        for (int i = 0; i < 4; i++) {
            char label[32];
            commandKey(v, 18 + i);
            snprintf(label, sizeof(label), "key-%d", i);
            shot(v, label);
        }
        commandKey(v, 5);
        shot(v, "guide");
        commandKey(v, 5);
        commandKey(v, 37);
        for (int i = 0; i < 4; i++) {
            commandKey(v, 18 + i);
            char label[32];
            snprintf(label, sizeof(label), "toggle-%d", i);
            shot(v, label);
            if (getenv("WN_ROLL")) {
                for (int j = 0; j < 2; j++) {
                    [v send:WUI_SCROLL
                         code:0
                        flags:0
                           at:NSMakePoint(640, 390)
                        delta:NSMakePoint(0, j ? -29 : 29)
                        value:nil];
                    [v displayIfNeeded];
                    snprintf(label, sizeof(label), "%s-%d", j ? "back" : "roll", i);
                    shot(v, label);
                }
            }
        }
    }
    fprintf(stderr, "RENDER %u %u %u %u fallback=%u\n", wnCounts[1], wnCounts[2], wnCounts[3],
            wnCounts[4], wnCounts[5]);
    [w close];
    return;
}
