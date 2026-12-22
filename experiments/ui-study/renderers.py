"""Isolate the existing paint functions with the fixture bitmap and editor shell removed."""
from pathlib import Path
base=Path(__file__).resolve().parent
native=base.parent/'native'
out=base.parents[1]/'target/ui-study'
out.mkdir(parents=True,exist_ok=True)
header=(native/'native.h').read_text()
header=header[:header.index('typedef struct {\n    float x, y, h;')].replace('typedef struct Wn Wn;','')
header+='''
void *queue_new(void);
void queue_free(void *);
uint32_t queue_frame(void *,void *,Painter,float,float,float,float,float,int);
#ifdef __cplusplus
}
#endif
'''
(out/'queue.h').write_text(header)
m=(native/'mac/main.m').read_text()
m=m[m.index('#include "../native.h"'):m.index('static CGImageRef diagram(')]+m[m.index('typedef struct {\n    CGContextRef ctx;'):m.index('static void paint(')]+m[m.index('static void memory('):m.index('@interface Paper')]
m=m[:m.index('            } else\n                CGContextDrawImage')]+ '            }\n'+m[m.index('            CGContextRestoreGState(c);', m.index('scaledDiagram(')):]
w=(native/'windows/main.cpp').read_text()
w=w[:w.index('    void frame(')].replace('    Wn *e = wn_new();','').replace('        wn_free(e);','')
w=w[:w.index('        canvas->CreateBitmap(D2D1::SizeU(1120')]+w[w.index('        return true;',w.index('wn_image()')):]+'};\n'
for name,source in [('raster.h',m),('d2d.h',w)]:
    assert 'wn_' not in source and 'Wn *' not in source
    (out/name).write_text(source.replace('../native.h','queue.h'))
