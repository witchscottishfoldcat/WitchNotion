"""Use Plus 4's own long-scroll probe, with each release library in turn."""
from pathlib import Path
import os, subprocess
here=Path(__file__).resolve().parent
out=here.parents[1]/'target/ui-study'
base=here.parent/'native'
src=(base/'mac/long-scroll.sh').read_text()
script=src[src.index("from pathlib import Path"):src.index('\nPY\n')]
subprocess.run(['python3','-',str(out)],input=script,text=True,cwd=base,check=True)
for key,path in [('split',out),('original',out.parent/'native')]:
    lib=path/'rust/release/libwitch_native.a'
    binary=out/key/'long'
    subprocess.run(['clang','-Imac','-O3','-fobjc-arc',str(out/'long.m'),str(lib),'-framework','QuartzCore','-framework','Cocoa','-framework','CoreText','-o',str(binary)],cwd=base,check=True)
env=dict(os.environ,MallocSpaceEfficient='1',MallocMaxMagazines='1',MallocNanoZone='0',WN_PROBE='2')
for idx,key in enumerate(['split','original','original','split']):
    f=out/key/f'long-{idx}.log'
    with f.open('w') as fd:
        subprocess.run([str(f.parent/'long')],env=env,stdout=fd,check=True,timeout=70)
    s=f.read_text()
    assert s.count('SCROLL,')==2200 and s.strip().endswith('OK') and 'OFFSET_END,0.0' in s
    print(key,idx,s.splitlines()[-2],flush=True)
