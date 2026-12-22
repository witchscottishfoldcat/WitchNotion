// Compound structural changes have a single undo boundary. Moving a range
// never copies the intervening rows of a virtual document.
use super::*;
impl Cell {
    pub fn flags_at(&self, u: u32) -> u32 {
        self.runs
            .iter()
            .filter(|r| r.a <= u && u < r.b)
            .fold(0, |v, r| v | r.flags)
            & (1 | 2 | 4 | 8 | 16 | 32 | 256 | 512)
    }
}
impl Doc {
    pub fn end_run(&mut self) {
        self.run = None;
        self.typing_style = None;
    }
    pub fn toggle_style(&mut self, flag: u32) {
        self.run = None;
        let old = self
            .typing_style
            .unwrap_or_else(|| self.cell().flags_at(self.pos.u.saturating_sub(1)));
        self.typing_style = Some(old ^ flag);
    }
    pub fn type_run(&mut self, text: &str) {
        let pos = self.pos;
        let prev = self.run.take();
        let plain = self.origin.is_none()
            && pos.range().is_empty()
            && !text.is_empty()
            && !text.contains(['\n', '\r', '\t'])
            && !matches!(self.blocks[pos.b].kind, Rule | Picture);
        let old_kind = self.blocks[pos.b].kind;
        self.replace(text);
        if !plain
            || self.pos.b != pos.b
            || self.blocks[pos.b].kind != old_kind
            || self.pos.u != pos.u + units(text)
        {
            return;
        }
        self.join_edit(prev, 1);
    }
    pub fn erase(&mut self, forward: bool) {
        let prev = self.run.take();
        self.typing_style = None;
        let p = self.pos;
        let block = &self.blocks[p.b];
        if self.origin.is_none() && p.range().is_empty() {
            if !forward && p.u == 0 && block.list() && p.c > 0 && block.cells[p.c].depth == 0 {
                self.exit_item();
                return;
            }
            if !forward && p.u == 0 && p.c == 0 {
                if block.level > 0 {
                    self.nest(true);
                    return;
                }
                if matches!(
                    block.kind,
                    H1 | H2 | Heading(_) | Quote | Tasks | Numbers | Bullets | Code | Fold
                ) {
                    let mut rest = block.clone();
                    let mut first = rest.cells.remove(0);
                    first.role = None;
                    first.depth = 0;
                    first.checked = false;
                    let mut out = vec![Block {
                        uid: std::mem::take(&mut rest.uid),
                        ..Block::plain(first)
                    }];
                    if !rest.cells.is_empty() {
                        if rest.kind == Fold {
                            out.extend(rest.cells.into_iter().map(Block::plain))
                        } else {
                            rest.normalize_depth();
                            out.push(rest)
                        }
                    }
                    self.edit(p.b, 1, out, p);
                    return;
                }
            }
            if self.cell().step(p.u, forward) != p.u {
                self.remove(forward);
                self.join_edit(prev, if forward { 3 } else { 2 });
                return;
            }
        }
        self.remove(forward)
    }
    fn join_edit(&mut self, prev: Option<(u8, std::time::Instant)>, mode: u8) {
        let now = std::time::Instant::now();
        self.run = Some((mode, now));
        if !prev.is_some_and(|(kind, t)| mode == kind && now.duration_since(t).as_millis() < 850)
            || self.undo.len() < 2
        {
            return;
        }
        let last = self.undo.pop_back().unwrap();
        let before = self.undo.back_mut().unwrap();
        if before.to == last.from
            && before.after.is_none()
            && last.origin.is_none()
            && let (
                Change::Edit {
                    at: a, new: base, ..
                },
                Change::Edit {
                    at: b, new: next, ..
                },
            ) = (&mut before.op, &last.op)
            && a == b
            && base.len() == 1
            && next.len() == 1
        {
            before.to = last.to;
            if let Change::Edit { new, .. } = last.op {
                *base = new
            }
        } else {
            self.undo.push_back(last)
        }
    }
    pub fn mark_rows(&mut self, a: usize, b: usize) {
        self.end_run();
        let start = a.min(b);
        let end = a.max(b);
        let last = &self.blocks[end];
        let c = last.count() - 1;
        let u = units(&last.cells[c].s);
        self.select(
            Pos {
                b: start,
                ..Default::default()
            },
            Pos {
                b: end,
                c,
                u,
                anchor: u,
            },
        );
    }
    pub fn delete_group(
        &mut self,
        r: Range<usize>,
        peer: Option<(i64, crate::local::Delta, crate::local::Delta)>,
    ) {
        let remaining = self.blocks.len() - r.len();
        let at = r.start.min(remaining.saturating_sub(1));
        let new = if remaining == 0 {
            vec![Block::plain(Cell::default())]
        } else {
            vec![]
        };
        let mut change = Change::Edit {
            at: r.start,
            old: self.blocks.copy(r),
            new,
        };
        if let Some((id, old, new)) = peer {
            change = Change::Batch(vec![change, Change::Peer(id, Box::new([old, new]))]);
        }
        self.record(
            change,
            Pos {
                b: at,
                ..Default::default()
            },
        );
    }
    pub fn insert_after(&mut self, end: usize, level: u8) {
        self.edit(
            end,
            0,
            vec![Block {
                level,
                ..Block::plain(Cell::default())
            }],
            Pos {
                b: end,
                ..Default::default()
            },
        )
    }
    pub fn duplicate(&mut self, r: Range<usize>) {
        let mut copied = self.blocks.copy(r.clone());
        for b in &mut copied {
            b.uid = 0
        }
        self.edit(
            r.end,
            0,
            copied,
            Pos {
                b: r.end,
                ..Default::default()
            },
        )
    }
    pub fn relevel(&mut self, r: Range<usize>, level: u8) -> Option<Vec<Block>> {
        let delta = level as i16 - self.blocks.level(r.start) as i16;
        let mut rows = self.blocks.copy(r);
        for b in &mut rows {
            b.level = u8::try_from(b.level as i16 + delta).ok()?
        }
        Some(rows)
    }
    pub fn move_group(&mut self, r: Range<usize>, slot: usize, level: u8) -> bool {
        if slot > self.blocks.len() || (slot > r.start && slot < r.end) {
            return false;
        }
        let dest = if slot >= r.end { slot - r.len() } else { slot };
        let mut changes = vec![];
        if level != self.blocks.level(r.start) {
            let Some(new) = self.relevel(r.clone(), level) else {
                return false;
            };
            changes.push(Change::Edit {
                at: r.start,
                old: self.blocks.copy(r.clone()),
                new,
            });
        }
        if dest != r.start {
            changes.push(Change::Move(r.start, dest, r.len()))
        }
        if changes.is_empty() {
            return false;
        }
        self.record(
            Change::Batch(changes),
            Pos {
                b: dest,
                ..Default::default()
            },
        );
        true
    }
    pub fn column_drop(&mut self, r: Range<usize>, target: usize, left: bool) -> bool {
        if r.contains(&target) || self.blocks.subtree_end(target) != target + 1 {
            return false;
        }
        let Some(rows) = self.relevel(r.clone(), 0) else {
            return false;
        };
        let mut other = self.blocks[target].clone();
        let level = other.level;
        other.level = 0;
        let mut cells = if matches!(other.kind, Columns(_)) {
            if other.cells.len() >= 5 {
                return false;
            }
            other.cells
        } else {
            vec![Cell::from_blocks(vec![other])]
        };
        let at = if left { 0 } else { cells.len() };
        cells.insert(at, Cell::from_blocks(rows));
        let columns = Block {
            uid: 0,
            kind: Columns(cells.len() as u8),
            cells,
            level,
            open: true,
            extras: None,
        };
        let pos = if r.start < target {
            target - r.len()
        } else {
            target
        };
        self.record(
            Change::Batch(vec![
                Change::Edit {
                    at: target,
                    old: vec![self.blocks[target].clone()],
                    new: vec![columns],
                },
                Change::Edit {
                    at: r.start,
                    old: self.blocks.copy(r),
                    new: vec![],
                },
            ]),
            Pos {
                b: pos,
                c: at,
                ..Default::default()
            },
        );
        true
    }
    pub fn convert(&mut self, r: Range<usize>, kind: Kind) -> bool {
        let mut rows = self.blocks.copy(r.clone());
        if rows
            .iter()
            .any(|b| matches!(b.kind, Table | Picture | Rule | Columns(_) | Math))
        {
            return false;
        }
        let mut result = vec![];
        for b in &mut rows {
            let mut uid = b.uid;
            for mut c in b.cells.drain(..) {
                c.role = None;
                c.depth = 0;
                if kind != Tasks {
                    c.checked = false
                }
                let mut row = Block {
                    uid: std::mem::take(&mut uid),
                    kind,
                    level: b.level,
                    open: true,
                    ..Block::plain(c)
                };
                if kind == Fold {
                    row.cells.push(Cell::default())
                }
                result.push(row);
            }
        }
        self.edit(
            r.start,
            r.len(),
            result,
            Pos {
                b: r.start,
                ..Default::default()
            },
        );
        true
    }
}
impl Doc {
    pub fn link_id(&mut self, i: usize) -> u64 {
        let mut b = self.blocks[i].clone();
        if b.uid == 0 {
            b.uid = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos() as u64;
            self.blocks.splice(i, 1, &[b]);
        }
        self.blocks[i].uid
    }
    pub fn color_rows(&mut self, r: Range<usize>, color: u32, whole: bool) {
        let mut rows = self.blocks.copy(r.clone());
        for (i, b) in rows.iter_mut().enumerate() {
            for (j, cell) in b.cells.iter_mut().enumerate() {
                let part = if whole {
                    0..units(&cell.s)
                } else {
                    self.part(r.start + i, j).unwrap_or_default()
                };
                if part.is_empty() {
                    continue;
                }
                let mut kept = vec![];
                for mut run in cell.runs.drain(..) {
                    if run.color != 0 && run.b > part.start && run.a < part.end {
                        if run.a < part.start {
                            kept.push(Run {
                                b: part.start,
                                flags: 0,
                                ..run
                            })
                        }
                        if run.b > part.end {
                            kept.push(Run {
                                a: part.end,
                                flags: 0,
                                ..run
                            })
                        }
                        run.color = 0;
                    }
                    if run.flags != 0 || run.color != 0 {
                        kept.push(run)
                    }
                }
                if color != 0 {
                    kept.push(Run {
                        a: part.start,
                        b: part.end,
                        flags: 0,
                        color,
                    })
                }
                cell.runs = kept;
            }
        }
        let base = self.origin;
        self.edit(r.start, r.len(), rows, self.pos);
        self.origin = base;
        self.undo.back_mut().unwrap().after = base;
    }
}
