use crate::model::*;
use Kind::*;
// Inclusive row/column bounds. Covered slots remain addressable for undo.
pub type Rect = [usize; 4];
fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}
pub fn contains(r: Rect, c: usize, n: usize) -> bool {
    (r[0]..=r[2]).contains(&(c / n)) && (r[1]..=r[3]).contains(&(c % n))
}
impl Block {
    pub fn merged(&self) -> &[Rect] {
        self.extras.as_ref().map_or(&[], |e| e.merges.as_slice())
    }
    pub fn span(&self, c: usize) -> Rect {
        let n = self.cols();
        self.merged()
            .iter()
            .copied()
            .find(|r| contains(*r, c, n))
            .unwrap_or([c / n, c % n, c / n, c % n])
    }
    pub fn master(&self, c: usize) -> usize {
        let r = self.span(c);
        r[0] * self.cols() + r[1]
    }
    pub fn adjust_merges(&mut self, op: usize, pos: usize) {
        let Some(extra) = &mut self.extras else {
            return;
        };
        let axis = usize::from(op >= 2);
        extra.merges.retain_mut(|r| {
            if op.is_multiple_of(2) {
                if pos < r[axis] {
                    r[axis] += 1
                }
                if pos < r[axis + 2] {
                    r[axis + 2] += 1
                }
            } else {
                if pos == r[axis] && pos == r[axis + 2] {
                    return false;
                }
                if pos < r[axis] {
                    r[axis] -= 1
                }
                if pos <= r[axis + 2] {
                    r[axis + 2] -= 1
                }
            }
            r[0] != r[2] || r[1] != r[3]
        });
    }
}
impl Doc {
    pub fn rect(&self) -> Option<Rect> {
        let a = self.origin?;
        let b = self.pos;
        if a.b != b.b || self.blocks[a.b].kind != Table {
            return None;
        }
        let block = &self.blocks[a.b];
        let mut r = block.span(a.c);
        let extend = |t: Rect, r: &mut Rect| {
            r[0] = r[0].min(t[0]);
            r[1] = r[1].min(t[1]);
            r[2] = r[2].max(t[2]);
            r[3] = r[3].max(t[3]);
        };
        extend(block.span(b.c), &mut r);
        loop {
            let old = r;
            for &t in block.merged() {
                if overlaps(t, r) {
                    extend(t, &mut r)
                }
            }
            if old == r {
                return Some(r);
            }
        }
    }
    pub fn merge(&mut self) {
        let mut p = self.pos;
        let mut b = self.blocks[p.b].clone();
        if b.kind != Table {
            return;
        }
        let r = self.rect().unwrap_or_else(|| b.span(p.c));
        let n = b.cols();
        if r[0] == r[2] && r[1] == r[3] {
            return;
        }
        p.c = r[0] * n + r[1];
        p.u = 0;
        p.anchor = 0;
        let widths = b.widths();
        let split = b.merged().contains(&r);
        if !split {
            let mut cells = vec![];
            for (i, c) in b.cells.iter_mut().enumerate() {
                if contains(r, i, n) && (!c.s.is_empty() || c.content.is_some()) {
                    cells.push(std::mem::take(c))
                }
            }
            b.cells[p.c] = if cells.iter().any(|c| c.content.is_some()) {
                let mut blocks = vec![];
                for mut c in cells {
                    if let Some(nodes) = c.content.take() {
                        blocks.extend(nodes.iter().cloned())
                    } else {
                        blocks.push(Block::plain(c))
                    }
                }
                Cell::from_blocks(blocks)
            } else {
                let mut content = Cell::default();
                for c in cells {
                    if !content.s.is_empty() {
                        content.s.to_mut().push('\n')
                    }
                    content.append(&c)
                }
                content
            };
        }
        let e = b.extras.get_or_insert_with(Default::default);
        e.widths = widths;
        e.merges.retain(|t| !overlaps(r, *t));
        if !split {
            e.merges.push(r)
        }
        self.edit(p.b, 1, vec![b], p)
    }
    pub fn fill_rect(&mut self, r: Rect, text: &str) {
        let mut p = self.pos;
        let mut block = self.blocks[p.b].clone();
        let n = block.cols();
        let rows: Vec<Vec<_>> = text.split('\n').map(|s| s.split('\t').collect()).collect();
        for i in 0..block.count() {
            if contains(r, i, n) && block.master(i) == i {
                let line = &rows[(i / n - r[0]) % rows.len()];
                block.cells[i] = Cell {
                    s: line[(i % n - r[1]) % line.len()].to_owned().into(),
                    ..Default::default()
                }
            }
        }
        p.c = r[0] * n + r[1];
        p.u = units(&block.cells[p.c].s);
        p.anchor = p.u;
        self.edit(p.b, 1, vec![block], p)
    }
}
