// Exercise the actual NSTextInputClient. No system keyboard or pasteboard access.
static void verifyComposition(NSWindow *w, WUIContent *v) {
    NSString *wanted = @"甲📝中文乙";
    NSRange autoRange = NSMakeRange(NSNotFound, 0);
    if (getenv("WN_INPUT_REOPEN")) {
        assertText(v, wanted);
        puts("IME REOPEN OK");
        [w close];
        return;
    }
    tap(v, 100, 195);
    wnTypeText(v, @"甲📝旧词乙");
    [v setMarkedText:@"zhong" selectedRange:NSMakeRange(1, 3) replacementRange:NSMakeRange(3, 2)];
    assertText(v, @"甲📝zhong乙");
    if (!NSEqualRanges(v.markedRange, NSMakeRange(3, 5)) ||
        !NSEqualRanges(v.selectedRange, NSMakeRange(4, 3)))
        exit(71);
    [v setMarkedText:@"zhongwen" selectedRange:NSMakeRange(8, 0) replacementRange:v.markedRange];
    if (!NSEqualRanges(v.selectedRange, NSMakeRange(11, 0)))
        exit(72);
    NSRange actual;
    NSRect rect = [v firstRectForCharacterRange:v.selectedRange actualRange:&actual];
    if (!NSIntersectsRect(w.frame, rect) || !rect.size.height)
        exit(73);
    shot(v, "preedit");
    [v setMarkedText:@"" selectedRange:NSMakeRange(0, 0) replacementRange:autoRange];
    assertText(v, @"甲📝旧词乙");
    if (v.hasMarkedText || v.selectedRange.location != 6)
        exit(74);
    [v setMarkedText:@"zhong" selectedRange:NSMakeRange(5, 0) replacementRange:NSMakeRange(3, 1)];
    [v insertText:@"中文" replacementRange:NSMakeRange(3, 6)];
    [v displayIfNeeded];
    assertText(v, wanted);
    commandKey(v, 6);
    assertText(v, @"甲📝旧词乙");
    commandKey(v, 16);
    assertText(v, wanted);
    [v setMarkedText:@"测试" selectedRange:NSMakeRange(2, 0) replacementRange:autoRange];
    [v setMarkedText:@"" selectedRange:NSMakeRange(0, 0) replacementRange:autoRange];
    tap(v, 100, 160);
    tap(v, 100, 195);
    assertText(v, wanted);
    puts("IME COMMIT CANCEL REPLACE SWITCH OK");
    [w close];
}
