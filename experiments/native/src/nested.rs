// A grid cell can own a complete structured document. Editing reuses the same
// commands, viewport and text input path. The outer history receives one
// replacement on return. Immutable nested trees are shared through Rc.
use super::*;
use Kind::*;
use std::rc::Rc;
pub(crate) struct Parent {
    pub(super) doc: Doc,
    pub(super) original: Vec<Block>,
    pub label: String,
}
impl Cell {
    pub fn from_blocks(blocks: Vec<Block>) -> Self {
        if blocks.len() == 1 && blocks[0].kind == P && blocks[0].level == 0 {
            return blocks[0].cells[0].clone();
        }
        let mut result = Cell::default();
        for (n, b) in blocks.iter().enumerate() {
            if n > 0 {
                result.s.to_mut().push('\n')
            }
            for (i, c) in b.cells.iter().take(b.count()).enumerate() {
                if i > 0 {
                    result
                        .s
                        .to_mut()
                        .push(if b.cols() > 1 && !i.is_multiple_of(b.cols()) {
                            '\t'
                        } else {
                            '\n'
                        })
                }
                result
                    .s
                    .to_mut()
                    .push_str(&"  ".repeat((b.level as usize + c.depth as usize).min(12)));
                match b.kind {
                    Tasks => result
                        .s
                        .to_mut()
                        .push_str(if c.checked { "☑ " } else { "☐ " }),
                    Bullets => result.s.to_mut().push_str("• "),
                    Numbers => result.s.to_mut().push_str(&format!("{}. ", i + 1)),
                    Rule => result.s.to_mut().push_str("─────"),
                    Picture => result.s.to_mut().push_str("▧ 图片"),
                    Quote => result.s.to_mut().push_str("│ "),
                    Fold => result.s.to_mut().push_str(if b.open { "▾ " } else { "▸ " }),
                    _ => {}
                }
                let start = units(&result.s);
                result.append(c);
                let style = match b.kind {
                    H1 | H2 | Heading(_) => 1,
                    Code => 4,
                    _ => 0,
                };
                if style != 0 && !c.s.is_empty() {
                    result.format(start, units(&result.s), style);
                }
            }
        }
        result.content = Some(Rc::new(blocks));
        result
    }
}
impl Wn {
    pub fn enter_cell(&mut self) -> bool {
        if self.d.origin.is_some() {
            return false;
        }
        let p = self.d.pos;
        let b = &self.d.blocks[p.b];
        if !matches!(b.kind, Table | Columns(_)) {
            return false;
        }
        let label = if b.kind == Table {
            format!(
                "表格 · 第 {} 行，第 {} 列",
                p.c / b.cols() + 1,
                p.c % b.cols() + 1
            )
        } else {
            format!("分栏 · 第 {} 栏", p.c + 1)
        };
        let cell = &b.cells[p.c];
        let original = cell
            .content
            .as_ref()
            .map_or_else(|| vec![Block::plain(cell.clone())], |c| c.as_ref().clone());
        let mut doc = Doc::from_blocks(store::Blocks::owned(original.clone()));
        if cell.content.is_some() {
            let mut start = 0;
            for (i, item) in original.iter().enumerate() {
                let mut cursor = 0;
                for (j, c) in item.cells.iter().take(item.count()).enumerate() {
                    let count = units(&c.s);
                    let end = start + count;
                    if p.u <= end {
                        let u = c.snap(p.u.saturating_sub(start));
                        doc.jump(i);
                        if doc.pos.b == i {
                            doc.pos = Pos {
                                b: i,
                                c: j,
                                u,
                                anchor: u,
                            }
                        }
                        break;
                    }
                    cursor += 1;
                    start = end + 1;
                }
                if cursor < item.count() {
                    break;
                }
            }
        } else {
            doc.pos = Pos { b: 0, c: 0, ..p };
        }
        let parent = std::mem::replace(&mut self.d, doc);
        self.parents.push(Parent {
            doc: parent,
            original,
            label,
        });
        self.reset_transient();
        true
    }
    pub fn leave_cell(&mut self) {
        self.finish();
        let Some(parent) = self.parents.pop() else {
            return;
        };
        let nested = std::mem::replace(&mut self.d, parent.doc);
        let edited = nested.blocks.copy(0..nested.blocks.len());
        if parent.original != edited {
            let mut p = self.d.pos;
            let mut b = self.d.blocks[p.b].clone();
            b.cells[p.c] = Cell::from_blocks(edited);
            p.u = 0;
            p.anchor = 0;
            self.d.edit(p.b, 1, vec![b], p);
        }
        self.reset_transient();
    }
    fn reset_transient(&mut self) {
        self.boxes = None;
        self.selecting = false;
        self.drag = None;
        self.menu = false;
        self.mark = None;
        self.editing_url = None;
        self.resize = None;
        self.d.follow = true;
    }
}
