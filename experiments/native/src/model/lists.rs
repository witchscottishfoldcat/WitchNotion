// Cells in one list form a preorder tree. A list operation affects the whole
// selected forest, including the children of its final item.
use super::*;
impl Block {
    pub fn list(&self) -> bool {
        matches!(self.kind, Tasks | Bullets | Numbers)
    }
    pub fn marker_width(&self, c: usize) -> f32 {
        let numbered = self.cells[c].role.unwrap_or(self.kind) == Numbers;
        if numbered && self.count() >= 10 {
            30. + 10. * self.count().ilog10() as f32
        } else {
            30.
        }
    }
    pub fn item_end(&self, i: usize) -> usize {
        let mut end = i + 1;
        while end < self.cells.len() && self.cells[end].depth > self.cells[i].depth {
            end += 1
        }
        end
    }
    pub(super) fn normalize_depth(&mut self) {
        let mut max = 0;
        for cell in &mut self.cells {
            cell.depth = cell.depth.min(max);
            max = (cell.depth + 1).min(8);
        }
    }
}
impl Doc {
    fn edit_list(&mut self, at: usize, b: Block, p: Pos, origin: Option<Pos>) {
        self.edit(at, 1, vec![b], p);
        self.origin = origin;
        self.undo.back_mut().unwrap().after = origin;
    }
    pub fn indent(&mut self, back: bool) {
        let (a, b) = self.bounds();
        if a.b != b.b {
            return;
        }
        let mut list = self.blocks[a.b].clone();
        let depth = list.cells[a.c..=b.c].iter().map(|c| c.depth).min().unwrap();
        if a.c == 0 || back && depth == 0 || !back && depth > list.cells[a.c - 1].depth {
            return;
        }
        let mut end = b.c + 1;
        while end < list.cells.len() && list.cells[end].depth > depth {
            end += 1
        }
        let rows = &mut list.cells[a.c..end];
        if rows
            .iter()
            .any(|c| c.depth < depth || !back && c.depth >= 8)
        {
            return;
        }
        for c in rows {
            c.depth = if back { c.depth - 1 } else { c.depth + 1 }
        }
        // Promotion ends the parent's subtree. Siblings left behind should
        // keep their parent, not become children of the promoted item.
        let mut until = end;
        if back && list.list() {
            while until < list.count() && list.cells[until].depth >= depth {
                until += 1
            }
            list.cells[a.c..until].rotate_left(end - a.c);
        }
        list.normalize_depth();
        let map = |p: Pos| Pos {
            c: p.c + until - end,
            ..p
        };
        self.edit_list(a.b, list, map(self.pos), self.origin.map(map))
    }
    #[cfg(feature = "local")]
    pub fn move_item(&mut self, down: bool) -> bool {
        let (a, b) = self.bounds();
        let row = &self.blocks[a.b];
        if a.b != b.b || !row.list() || row.count() == 1 {
            return false;
        }
        let depth = row.cells[a.c].depth;
        let mut end = b.c + 1;
        while end < row.count() && row.cells[end].depth > depth {
            end += 1
        }
        if row.cells[a.c..end].iter().any(|c| c.depth < depth) {
            return true;
        }
        let mut list = row.clone();
        let shift = if down {
            if end >= list.count() || list.cells[end].depth != depth {
                return true;
            }
            let dest = list.item_end(end);
            list.cells[a.c..dest].rotate_left(end - a.c);
            (dest - end) as isize
        } else {
            if a.c == 0 {
                return true;
            }
            let mut prev = a.c - 1;
            while prev > 0 && list.cells[prev].depth > depth {
                prev -= 1
            }
            if list.cells[prev].depth != depth {
                return true;
            }
            list.cells[prev..end].rotate_right(end - a.c);
            -((a.c - prev) as isize)
        };
        let moved = |p: Pos| Pos {
            c: p.c.saturating_add_signed(shift),
            ..p
        };
        self.edit_list(a.b, list, moved(self.pos), self.origin.map(moved));
        true
    }
    pub fn exit_item(&mut self) {
        let p = self.pos;
        let mut list = self.blocks[p.b].clone();
        let mut tail = list.cells.split_off(p.c);
        let mut cell = tail.remove(0);
        cell.role = None;
        cell.depth = 0;
        cell.checked = false;
        let mut parts = vec![];
        let level = list.level;
        let kind = list.kind;
        let uid = if list.cells.is_empty() {
            list.uid
        } else {
            parts.push(list);
            0
        };
        let at = p.b + parts.len();
        parts.push(Block {
            uid,
            level,
            ..Block::plain(cell)
        });
        if !tail.is_empty() {
            let mut rest = Block {
                uid: 0,
                kind,
                cells: tail,
                level,
                open: false,
                extras: None,
            };
            rest.normalize_depth();
            parts.push(rest);
        }
        self.edit(
            p.b,
            1,
            parts,
            Pos {
                b: at,
                ..Default::default()
            },
        )
    }
    pub fn indent_span(&mut self, back: bool) {
        let (a, b) = self.bounds();
        if a.b == b.b {
            return;
        }
        let mut end = b.b + 1;
        let depth = self.blocks.level(a.b);
        if back && depth == 0 || !back && (a.b == 0 || self.blocks.level(a.b - 1) < depth) {
            return;
        }
        while end < self.blocks.len() && self.blocks.level(end) > depth {
            end += 1
        }
        let mut rows = self.blocks.copy(a.b..end);
        if rows
            .iter()
            .any(|r| r.level < depth || !back && r.level == u8::MAX)
        {
            return;
        }
        for row in &mut rows {
            row.level = if back { row.level - 1 } else { row.level + 1 }
        }
        let origin = self.origin;
        self.edit(a.b, rows.len(), rows, self.pos);
        self.origin = origin;
        self.undo.back_mut().unwrap().after = origin;
    }
}

#[cfg(feature = "local")]
impl Doc {
    pub fn item_action(&mut self, action: usize) {
        let p = self.pos;
        let mut list = self.blocks[p.b].clone();
        if !list.list() {
            return;
        }
        let end = list.item_end(p.c);
        let mut at = end;
        match action {
            0 => list.cells.insert(
                end,
                Cell {
                    depth: list.cells[p.c].depth,
                    role: list.cells[p.c].role,
                    ..Default::default()
                },
            ),
            1 => {
                let rows = list.cells[p.c..end].to_vec();
                list.cells.splice(end..end, rows);
            }
            2 | 3 => {
                self.move_item(action == 3);
                return;
            }
            4 | 5 => {
                self.indent(action == 5);
                return;
            }
            6 => {
                list.cells.drain(p.c..end);
                if list.cells.is_empty() {
                    list = Block {
                        level: list.level,
                        uid: list.uid,
                        ..Block::plain(Cell::default())
                    }
                }
                at = p.c.min(list.cells.len() - 1);
            }
            _ => return,
        }
        self.edit(
            p.b,
            1,
            vec![list],
            Pos {
                b: p.b,
                c: at,
                ..Default::default()
            },
        )
    }
    pub fn drop_item(&mut self, slot: usize, level: u8) {
        let p = self.pos;
        let mut list = self.blocks[p.b].clone();
        if !list.list() || slot > list.count() {
            return;
        }
        let end = list.item_end(p.c);
        if (p.c + 1..end).contains(&slot) {
            return;
        }
        let delta = level as i16 - list.cells[p.c].depth as i16;
        let to = if slot >= end {
            slot - (end - p.c)
        } else {
            slot
        };
        if to == p.c && delta == 0 {
            return;
        }
        let mut moved: Vec<_> = list.cells.drain(p.c..end).collect();
        for c in &mut moved {
            let depth = c.depth as i16 + delta;
            if !(0..=8).contains(&depth) {
                return;
            }
            c.depth = depth as u8;
        }
        list.cells.splice(to..to, moved);
        list.normalize_depth();
        self.edit(p.b, 1, vec![list], Pos { c: to, ..p })
    }
}

#[cfg(feature = "local")]
impl Doc {
    // Both affected lists are replaced in one transaction. Apply the change
    // at the larger index first so removing a source cannot shift its peer.
    pub fn transfer_item(&mut self, target: usize, slot: usize, level: u8) {
        let p = self.pos;
        if target == p.b {
            self.drop_item(slot, level);
            return;
        }
        let Some(dest) = self.blocks.get(target) else {
            return;
        };
        let src = &self.blocks[p.b];
        if !src.list() || !dest.list() || slot > dest.count() || p.c >= src.count() {
            return;
        }
        let end = src.item_end(p.c);
        let mut from = src.clone();
        let mut to = dest.clone();
        let delta = level as i16 - src.cells[p.c].depth as i16;
        let mut moved: Vec<_> = from.cells.drain(p.c..end).collect();
        for c in &mut moved {
            let depth = c.depth as i16 + delta;
            if !(0..=8).contains(&depth) {
                return;
            }
            c.depth = depth as u8;
            if src.kind != dest.kind && c.role.is_none() {
                c.role = Some(src.kind)
            }
        }
        to.cells.splice(slot..slot, moved);
        to.normalize_depth();
        let empty = from.cells.is_empty();
        let remove = empty && self.blocks.subtree_end(p.b) == p.b + 1;
        if empty && !remove {
            from = Block {
                uid: src.uid,
                level: src.level,
                ..Block::plain(Cell::default())
            }
        }
        let mut edits = vec![
            Change::Edit {
                at: p.b,
                old: vec![src.clone()],
                new: if remove { vec![] } else { vec![from] },
            },
            Change::Edit {
                at: target,
                old: vec![dest.clone()],
                new: vec![to],
            },
        ];
        if p.b < target {
            edits.reverse()
        }
        self.record(
            Change::Batch(edits),
            Pos {
                b: target - usize::from(remove && p.b < target),
                c: slot,
                ..p
            },
        );
    }
}

// An unusually long list is still a single block on disk. Only its visible
// entries should allocate strings for labels or participate in text layout.
pub struct ListRows {
    block: usize,
    width: f32,
    pub heights: Heights,
    pub numbers: Vec<usize>,
}
impl ListRows {
    pub fn ensure(cache: &mut Option<Self>, index: usize, b: &Block, width: f32) {
        if cache
            .as_ref()
            .is_some_and(|r| r.block == index && r.width == width && r.numbers.len() == b.count())
        {
            return;
        }
        let mut rows = Self {
            block: index,
            width,
            heights: Heights::zeroed(b.count()),
            numbers: Vec::with_capacity(b.count()),
        };
        let mut counters = [0usize; 9];
        for (i, c) in b.cells.iter().take(b.count()).enumerate() {
            let role = c.role.unwrap_or(b.kind);
            let depth = c.depth.min(8) as usize;
            counters[depth + 1..].fill(0);
            if role == Numbers {
                counters[depth] += 1
            } else {
                counters[depth] = 0
            }
            rows.numbers.push(counters[depth]);
            rows.heights.set(i, 30.);
        }
        *cache = Some(rows)
    }
    pub fn offset(&self, p: Pos) -> Option<f32> {
        (p.b == self.block && p.c < self.numbers.len()).then(|| self.heights.y(p.c))
    }
}
