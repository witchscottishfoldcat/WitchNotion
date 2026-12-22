"""Native macOS interactive-window measurements, reported in decimal MB."""
import plistlib, os, csv, math, subprocess, statistics
from pathlib import Path
from time import sleep

base = Path(__file__).resolve().parents[2]
folder = base / 'target/native/rev4/results'
folder.mkdir(exist_ok=True,parents=True)
binary = base / 'dist/WitchNotion Native Plus 4.app/Contents/MacOS/witch-native'
names = ['normal', 'mixed', 'code']
def capture(filename, app_settings=True, **kw):
    log = folder / filename
    # Mirror the allocator setting of this exact bundle when invoking
    # its Mach-O directly instead of launching with Launch Services.
    plist=plistlib.loads((binary.parents[1]/"Info.plist").read_bytes()) if app_settings else {}
    settings=plist.get("LSEnvironment",{})
    env=os.environ.copy()
    for key in ("MallocSpaceEfficient","MallocMaxMagazines","MallocNanoZone"):
        env.pop(key,None)
        if key in settings:
            env[key]=settings[key]
    with log.open('w') as stream:
        subprocess.run([str(binary)], env={**env, **kw}, check=True,
                       stdout=stream, stderr=subprocess.STDOUT, timeout=20)
    return log.read_text().splitlines()

def measure(scenario,rep,app_settings=True):
    name = names[scenario]
    data = capture(f'{name}-{rep}.log', app_settings=app_settings,WN_PROBE=str(scenario))
    assert data[-1]=='OK'
    rows = list(csv.reader(data))
    stats={r[1]:list(map(float,r[2:])) for r in rows if r and r[0]=='STAT'}
    edits=[float(r[-1]) for r in rows if r and r[0]=='EDIT']
    callbacks=[float(r[2]) for r in rows if r and r[0]=='EDIT']
    scrolls=[float(r[-1]) for r in rows if r and r[0]=='SCROLL']
    assert len(edits)==150 and len(scrolls)==80
    def p95(v):
        return sorted(v)[math.ceil(.95*len(v))-1]
    a,e,s=stats['idle'],stats['edited'],stats['scrolled']
    def cpu(x,y):
        return round(100*(y[1]-x[1])/(y[0]-x[0]),3)
    row = dict(scenario=name,run=rep,first_ms=stats['first'][0],idle_MB=a[2],
               first30_MB=stats['first30'][2],edited_MB=e[2],scrolled_MB=s[2],
               peak_MB=s[3],peak_checked_MB=stats['verified'][3],
               edit_CPU_ms=round(e[1]-a[1],3),scroll_CPU_ms=round(s[1]-e[1],3),
               edit_percent=cpu(a,e),scroll_percent=cpu(e,s),
               handler_p95_ms=p95(callbacks),paint_p50_ms=statistics.median(edits),
               paint_p95_ms=p95(edits),scroll_p95_ms=p95(scrolls))
    print(name,rep,'peak',s[3],'CPU',row['edit_CPU_ms'],row['scroll_CPU_ms'],'P95',p95(edits),flush=True)
    return row
def write(filename,rows):
    with (folder/filename).open('w',newline='') as f:
        w=csv.DictWriter(f,rows[0].keys())
        w.writeheader()
        w.writerows(rows)
if __name__=='__main__':
    smoke=capture('smoke.log',WN_SMOKE='1')
    assert sum(l.startswith('PASS') for l in smoke)==41
    records=[]
    for rep in range(3):
        for i in range(3):
            records.append(measure((i+rep)%3,rep+1))
            sleep(.3)
    write('raw.csv',records)
    summary=[]
    for group in names:
        runs=[r for r in records if r['scenario']==group]
        row={'scenario':group}
        for metric in list(runs[0])[2:]:
            row[metric]=statistics.median(r[metric] for r in runs)
        row['worst_MB']=max(r['peak_checked_MB'] for r in runs)
        summary.append(row)
    write('summary.csv',summary)
    for i in (1,11,5000,10000):
        capture(f'shot-{i}.log',WN_SHOT=str(folder/f'{i}.png'),WN_JUMP=str(i))
