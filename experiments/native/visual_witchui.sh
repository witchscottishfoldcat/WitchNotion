#!/bin/bash
set -eu
cd "$(dirname "$0")"
out="$(cd ../../target/witchui/paired && pwd)"
ref="../../dist/WitchNotion Native Plus 4.app"
new="witchui"
old="original"
if [[ ${1:-} == --phase2 ]];then
  out="$(cd ../../target/witchui2/final && pwd)"
  ref="$out/../reference"
  new=current
  old=previous
fi
if [[ ${1:-} == --phase3 ]];then
  out="$(cd ../../target/witchui3/paired && pwd)"
  ref="$out/../v2/dist/WitchNotion WitchUI.app"
  new=current
  old=previous
fi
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
    WN_SHOT="$out/$old/$i.png" WN_JUMP="$i" "$ref/Contents/MacOS/witch-native"
    WN_SHOT="$out/$new/$i.png" WN_JUMP="$i" "../../dist/WitchNotion WitchUI.app/Contents/MacOS/witch-native"
    printf '%s ' "$i"
    "$out/check-pixels" "$out/$old/$i.png" "$out/$new/$i.png"
done
