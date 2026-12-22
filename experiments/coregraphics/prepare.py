"""Build in a fresh copy, leaving the original Metal editor and source intact."""
from pathlib import Path
import subprocess,shutil,json,sys
here=Path(__file__).resolve().parent
root=here.parents[1]
dst=root/'target/c-interactive'
def prepare():
    dst.mkdir(exist_ok=True,parents=True)
    meta=json.loads(subprocess.check_output(['cargo','metadata','--locked','--format-version=1','--filter-platform','aarch64-apple-darwin'],cwd=root))
    pkg=next(v for v in meta['packages'] if v['name']=='gpui_platform_macos' and v['version']=='0.3.0')
    mac=Path(pkg['manifest_path']).parent
    for name,source in [('platform',mac),('src',root/'src'),('vendor',root/'vendor')]:
        shutil.copytree(source,dst/name,dirs_exist_ok=True,symlinks=False)
    for name in ('Cargo.toml','Cargo.lock'):shutil.copy2(root/name,dst/name)
    for file,folder in [('editor.patch',dst),('macos.patch',dst/'platform')]:
        subprocess.run(['patch','-p1','-f','-i',str(here/file)],cwd=folder,check=True)
    for name,folder in [('renderer.rs','platform/src'),('lab.rs','src'),('build.rs','.')]:
        shutil.copy2(here/name,dst/folder/name)
    print(dst)
if __name__=='__main__':
    if sys.platform!='darwin':raise SystemExit('macOS only')
    prepare()
