#!/bin/bash
set -eu
cd "$(dirname "$0")"
out="$(cd ../../target/ui-study && pwd)"
clang -x objective-c -fobjc-arc -framework Cocoa -o "$out/check-pixels" - <<'SRC'
#import <Cocoa/Cocoa.h>
static NSBitmapImageRep *load(const char *path) {
    return [[NSBitmapImageRep alloc] initWithData:[NSData dataWithContentsOfFile:
        [NSString stringWithUTF8String:path]]];
}
int main(int argc, const char **argv) {
    @autoreleasepool {
        NSBitmapImageRep *a=load(argv[1]), *b=load(argv[2]);
        if (!a || !b || a.pixelsWide!=b.pixelsWide || a.pixelsHigh!=b.pixelsHigh ||
            a.bitsPerPixel!=b.bitsPerPixel || a.isPlanar || b.isPlanar ||
            a.pixelsWide!=1040 || a.pixelsHigh!=817) return 2;
        unsigned diff=0;
        for (int i=0;i<a.pixelsHigh-35;i++) {
            if(memcmp(a.bitmapData+i*a.bytesPerRow,b.bitmapData+i*b.bytesPerRow,
                      a.pixelsWide*a.bitsPerPixel/8)) diff++;
        }
        printf("1040x782 changed rows %u\n",diff);
        return diff?1:0;
    }
}
SRC
export MallocMaxMagazines=1 MallocSpaceEfficient=1 MallocNanoZone=0
for i in 1 11 1000 5000 10000; do
    WN_SHOT="$out/original/$i.png" WN_JUMP="$i" "../../dist/WitchNotion Native Plus 4.app/Contents/MacOS/witch-native"
    WN_SHOT="$out/split/$i.png" WN_JUMP="$i" "$out/split.app/Contents/MacOS/witch-native"
    printf '%s ' "$i"
    "$out/check-pixels" "$out/original/$i.png" "$out/split/$i.png"
done
