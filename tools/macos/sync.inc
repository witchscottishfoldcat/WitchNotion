if(getenv("WN_VAULT_WINDOW")){
    NSString *home = [NSString stringWithUTF8String:getenv("WITCHNOTION_HOME")];
    shot(v,"welcome");
    tap(v,95,195);
    after(0.7,^{
        shot(v,"garden");
        tap(v,71,691);
        shot(v,"backups");
        tap(v,443,223);
        after(1.2,^{
            shot(v,"created");
            tap(v,431,218);
            wnTypeText(v,@"备份之后");
            after(1.45,^{
                shot(v,"modified");
                tap(v,71,691);
                shot(v,"history");
                tap(v,444,330);
                shot(v,"confirm");
                tap(v,433,279);
                after(1.2,^{
                    if(![[NSFileManager defaultManager]fileExistsAtPath:[home stringByAppendingPathComponent:@"CURRENT"]]){shot(v,"failed");exit(96);}
                    shot(v,"restored");
                    tap(v,450,220);
                    shot(v,"final");
                    puts("FULL BACKUP AND GENERATION RESTORE OK");
                    [w close];
                });
            });
        });
    });
    return;
}
// Actual window, normal save loop, isolated test workspace and an external writer.
if (getenv("WN_SYNC_WINDOW")) {
    NSString *root = [NSString stringWithUTF8String:getenv("WITCHNOTION_HOME")];
    NSString *path = [root stringByAppendingPathComponent:@"Notes/试验.md"];
    NSRange end = NSMakeRange(NSNotFound, 0);
    assertText(v, @"测试起点");
    wnTypeText(v, @"本机");
    after(1.55, ^{
      NSString *s =
          [NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:NULL];
      if (![s hasPrefix:@"本机测试起点"])
          exit(91);
      shot(v, "written");
      if (![@"外部更新🌿\n\n第二段\n" writeToFile:path
                                       atomically:YES
                                         encoding:NSUTF8StringEncoding
                                            error:NULL])
          exit(92);
      after(1.2, ^{
        assertText(v, @"外部更新🌿");
        shot(v, "outside");
        [v setMarkedText:@"zhong" selectedRange:NSMakeRange(5, 0) replacementRange:end];
        [@"不同版本\n\n第二段\n" writeToFile:path
                                  atomically:YES
                                    encoding:NSUTF8StringEncoding
                                       error:NULL];
        after(1.1, ^{
          if (!v.hasMarkedText)
              exit(93);
          wnTypeText(v, @"中文");
          after(1.9, ^{
            [v displayIfNeeded];
            tap(v, 1111, 768);
            shot(v, "conflict");
            if (![[NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:NULL]
                    hasPrefix:@"不同版本"])
                exit(94);
            tap(v, 395, 476);
            after(1.8, ^{
              shot(v, "both");
              assertText(v, @"不同版本");
              puts("WINDOW WRITE EXTERNAL IME CONFLICT KEEP BOTH OK");
              [w close];
            });
          });
        });
      });
    });
    return;
}
