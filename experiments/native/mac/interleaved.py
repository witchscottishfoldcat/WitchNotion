"""Extra test only: 150 edits with scroll and redraw before each input."""
from pathlib import Path
import csv, os, math, plistlib, subprocess, statistics, time
here=Path(__file__).resolve().parents[1]
root=here.parents[1]
out=root/'target/native/rev4'
target=out/'interleaved'
target.mkdir(exist_ok=True)
oldlib=Path(os.environ.get('WN_PREVIOUS_LIB',out/'previous.a'))
apps={'previous':(out/'base',oldlib,'WitchNotion Native Plus 3'),
      'plus':(here,root/'target/native/rust/release/libwitch_native.a','WitchNotion Native Plus 4')}
before='''        unsigned frames = view->frames;
        double before = now();'''
insert='''        if (k<150) {
            unsigned original=view->frames;
            double start=now();
            wn_scroll(view->editor,k%2?-64.:64.);
            [view invalidate];
            [view displayIfNeeded];
            if(original==view->frames)exit(6);
            printf("MOTION,%d,%.4f\\n",k,now()-start);
        }
'''
for name,(base,lib,_) in apps.items():
    text=(base/'mac/main.m').read_text()
    assert text.count(before)==1
    source=target/(name+'.m')
    source.write_text(text.replace(before,insert+before))
    subprocess.run(['clang','-O3','-fobjc-arc','-I'+str(base/'mac'),str(source),str(lib),
                    '-framework','QuartzCore','-framework','Cocoa','-framework','CoreText',
                    '-o',str(target/name)],check=True)
rows=[]
for rep in range(3):
    for name in (list(apps) if rep%2==0 else list(reversed(apps))):
        app=root/'dist'/(apps[name][2]+'.app')/'Contents/Info.plist'
        settings=plistlib.loads(app.read_bytes())['LSEnvironment']
        env=os.environ.copy()
        for flag in ['MallocSpaceEfficient','MallocMaxMagazines','MallocNanoZone']:
            env.pop(flag,None)
        log=target/(name+str(rep+1)+'.log')
        with log.open('w') as f:
            subprocess.run([str(target/name)],env={**env,**settings,'WN_PROBE':'2'},
                           stdout=f,stderr=subprocess.STDOUT,check=True,timeout=35)
        lines=list(csv.reader(log.read_text().splitlines()))
        assert ['OK'] in lines
        stats={r[1]:list(map(float,r[2:])) for r in lines if r and r[0]=='STAT'}
        def p95(kind):
            vals=sorted(float(r[-1]) for r in lines if r and r[0]==kind)
            assert len(vals)==150
            return vals[math.ceil(.95*len(vals))-1]
        row=[name,rep+1,p95('EDIT'),p95('MOTION'),round(stats['edited'][1]-stats['idle'][1],3),stats['verified'][3]]
        rows.append(row)
        print(row,flush=True)
        time.sleep(.35)
with (target/'data.csv').open('w') as f:
    w=csv.writer(f)
    w.writerow(['version','round','input_p95_ms','scroll_p95_ms','paired_cpu_ms','peak_MB'])
    w.writerows(rows)
for name in apps:
    print(name,[statistics.median(r[k] for r in rows if r[0]==name) for k in range(2,6)])
