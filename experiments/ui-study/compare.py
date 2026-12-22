"""Alternate the installed Plus 4 and a split copy. Use the identical existing measurement driver."""
from pathlib import Path
import sys, statistics, hashlib, json
here = Path(__file__).resolve().parent
sys.path.insert(0, str(here.parent/'native'))
import bench
out = here.parents[1]/'target/ui-study'
apps = dict(original=bench.binary, split=out/'split.app/Contents/MacOS/witch-native')
rows = []
for variant, binary in apps.items():
    bench.folder = out/variant
    bench.folder.mkdir(exist_ok=True)
    bench.binary = binary
    lines = bench.capture('smoke.log', WN_SMOKE='1')
    assert sum(l.startswith('PASS ') for l in lines) == 41
    print(variant, binary.stat().st_size, hashlib.sha256(binary.read_bytes()).hexdigest(),flush=True)
for rep in range(4):
    for i in range(3):
        sc = (i+rep)%3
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
        result = dict(scenario=scenario, variant=variant)
        for key in list(rows[0])[3:]:
            result[key] = round(statistics.median(r[key] for r in sample),4)
        result['max_MB'] = max(r['peak_checked_MB'] for r in sample)
        for k in ('scroll_CPU_ms','edit_CPU_ms'):
            result['total_'+k] = round(sum(r[k] for r in sample),3)
        summary.append(result)
bench.write('summary.csv', summary)
print(json.dumps(summary[-2:],indent=2))
