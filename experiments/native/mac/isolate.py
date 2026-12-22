"""Apply the same non-activating test window policy to the previous release.
Normal interactive startup and the real rendering and text input routines stay intact."""
from pathlib import Path
import sys
def adapt(text):
    text=text.replace('#include <sys/mman.h>', '''#include <sys/mman.h>
#include <stdlib.h>
static int isProbe(void) {
    return getenv("WN_PROBE") || getenv("WN_SMOKE") || getenv("WN_SHOT");
}''')
    text=text.replace('self.window.isKeyWindow','(isProbe() || self.window.isKeyWindow)')
    text=text.replace('- (BOOL)canBecomeKeyWindow {\n    return YES;', '- (BOOL)canBecomeKeyWindow {\n    return !isProbe();')
    text=text.replace('''    [window makeKeyAndOrderFront:nil];
    [window makeFirstResponder:view];
    [NSApp activateIgnoringOtherApps:YES];''','''    if (isProbe()) {
        // Do not take the foreground application's keyboard focus. These
        // windows still paint the caret and present each requested frame.
        [window orderBack:nil];
        [window makeFirstResponder:view];
    } else {
        [window makeKeyAndOrderFront:nil];
        [window makeFirstResponder:view];
        [NSApp activateIgnoringOtherApps:YES];
    }''')
    return text
if __name__=='__main__':
    src,dst=map(Path,sys.argv[1:])
    dst.write_text(adapt(src.read_text()))
