"""Build a disposable editor adapter. All generated code stays in target/ui-study."""
from pathlib import Path
import re, shutil
here = Path(__file__).resolve().parent
root = here.parents[1]
out = root/'target/ui-study'
src = here.parent/'native'
editor = out/'experiments/native'
shutil.copytree(src, editor, dirs_exist_ok=True, ignore=shutil.ignore_patterns('target', '__pycache__'))
(out/'src').mkdir(exist_ok=True)
for f in ('fixture.rs','session-plan.png'):
    shutil.copy(root/'src'/f,out/'src'/f)
def get(path):
    return (src/path).read_text()
def write(path, text):
    (editor/path).write_text(text)
write('Cargo.toml', get('Cargo.toml').replace('[dependencies]', '[dependencies]\nui-core-study={path="../../../../experiments/ui-study/core"}'))
m=get('src/model.rs')
build=m[m.index('        let mut i = 0;',m.index('impl Heights')):m.index('    pub fn hidden(&self, i:')]
m=m[:m.index('// Fenwick')]+'''use ui_core_study::Heights;
fn block_heights(d: &Blocks) -> Heights {
    let mut h = Heights::zeroed(d.len());
'''+build+m[m.index('#[derive(Clone, Copy, Debug, Default, PartialEq)]\npub struct Pos'):]
write('src/model.rs',m.replace('Heights::new(', 'block_heights('))
u=get('src/ui.rs')
u=u[:u.index('#[repr(C)]')]+'''pub use ui_core_study::Painter;
use ui_core_study::{Draw, Surface as Canvas};
const _: () = {
    assert!(std::mem::size_of::<Run>() == std::mem::size_of::<ui_core_study::Style>());
    assert!(std::mem::align_of::<Run>() == std::mem::align_of::<ui_core_study::Style>());
};
struct Surface(Canvas);
impl std::ops::Deref for Surface {
    type Target = Canvas;
    fn deref(&self) -> &Canvas { &self.0 }
}
impl Surface {
'''+u[u.index('    fn icon('):u.index('    fn inside(')]+'}\n'+u[u.index('const FORMAT'):]
u=u.replace('Surface { ctx, paint, x, y };', 'Surface(Canvas { ctx, paint, x, y });')
u=re.sub(r'(styles: [\w.]+\.as_ptr\(\)),',r'\1.cast(),',u)
write('src/ui.rs',u)
