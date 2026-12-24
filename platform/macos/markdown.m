#import <Cocoa/Cocoa.h>
// Never nest a native modal loop in Rust's event callback. The completion owns
// only a channel token; it cannot dereference a window or workspace in Rust.
typedef void (*MDReply)(void *, const unsigned char *, size_t);
void wn_md_dialog(int save, void *token, MDReply finish) {
    NSWindow *window = NSApp.keyWindow;
    dispatch_async(dispatch_get_main_queue(), ^{
      if (!window || !window.isVisible) {
          finish(token, NULL, 0);
          return;
      }
      NSSavePanel *panel;
      if (save) {
          panel = [NSSavePanel savePanel];
          panel.nameFieldStringValue = @"笔记副本.md";
          panel.message = @"只创建新文件，已有文件不会被覆盖。";
      } else {
          NSOpenPanel *open = [NSOpenPanel openPanel];
          open.allowsMultipleSelection = NO;
          open.canChooseDirectories = NO;
          open.message = @"以本机副本打开 .md 或 .markdown 文件，原文件不会被修改。";
          panel = open;
      }
      [panel beginSheetModalForWindow:window
                    completionHandler:^(NSModalResponse result) {
                      const char *path =
                          result == NSModalResponseOK ? panel.URL.path.UTF8String : NULL;
                      finish(token, (const unsigned char *)path, path ? strlen(path) : 0);
                    }];
    });
}
