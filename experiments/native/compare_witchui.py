"""Alternate the installed Plus 4 and the WitchUI editor. Use the identical existing measurement driver."""
from pathlib import Path
import sys, statistics, hashlib, json
here = Path(__file__).resolve().parent
sys.path.insert(0, str(here))
import bench
out = here.parents[1]/'target/witchui/paired'
apps = dict(original=bench.binary, witchui=bench.base/'dist/WitchNotion WitchUI.app/Contents/MacOS/witch-native')
if "--final" in sys.argv:
    out = out.parent/"final"
code_only = '--code-only' in sys.argv
if code_only:
    out = out.parent/'code-only'
phase2 = '--phase2' in sys.argv
if phase2:
    out = here.parents[1]/'target/witchui2'/("final" if "--final" in sys.argv else "paired")
    apps = dict(previous=out.parent/'reference/Contents/MacOS/witch-native', current=apps['witchui'])
if '--phase3' in sys.argv:
    out = here.parents[1]/'target/witchui3/paired'
    apps = dict(previous=out.parent/'v2/dist/WitchNotion WitchUI.app/Contents/MacOS/witch-native', current=apps['witchui'])
rows = []
for variant, binary in apps.items():
    bench.folder = out/variant
    bench.folder.mkdir(parents=True, exist_ok=True)
    bench.binary = binary
    lines = bench.capture('smoke.log', WN_SMOKE='1')
    assert sum(l.startswith('PASS ') for l in lines) == 41
    print(variant, binary.stat().st_size, hashlib.sha256(binary.read_bytes()).hexdigest(),flush=True)
for rep in range(12 if code_only else (4 if "--final" in sys.argv else 10)):
    for i in range(3):
        sc = (i+rep)%3
        if code_only and sc != 2:
            continue
        order = list(apps) if (rep+sc)%2 == 0 else list(apps)[::-1]
        for variant in order:
            bench.folder = out/variant
            bench.binary = apps[variant]
            print(variant, end=' ')
            rows.append(dict(variant=variant, **bench.measure(sc,rep+1)))
            bench.folder = out
            bench.write('raw.csv',rows)
summary=[]
for scenario in [*bench.names,'all']:
    for variant in apps:
        sample = [r for r in rows if r['variant']==variant and scenario in (r['scenario'],'all')]
        if not sample: continue
        result = dict(scenario=scenario, variant=variant)
        for key in list(rows[0])[3:]:
            result[key] = round(statistics.median(r[key] for r in sample),4)
        result['max_MB'] = max(r['peak_checked_MB'] for r in sample)
        for k in ('scroll_CPU_ms','edit_CPU_ms'):
            result['total_'+k] = round(sum(r[k] for r in sample),3)
        summary.append(result)
bench.write('summary.csv', summary)
print(json.dumps(summary[-2:],indent=2))
