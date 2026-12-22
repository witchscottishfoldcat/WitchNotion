"""Run from target/cg-compact after preparing both experiment trees."""
from pathlib import Path
import subprocess,shutil
here=Path.cwd()
older=here.parent/'cg-low'
dst=here/'all-code'
(dst/'results').mkdir(parents=True,exist_ok=True)
src=(older/'src/probe.rs').read_text()
src=src.replace('[11, 5000, 10000, 1000, 11]', '[11, 5009, 9969, 1009, 11]')
src=src.replace('[TARGETS[0] - 1, 4999, 9999, 999]', 'TARGETS[..4].iter().map(|n| n-1)')
src=src.replace('            assert!(\n                d.blocks()[i]', '            assert_eq!(d.blocks()[i].kind(),"codeBlock");\n            assert!(\n                d.blocks()[i]')
src=src.replace('    w.on_next_frame(move |w, c| {\n        let ms = now.', '    let handled=now.elapsed().as_secs_f64()*1000.;\n    w.on_next_frame(move |w, c| {\n        let ms = now.')
src=src.replace('        println!("OK");','        crate::lab::snap("exported");\n        println!("OK");')
src=src.replace('        println!("EDIT,','        println!("HANDLER,{round},{k},{handled:.5}");\n        println!("EDIT,')
assert 'HANDLER' in src and 'assert_eq!(d.blocks()[i].kind()' in src
(dst/'probe.rs').write_text(src)
for version,folder in [('base',older),('compact',here)]:
    alt=folder/'src/bin/cg_only_code'
    alt.mkdir(parents=True,exist_ok=False)
    try:
        for file in (folder/'src').iterdir():
            if file.is_file(): shutil.copy2(file,alt)
        (alt/'probe.rs').write_text(src)
        subprocess.run(['cargo','build','--release','--offline','--locked','--bin','cg_only_code','--features','code-probe'],cwd=folder,check=True)
        shutil.copy2(folder/'target/release/cg_only_code',dst/version)
    finally:
        shutil.rmtree(alt)
for i in range(1,4):
    order=['base','compact'] if i%2 else ['compact','base']
    subprocess.run(['python3',str(here/'run.py'),*[f'{v}:chunk:r{i}' for v in order]],cwd=dst,check=True)
