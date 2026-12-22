import os,sys,subprocess,csv,statistics,math,hashlib,json,pathlib,time
from pathlib import Path
def run(exe,mode,tag):
 key=exe+'-'+mode+'-'+str(tag)
 target=Path('results')/(key+'.log')
 out=Path('results/latest.json')
 out.unlink(missing_ok=True)
 with target.open('w') as f:
  try: p=subprocess.run(['./'+exe],stdout=f,stderr=subprocess.STDOUT,env={**os.environ,'MODE':mode,'OUT':str(out)},timeout=35)
  except subprocess.TimeoutExpired:print('TIMEOUT',key);return
 log=target.read_text().splitlines()
 if p.returncode or not 'OK' in log:
  print('fail',key,log[-8:],flush=True);return
 b=out.read_bytes();sig=hashlib.sha256(b).hexdigest()
 ref=Path('results/check.sha256')
 assert len(json.loads(b)['content'])==10000
 if ref.exists():assert ref.read_text()==sig
 else:ref.write_text(sig)
 lines=list(csv.reader(log))
 stats={r[1]:[float(t) for t in r[2:]] for r in lines if len(r)>2 and r[0]=='STAT'}
 edit=[float(r[-1]) for r in lines if r and r[0]=='EDIT']
 scroll=[float(r[-1]) for r in lines if r and r[0]=='SCROLL']
 assert len(edit)==150 and len(scroll)==80
 a=stats['idle']; e=stats['edited'];s=stats['scrolled']
 assert e[1]>a[1] and s[1]>e[1]
 p95=lambda vs:sorted(vs)[math.ceil(len(vs)*.95)-1]
 row=[key,stats['first'][0],a[2],e[2],s[2],s[3],e[4],e[1]-a[1],s[1]-e[1],statistics.median(edit),p95(edit),p95(scroll)]
 print(','.join(str(v) if type(v)==str else str(round(v,2)) for v in row),flush=True)
 with open('results/data.csv','a') as f:csv.writer(f).writerow(row)
if __name__=='__main__':
 if not Path('results/data.csv').exists():Path('results/data.csv').write_text('test,ready_ms,idle_MiB,edited_MiB,scrolled_MiB,peak_MiB,heap_MiB,edit_cpu_ms,scroll_cpu_ms,edit_p50_ms,edit_p95_ms,scroll_p95_ms\n')
 for a in sys.argv[1:]:run(*a.split(':'));time.sleep(.35)
