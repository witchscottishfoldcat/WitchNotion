import csv, math, statistics
from pathlib import Path
def summarize(folder, version, scenario, rep):
    label = version+'-chunk-r'+str(rep)
    log = list(csv.reader((folder/(label+'.log')).open()))
    if not log or log[-1]!=['OK']:
        raise ValueError(label+' incomplete')
    stats={r[1]:[float(t) for t in r[2:]] for r in log if r and r[0]=='STAT'}
    a,e,s = (stats[name] for name in ['idle','edited','scrolled'])
    edit=[float(r[-1]) for r in log if r and r[0]=='EDIT']
    code=[float(r[-1]) for r in log if r and r[0]=='EDIT' and r[1] in ('0','4')]
    scroll=[float(r[-1]) for r in log if r and r[0]=='SCROLL']
    assert len(edit)==150 and len(scroll)==80 and len(code)==60
    assert any(r['test']==label for r in csv.DictReader((folder/'data.csv').open()))
    p95=lambda vs: sorted(vs)[math.ceil(len(vs)*.95)-1]
    MB=lambda val:round(val*1.048576,4)
    return dict(scenario=scenario,version=version,run=rep,first_ms=stats['first'][0],
        idle_MB=MB(a[2]),after_first_30_MB=MB(stats['e1'][2]),edited_MB=MB(e[2]),scrolled_MB=MB(s[2]),
        peak_MB=MB(s[3]),peak_including_export_MB=MB(stats['exported'][3]) if 'exported' in stats else '',
        edit_cpu_ms=round(e[1]-a[1],3),scroll_cpu_ms=round(s[1]-e[1],3),
        edit_cpu_percent=round(100*(e[1]-a[1])/(e[0]-a[0]),3),
        scroll_cpu_percent=round(100*(s[1]-e[1])/(s[0]-e[0]),3),
        edit_median_ms=statistics.median(edit),edit_p95_ms=p95(edit),first_last_p95_ms=p95(code),
        scroll_p95_ms=p95(scroll))
groups={}
for scenario, folder in [('normal','results'),('code','code-run/results')]:
    for ver in ['base','compact']:
        group=scenario+'_'+ver
        groups[group]=[summarize(Path(folder),ver,scenario,i) for i in range(1,6)]
rows=sum(groups.values(),[])
with open('raw.csv','w') as f:
    writer=csv.DictWriter(f,rows[0].keys())
    writer.writeheader()
    writer.writerows(rows)
with open('summary.csv','w') as f:
    writer=csv.writer(f)
    writer.writerow(['metric',*groups])
    for key in list(rows[0])[3:]:
        writer.writerow([key,*[round(statistics.median(r[key] for r in g),3) if g[0][key]!='' else '' for g in groups.values()]])
    for key in ('peak_MB','peak_including_export_MB'):
        writer.writerow(['max_'+key,*[max(r[key] for r in g) for g in groups.values()]])
print(Path('summary.csv').read_text())
folder=Path('all-code/results')
from statistics import median
def code_run(v,i):
    r=summarize(folder,v,'all-code',i)
    data=list(csv.reader((folder/f'{v}-chunk-r{i}.log').open()))
    vs=[float(x[-1]) for x in data if x and x[0]=='HANDLER']
    assert len(vs)==150
    r['handle_p50_ms']=median(vs)
    r['handle_p95_ms']=sorted(vs)[142]
    r['handle_max_ms']=max(vs)
    return r
groups={v:[code_run(v,i) for i in range(1,4)] for v in ['base','compact']}
with open('all-code/raw.csv','w') as f:
    writer=csv.DictWriter(f,groups['base'][0].keys())
    writer.writeheader()
    writer.writerows(sum(groups.values(),[]))
with open('all-code/summary.csv','w') as f:
    writer=csv.writer(f)
    writer.writerow(['metric',*groups])
    for key in list(groups['base'][0])[3:]:
        writer.writerow([key,*[round(median(r[key] for r in g),4) for g in groups.values()]])
    for key in ('peak_MB','peak_including_export_MB'):
        writer.writerow(['max_'+key,*[max(r[key] for r in g) for g in groups.values()]])
print(Path('all-code/summary.csv').read_text())
with open('latency.csv','w') as f:
    w=csv.writer(f)
    w.writerow(['scenario','version','samples','avg_ms','p50_ms','p95_ms','worst_ms','above_15ms'])
    for folder in ['results','code-run/results','all-code/results']:
        for v in ['base','compact']:
            vals=sorted(float(row[-1]) for file in Path(folder).glob(v+'-chunk-r[1-5].log') for row in csv.reader(file.open()) if row and row[0]=='EDIT')
            w.writerow([folder,v,len(vals),round(statistics.mean(vals),4),median(vals),vals[math.ceil(.95*len(vals))-1],max(vals),sum(t>15 for t in vals)])
print(Path('latency.csv').read_text())
