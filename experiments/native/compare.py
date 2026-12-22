"""Compare the two app bundles with the same visible caret and non-activating probe policy."""
import csv
import os
import statistics
from pathlib import Path
import bench

root = bench.base
target = bench.folder.parent / 'paired'
target.mkdir(exist_ok=True, parents=True)
variants = {
    'previous':root / 'dist/WitchNotion Native Plus 3.app/Contents/MacOS/witch-native',
    'plus':bench.binary,
}
rows = []
for rep in range(3):
    for i in range(3):
        scenario = (i + rep) % 3
        order = list(variants)
        # Rotate within each workload to distribute run order.
        k = (rep + scenario) % 2
        for version in order[k:] + order[:k]:
            bench.folder = target / version
            bench.folder.mkdir(exist_ok=True)
            bench.binary = variants[version]
            vals = bench.measure(scenario, rep+1, app_settings=True)
            rows.append(dict(version=version, **vals))
            bench.write('../raw.csv',rows)
            bench.sleep(.35)

bench.folder = target
summary = []
for name in bench.names:
    for version in variants:
        group = [r for r in rows if (r['version'],r['scenario']) == (version,name)]
        entry = {'scenario':name, 'version':version}
        for key in list(group[0])[3:]:
            entry[key] = statistics.median(r[key] for r in group)
        entry['max_MB'] = max(r['peak_checked_MB'] for r in group)
        summary.append(entry)
bench.write('summary.csv',summary)
print((target/'summary.csv').read_text(),flush=True)
