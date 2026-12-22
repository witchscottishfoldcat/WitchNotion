mod lists;
use crate::store::Blocks;
pub use lists::ListRows;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::borrow::Cow;
use std::collections::VecDeque;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
pub const SOURCE: &str = include_str!(concat!(env!("OUT_DIR"), "/blocks"));
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    P,
    H1,
    H2,
    Heading(u8),
    Columns(u8),
    Math,
    Code,
    Quote,
    Tasks,
    Numbers,
    Bullets,
    Table,
    Picture,
    Rule,
    Fold,
}
use Kind::*;
#[repr(C)]
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct Run {
    pub a: u32,
    pub b: u32,
    pub flags: u32,
    pub color: u32,
}
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Cell {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<std::rc::Rc<Vec<Block>>>,
    pub s: Cow<'static, str>,
    pub runs: Vec<Run>,
    pub checked: bool,
    pub depth: u8,
    #[serde(default)]
    pub role: Option<Kind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<Annotation>,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Annotation {
    pub a: u32,
    pub b: u32,
    pub target: String,
    pub mention: bool,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Block {
    #[serde(default)]
    pub uid: u64,
    #[serde(default)]
    pub level: u8,
    pub kind: Kind,
    pub cells: Vec<Cell>,
    pub open: bool,
    pub extras: Option<Box<Extras>>,
}
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Extras {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    pub widths: Vec<f32>,
    pub merges: Vec<[usize; 4]>,
    pub language: String,
    pub image: Option<std::rc::Rc<Asset>>,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Asset {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}
fn children(n: &Value) -> &[Value] {
    n["content"].as_array().map_or(&[], Vec::as_slice)
}
pub fn units(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}
pub fn byte(s: &str, u: u32) -> usize {
    let mut left = u;
    for (i, c) in s.char_indices() {
        if left < c.len_utf16() as u32 {
            return i;
        }
        left -= c.len_utf16() as u32;
    }
    s.len()
}
impl Cell {
    fn collect(&mut self, n: &Value) {
        if let Some(s) = n["text"].as_str() {
            let a = units(&self.s);
            self.s.to_mut().push_str(s);
            let mut f = 0;
            for mark in n["marks"].as_array().into_iter().flatten() {
                f |= match mark["type"].as_str() {
                    Some("bold") => 1,
                    Some("italic") => 2,
                    Some("code") => 4,
                    Some("highlight") => 8,
                    _ => 0,
                };
            }
            if f != 0 {
                self.runs.push(Run {
                    a,
                    b: a + units(s),
                    flags: f,
                    color: 0,
                });
            }
        } else {
            for c in children(n) {
                self.collect(c);
            }
        }
    }
    pub fn snap(&self, u: u32) -> u32 {
        if let Some(t) = self
            .links()
            .iter()
            .find(|t| t.mention && t.a < u && u < t.b)
        {
            return t.a;
        }
        let mut k = 0;
        for g in self.s.graphemes(true) {
            let next = k + units(g);
            if u < next {
                return k;
            }
            k = next;
        }
        k
    }
    pub fn step(&self, u: u32, forward: bool) -> u32 {
        if forward {
            if let Some(t) = self.links().iter().find(|t| t.mention && t.a == u) {
                return t.b;
            }
            let i = byte(&self.s, u);
            u + self.s[i..].graphemes(true).next().map_or(0, units)
        } else {
            self.snap(u.saturating_sub(1))
        }
    }
    pub fn slice(&self, a: u32, b: u32) -> Self {
        if self.content.is_some() && a == 0 && b == units(&self.s) {
            return self.clone();
        }
        let mut r = Self {
            s: self.s[byte(&self.s, a)..byte(&self.s, b)].to_owned().into(),
            checked: self.checked,
            depth: self.depth,
            role: self.role,
            ..Default::default()
        };
        for link in self.links() {
            let l = link.a.max(a);
            let h = link.b.min(b);
            if l < h {
                r.annotate(l - a, h - a, link.target.clone(), link.mention)
            }
        }
        for t in &self.runs {
            let l = t.a.max(a);
            let h = t.b.min(b);
            if l < h {
                r.runs.push(Run {
                    a: l - a,
                    b: h - a,
                    ..*t
                })
            }
        }
        r
    }
    pub fn links(&self) -> &[Annotation] {
        &self.annotations
    }
    pub fn annotate(&mut self, a: u32, b: u32, target: String, mention: bool) {
        if a < b {
            self.annotations.push(Annotation {
                a,
                b,
                target,
                mention,
            })
        }
    }
    pub fn append(&mut self, other: &Self) {
        let n = units(&self.s);
        for t in other.links() {
            self.annotate(t.a + n, t.b + n, t.target.clone(), t.mention);
        }
        self.s.to_mut().push_str(&other.s);
        self.runs.extend(other.runs.iter().map(|r| Run {
            a: r.a + n,
            b: r.b + n,
            ..*r
        }));
    }
    pub fn replace(&mut self, a: u32, b: u32, s: &str) {
        if self.runs.is_empty() && self.annotations.is_empty() && self.content.is_none() {
            let l = byte(&self.s, a);
            let r = if a == b { l } else { byte(&self.s, b) };
            self.s.to_mut().replace_range(l..r, s);
            return;
        }
        let mut left = self.slice(0, a);
        let right = self.slice(b, units(&self.s));
        let style = self
            .runs
            .iter()
            .filter(|r| r.a <= a && a < r.b)
            .fold(0, |f, r| f | r.flags);
        for t in self.links() {
            if t.a < a && b < t.b && !t.mention {
                left.annotate(a, a + units(s), t.target.clone(), false);
            }
        }
        left.s.to_mut().push_str(s);
        if style != 0 && !s.is_empty() {
            left.runs.push(Run {
                a,
                b: a + units(s),
                flags: style,
                color: 0,
            });
        }
        left.append(&right);
        *self = left
    }
    pub fn format(&mut self, a: u32, b: u32, flag: u32) {
        self.update_style(a, b, flag, None)
    }
    fn update_style(&mut self, a: u32, b: u32, flag: u32, set: Option<bool>) {
        let mut bounds = vec![a, b];
        for r in &self.runs {
            bounds.extend([r.a, r.b]);
        }
        bounds.sort_unstable();
        bounds.dedup();
        let mut result: Vec<Run> = vec![];
        for w in bounds.windows(2) {
            let mut f = self
                .runs
                .iter()
                .filter(|r| r.a <= w[0] && r.b >= w[1])
                .fold(0, |v, r| v | r.flags);
            if w[0] >= a && w[1] <= b {
                match set {
                    Some(true) => f |= flag,
                    Some(false) => f &= !flag,
                    None => f ^= flag,
                }
            }
            if f == 0 {
                continue;
            }
            if let Some(last) = result.last_mut()
                && last.b == w[0]
                && last.flags == f
            {
                last.b = w[1];
            } else {
                result.push(Run {
                    a: w[0],
                    b: w[1],
                    flags: f,
                    color: 0,
                })
            }
        }
        result.extend(
            self.runs
                .iter()
                .filter(|r| r.color != 0)
                .map(|r| Run { flags: 0, ..*r }),
        );
        self.runs = result;
    }
}
impl Block {
    pub fn parse(line: &'static str) -> Self {
        let n: Value = serde_json::from_str(line).unwrap();
        let kind = match n["type"].as_str().unwrap() {
            "paragraph" => P,
            "heading" if n["attrs"]["level"] == 1 => H1,
            "heading" => H2,
            "taskList" => Tasks,
            "bulletList" => Bullets,
            "orderedList" => Numbers,
            "image" => Picture,
            "horizontalRule" => Rule,
            "codeBlock" => Code,
            "details" => Fold,
            "blockquote" => Quote,
            "table" => Table,
            k => panic!("unknown fixture type {k}"),
        };
        let nodes: Vec<&Value> = match kind {
            Table => children(&n).iter().flat_map(children).collect(),
            Tasks | Bullets | Numbers | Fold => children(&n).iter().collect(),
            _ => vec![&n],
        };
        let cells = nodes
            .into_iter()
            .map(|node| {
                let mut c = Cell {
                    checked: node["attrs"]["checked"] == true,
                    ..Default::default()
                };
                c.collect(node);
                // A verbatim substring of the read-only input can be borrowed. Escaped
                // strings and joined rich text retain their decoded storage.
                if let Some(off) = line.find(c.s.as_ref()) {
                    c.s = Cow::Borrowed(&line[off..off + c.s.len()]);
                }
                c
            })
            .collect();
        Self {
            uid: 0,
            kind,
            cells,
            extras: None,
            level: 0,
            open: n["attrs"]["open"] == true,
        }
    }
    pub fn count(&self) -> usize {
        if self.kind == Fold && !self.open {
            1
        } else {
            self.cells.len()
        }
    }
    pub fn cols(&self) -> usize {
        match self.kind {
            Columns(n) => n as usize,
            Table => self.extras.as_ref().map_or(3, |e| e.widths.len().max(1)),
            _ => 1,
        }
    }
    pub fn widths(&self) -> Vec<f32> {
        if let Some(e) = &self.extras
            && !e.widths.is_empty()
        {
            return e.widths.clone();
        }
        if self.kind == Table {
            vec![146. / 672., 134. / 672., 392. / 672.]
        } else {
            vec![1. / self.cols() as f32; self.cols()]
        }
    }
    pub fn language(&self) -> &str {
        self.extras.as_ref().map_or("rust", |e| e.language.as_str())
    }
    pub fn estimate(&self) -> f32 {
        match self.kind {
            H1 => 52.,
            H2 => 46.,
            Tasks | Numbers | Bullets | Fold => 30. * self.count() as f32 + 10.,
            Table => 35. * (self.count() / self.cols()) as f32 + 26.,
            Picture => 117.,
            Code => 38. + self.cells[0].s.lines().count() as f32 * 22.,
            Rule => 28.,
            _ => 40.,
        }
    }
    pub fn plain(c: Cell) -> Self {
        Self {
            uid: 0,
            kind: P,
            cells: vec![c],
            extras: None,
            level: 0,
            open: false,
        }
    }
}
use witchui_core::Heights;
fn block_heights(d: &Blocks) -> Heights {
    let mut h = Heights::zeroed(d.len());
    let mut i = 0;
    while i < d.len() {
        h.set(i, d.estimate(i));
        if i + 1 < d.len() && d.level(i + 1) > d.level(i) && d[i].kind == Fold && !d[i].open {
            i = d.subtree_end(i);
        } else {
            i += 1;
        }
    }
    h
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pos {
    pub b: usize,
    pub c: usize,
    pub u: u32,
    pub anchor: u32,
}
impl Pos {
    pub fn range(self) -> Range<u32> {
        self.u.min(self.anchor)..self.u.max(self.anchor)
    }
}
#[cfg(feature = "local")]
mod operations;
enum Change {
    #[cfg(feature = "mdsync")]
    External(std::cell::RefCell<Blocks>),
    #[cfg(feature = "local")]
    Batch(Vec<Change>),
    #[cfg(feature = "local")]
    Peer(i64, Box<[crate::local::Delta; 2]>),
    Edit {
        at: usize,
        old: Vec<Block>,
        new: Vec<Block>,
    },
    Move(usize, usize, usize),
}
struct Tx {
    op: Change,
    from: Pos,
    to: Pos,
    origin: Option<Pos>,
    after: Option<Pos>,
}
pub struct Doc {
    pub blocks: Blocks,
    pub heights: Heights,
    pub list_rows: Option<ListRows>,
    pub pos: Pos,
    pub origin: Option<Pos>,
    pub scroll: f32,
    pub inset: f32,
    pub follow: bool,
    undo: VecDeque<Tx>,
    redo: Vec<Tx>,
    #[cfg(feature = "local")]
    pub peer: Option<(i64, crate::local::Delta)>,
    #[cfg(feature = "local")]
    run: Option<(u8, std::time::Instant)>,
    #[cfg(feature = "local")]
    pub typing_style: Option<u32>,
}
impl Doc {
    pub fn new() -> Self {
        Self::from_blocks(Blocks::open())
    }
    pub fn from_blocks(blocks: Blocks) -> Self {
        let heights = block_heights(&blocks);
        Self {
            blocks,
            heights,
            list_rows: None,
            pos: Pos::default(),
            origin: None,
            scroll: 0.,
            inset: 0.,
            follow: false,
            undo: VecDeque::new(),
            redo: vec![],
            #[cfg(feature = "local")]
            peer: None,
            #[cfg(feature = "local")]
            run: None,
            #[cfg(feature = "local")]
            typing_style: None,
        }
    }
    pub fn cell(&self) -> &Cell {
        &self.blocks[self.pos.b].cells[self.pos.c]
    }
    pub fn jump(&mut self, b: usize) {
        self.origin = None;
        let mut b = b.min(self.blocks.len() - 1);
        while b > 0 && self.heights.hidden(b) {
            b -= 1;
        }
        self.pos = Pos {
            b,
            ..Default::default()
        };
        self.scroll = if b == 0 {
            0.
        } else {
            (self.inset + self.heights.y(b) - 10.).max(0.)
        };
        self.follow = true
    }
    fn apply(&mut self, t: &Tx, forward: bool) {
        self.origin = if forward { t.after } else { t.origin };
        self.pos = if forward { t.to } else { t.from };
        self.list_rows = None;
        self.change(&t.op, forward);
        self.follow = true;
    }
    fn change(&mut self, op: &Change, forward: bool) {
        match op {
            #[cfg(feature = "mdsync")]
            Change::External(saved) => {
                std::mem::swap(&mut self.blocks, &mut saved.borrow_mut());
                self.blocks.invalidate_all();
                self.heights = block_heights(&self.blocks);
            }
            #[cfg(feature = "local")]
            Change::Batch(parts) => {
                if forward {
                    for c in parts {
                        self.change(c, true)
                    }
                } else {
                    for c in parts.iter().rev() {
                        self.change(c, false)
                    }
                }
            }
            #[cfg(feature = "local")]
            Change::Peer(id, states) => {
                self.peer = Some((*id, states[usize::from(forward)].clone()))
            }
            Change::Move(a, b, n) => {
                let (i, j) = if forward { (*a, *b) } else { (*b, *a) };
                self.blocks.relocate(i, j, *n);
                self.heights = block_heights(&self.blocks);
            }
            Change::Edit { at, old, new } => {
                let (x, y) = if forward { (old, new) } else { (new, old) };
                self.blocks.splice(*at, x.len(), y);
                if x.len() != 1
                    || y.len() != 1
                    || x[0].level != y[0].level
                    || x[0].open != y[0].open
                    || x[0].kind != y[0].kind
                {
                    self.heights = block_heights(&self.blocks);
                }
            }
        }
        self.follow = true;
    }
    fn record(&mut self, op: Change, to: Pos) {
        #[cfg(feature = "local")]
        {
            self.run = None;
        }
        let t = Tx {
            op,
            from: self.pos,
            origin: self.origin,
            after: None,
            to,
        };
        self.apply(&t, true);
        self.redo.clear();
        if self.undo.len() == 128 {
            self.undo.pop_front();
        }
        self.undo.push_back(t);
    }
    #[cfg(feature = "mdsync")]
    pub(crate) fn receive(&mut self, blocks: Blocks) {
        let from = self.pos;
        let uid = self.blocks.stable_id(from.b);
        let mut to = from;
        to.b = blocks
            .find_link(uid)
            .unwrap_or_else(|| from.b.min(blocks.len() - 1));
        to.c = to.c.min(blocks[to.b].count() - 1);
        let c = &blocks[to.b].cells[to.c];
        to.u = c.snap(to.u.min(units(&c.s)));
        to.anchor = c.snap(to.anchor.min(units(&c.s)));
        let prior = std::mem::replace(&mut self.blocks, blocks);
        self.heights = block_heights(&self.blocks);
        self.list_rows = None;
        self.run = None;
        self.typing_style = None;
        self.peer = None;
        let origin = self.origin.take();
        self.pos = to;
        // Keep exactly one sparse previous document. Stale operations cannot
        // cross the external version boundary or affect a peer document.
        self.undo.clear();
        self.redo.clear();
        self.undo.push_back(Tx {
            op: Change::External(std::cell::RefCell::new(prior)),
            from,
            to,
            origin,
            after: None,
        });
    }
    pub fn history(&mut self, forward: bool) {
        #[cfg(feature = "local")]
        self.end_run();
        if forward {
            if let Some(t) = self.redo.pop() {
                self.apply(&t, true);
                self.undo.push_back(t)
            }
        } else if let Some(t) = self.undo.pop_back() {
            self.apply(&t, false);
            self.redo.push(t);
        }
    }
    pub fn edit(&mut self, at: usize, n: usize, new: Vec<Block>, to: Pos) {
        self.record(
            Change::Edit {
                at,
                old: self.blocks.copy(at..at + n),
                new,
            },
            to,
        )
    }
    pub fn reorder(&mut self, i: usize, j: usize) {
        if i >= self.blocks.len() || j >= self.blocks.len() {
            return;
        }
        let end = self.blocks.subtree_end(i);
        if (i..end).contains(&j) {
            return;
        }
        let n = end - i;
        let mut target = j;
        while target > 0 && self.blocks.level(target) > self.blocks.level(i) {
            target -= 1
        }
        if self.blocks.level(i) != self.blocks.level(target) {
            return;
        }
        let at = if target > i {
            self.blocks.subtree_end(target) - n
        } else {
            target
        };
        if at != i {
            self.record(
                Change::Move(i, at, n),
                Pos {
                    b: at,
                    ..Default::default()
                },
            )
        }
    }
    pub fn branch(&mut self) {
        let i = self.pos.b;
        let mut parent = self.blocks[i].clone();
        let Some(level) = parent.level.checked_add(1) else {
            return;
        };
        if parent.kind == Fold {
            parent.open = true;
        }
        let mut item = Block::plain(Cell::default());
        item.level = level;
        self.edit(
            i,
            1,
            vec![parent, item],
            Pos {
                b: i + 1,
                ..Default::default()
            },
        )
    }
    pub fn nest(&mut self, out: bool) {
        let i = self.pos.b;
        if i == 0 {
            return;
        }
        let level = self.blocks.level(i);
        if (out && level == 0) || (!out && level > self.blocks.level(i - 1)) {
            return;
        }
        let end = self.blocks.subtree_end(i);
        let mut items = self.blocks.copy(i..end);
        if !out && items.iter().any(|b| b.level == u8::MAX) {
            return;
        }
        for b in &mut items {
            b.level = if out { b.level - 1 } else { b.level + 1 };
        }
        let mut at = i;
        if !out && self.blocks[i - 1].kind == Fold && !self.blocks[i - 1].open {
            let mut previous = self.blocks[i - 1].clone();
            previous.open = true;
            items.insert(0, previous);
            at -= 1;
        }
        self.edit(at, items.len(), items, self.pos)
    }
    pub fn toggle(&mut self, i: usize, c: usize) {
        let mut b = self.blocks[i].clone();
        if b.cells[c].role.unwrap_or(b.kind) == Tasks {
            b.cells[c].checked ^= true
        } else if b.kind == Fold {
            b.open ^= true
        } else {
            return;
        }
        self.edit(
            i,
            1,
            vec![b],
            Pos {
                b: i,
                c,
                ..Default::default()
            },
        )
    }
    pub fn anchor(&self) -> Pos {
        self.origin.unwrap_or(Pos {
            u: self.pos.anchor,
            ..self.pos
        })
    }
    pub fn select(&mut self, origin: Pos, mut p: Pos) {
        self.origin = ((origin.b, origin.c) != (p.b, p.c)).then_some(origin);
        p.anchor = if self.origin.is_some() { p.u } else { origin.u };
        self.pos = p;
    }
    pub fn bounds(&self) -> (Pos, Pos) {
        let a = self.anchor();
        let b = self.pos;
        if (a.b, a.c, a.u) <= (b.b, b.c, b.u) {
            (a, b)
        } else {
            (b, a)
        }
    }
    pub fn part(&self, i: usize, c: usize) -> Option<Range<u32>> {
        let (a, b) = self.bounds();
        if i < a.b || i > b.b {
            return None;
        }
        if let Some(rect) = self.rect() {
            return crate::grid::contains(rect, c, self.blocks[i].cols())
                .then(|| 0..units(&self.blocks[i].cells[c].s));
        }
        if (i, c) < (a.b, a.c) || (i, c) > (b.b, b.c) {
            return None;
        }
        let start = if (i, c) == (a.b, a.c) { a.u } else { 0 };
        let end = if (i, c) == (b.b, b.c) {
            b.u
        } else {
            units(&self.blocks[i].cells[c].s)
        };
        Some(start..end)
    }
    pub fn selected(&self) -> String {
        let (a, b) = self.bounds();
        let mut text = String::new();
        let col0 = self.rect().map_or(0, |r| r[1]);
        for i in a.b..=b.b {
            let block = self.blocks.read(i);
            let mut prev = false;
            if i > a.b {
                text.push('\n')
            }
            for c in 0..block.count() {
                let s = &block.cells[c].s;
                let piece = if i > a.b && i < b.b {
                    s.as_ref()
                } else {
                    let Some(r) = self.part(i, c) else { continue };
                    &s[byte(s, r.start)..byte(s, r.end)]
                };
                if prev {
                    text.push(if block.cols() > 1 && c % block.cols() != col0 {
                        '\t'
                    } else {
                        '\n'
                    })
                }
                text.push_str(piece);
                prev = true;
            }
        }
        text
    }
    fn replace_span(&mut self, s: &str) {
        if let Some(rect) = self.rect() {
            self.fill_rect(rect, s);
            return;
        }
        let (a, b) = self.bounds();
        let mut left = self.blocks[a.b].clone();
        let mut next = Vec::new();
        let mut p = Pos {
            u: a.u + units(s),
            anchor: a.u + units(s),
            ..a
        };
        if a.b == b.b && left.list() && a.c != b.c {
            let mut first = left.cells[a.c].slice(0, a.u);
            first.s.to_mut().push_str(s);
            let tail = &left.cells[b.c];
            first.append(&tail.slice(b.u, units(&tail.s)));
            left.cells.splice(a.c..=b.c, [first]);
            left.normalize_depth();
            next.push(left);
        } else if a.b == b.b {
            for (i, item) in left.cells.iter_mut().enumerate().take(b.c + 1).skip(a.c) {
                let r = self.part(a.b, i).unwrap();
                item.replace(r.start, r.end, if i == a.c { s } else { "" });
            }
            next.push(left);
        } else {
            let mut right = self.blocks[b.b].clone();
            if matches!(left.kind, Picture | Rule) {
                left = Block::plain(Cell::default());
            }
            let mut first = left.cells[a.c].slice(0, a.u);
            first.s.to_mut().push_str(s);
            let last = right.cells[b.c].slice(b.u, units(&right.cells[b.c].s));
            if (left.list() || right.list())
                && !matches!(left.kind, Table | Columns(_) | Fold)
                && !matches!(right.kind, Table | Columns(_) | Fold)
            {
                first.append(&last);
                left.cells.truncate(a.c + 1);
                left.cells[a.c] = first;
                next.push(left);
                if right.list() && b.c + 1 < right.cells.len() {
                    right.cells.drain(..=b.c);
                    right.normalize_depth();
                    next.push(right)
                }
            } else if left.count() == 1
                && right.count() == 1
                && left.cells.len() == 1
                && right.cells.len() == 1
            {
                first.append(&last);
                left.cells[0] = first;
                next.push(left);
            } else {
                left.cells[a.c] = first;
                for c in a.c + 1..left.count() {
                    left.cells[c] = Cell::default()
                }
                right.cells[..b.c].fill(Cell::default());
                right.cells[b.c] = last;
                next.extend([left, right]);
            }
        }
        if a.b == 0
            && a.c == 0
            && a.u == 0
            && b.b + 1 == self.blocks.len()
            && b.c + 1 == self.blocks[b.b].count()
            && b.u == units(&self.blocks[b.b].cells[b.c].s)
        {
            p = Pos {
                u: units(s),
                anchor: units(s),
                ..Default::default()
            };
            next = vec![Block::plain(Cell {
                s: s.to_owned().into(),
                ..Default::default()
            })];
        }
        self.edit(a.b, b.b - a.b + 1, next, p);
    }
    pub fn selection_flags(&self) -> u32 {
        let (a, b) = self.bounds();
        let mut flags = u32::MAX;
        let mut any = false;
        for i in a.b..=b.b {
            let row = self.blocks.read(i);
            for (c, cell) in row.cells.iter().take(row.count()).enumerate() {
                let Some(r) = self.part(i, c) else { continue };
                if r.is_empty() {
                    continue;
                }
                any = true;
                let mut pos = r.start;
                while pos < r.end {
                    let mut end = r.end;
                    let mut mask = 0;
                    for run in &cell.runs {
                        if run.a <= pos && run.b > pos {
                            mask |= run.flags;
                            end = end.min(run.b)
                        }
                    }
                    flags &= mask;
                    if flags == 0 {
                        return 0;
                    }
                    pos = end;
                }
            }
        }
        if any { flags } else { 0 }
    }
    fn transform_selection(&mut self, mut change: impl FnMut(&mut Cell, Range<u32>)) {
        let (a, b) = self.bounds();
        if self.origin.is_none() && self.pos.range().is_empty() {
            return;
        }
        let origin = self.origin;
        let mut changed = self.blocks.copy(a.b..b.b + 1);
        for (j, block) in changed.iter_mut().enumerate() {
            for c in 0..block.count() {
                if let Some(r) = self.part(a.b + j, c)
                    && !r.is_empty()
                {
                    change(&mut block.cells[c], r)
                }
            }
        }
        self.edit(a.b, changed.len(), changed, self.pos);
        self.origin = origin;
        self.undo.back_mut().unwrap().after = origin;
    }
    pub fn link_span(&mut self, url: &str) {
        self.transform_selection(|cell, r| {
            cell.annotations
                .retain(|a| a.mention || a.b <= r.start || a.a >= r.end);
            if !url.is_empty() {
                cell.annotate(r.start, r.end, url.into(), false)
            }
        })
    }
    pub fn format(&mut self, flag: u32) {
        let set = self.selection_flags() & flag == 0;
        self.transform_selection(|c, r| c.update_style(r.start, r.end, flag, Some(set)))
    }
    pub fn replace(&mut self, s: &str) {
        if self.origin.is_some() {
            self.replace_span(s);
            return;
        }
        let mut p = self.pos;
        let mut b = self.blocks[p.b].clone();
        if matches!(b.kind, Picture | Rule) {
            return;
        }
        let r = p.range();
        b.cells[p.c].replace(r.start, r.end, s);
        #[cfg(feature = "local")]
        if !s.is_empty()
            && let Some(style) = self.typing_style
        {
            let c = &mut b.cells[p.c];
            let diff = style ^ c.flags_at(r.start);
            if diff != 0 {
                c.format(r.start, r.start + units(s), diff)
            }
        }
        if b.kind == P
            && b.cells[0].s.starts_with("$$$")
            && b.cells[0].s.ends_with("$$$")
            && b.cells[0].s.len() > 6
        {
            let src = &b.cells[0].s[3..b.cells[0].s.len() - 3];
            if !src.contains('$') {
                let latex = src.to_owned();
                b.kind = Math;
                b.cells[0] = Cell {
                    s: latex.into(),
                    ..Default::default()
                };
                p.u = units(&b.cells[0].s);
                p.anchor = p.u;
                self.edit(p.b, 1, vec![b], p);
                return;
            }
        }
        p.u = r.start + units(s);
        p.anchor = p.u;
        if b.kind == P && matches!(b.cells[0].s.as_ref(), "---" | "—-" | "___ " | "*** ") {
            let mut rule = Block::plain(Cell::default());
            rule.kind = Rule;
            rule.level = b.level;
            let tail = Block {
                level: b.level,
                ..Block::plain(Cell::default())
            };
            self.edit(
                p.b,
                1,
                vec![rule, tail],
                Pos {
                    b: p.b + 1,
                    ..Default::default()
                },
            );
            return;
        }
        if s.ends_with([' ', '*', '~', '`', '_', '=']) {
            crate::rules::apply(&mut b, &mut p, s);
        }
        self.edit(p.b, 1, vec![b], p);
    }
    fn split_span(&mut self) {
        let (a, b) = self.bounds();
        let mut left = self.blocks[a.b].clone();
        let mut right = self.blocks[b.b].clone();
        if matches!(
            left.kind,
            Table | Columns(_) | Fold | Code | Math | Rule | Picture
        ) || matches!(
            right.kind,
            Table | Columns(_) | Fold | Code | Math | Rule | Picture
        ) {
            self.replace_span("\n");
            return;
        }
        left.cells.truncate(a.c + 1);
        left.cells[a.c] = left.cells[a.c].slice(0, a.u);
        right.cells.drain(..b.c);
        let tail = &right.cells[0];
        right.cells[0] = tail.slice(b.u, units(&tail.s));
        let (rows, pos) = if a.b == b.b {
            left.cells.extend(right.cells);
            left.normalize_depth();
            (
                vec![left],
                Pos {
                    b: a.b,
                    c: a.c + 1,
                    ..Default::default()
                },
            )
        } else {
            if right.list() {
                right.normalize_depth()
            }
            (
                vec![left, right],
                Pos {
                    b: a.b + 1,
                    ..Default::default()
                },
            )
        };
        self.edit(a.b, b.b - a.b + 1, rows, pos);
    }
    pub fn enter(&mut self) {
        if self.origin.is_some() {
            self.split_span();
            return;
        }
        let mut p = self.pos;
        let mut b = self.blocks[p.b].clone();
        if b.kind == Fold {
            if !b.open {
                b.open = true;
            }
            if p.c == 0 || p.c + 1 < b.count() || !b.cells[p.c].s.is_empty() {
                let r = p.range();
                let right = b.cells[p.c].slice(r.end, units(&b.cells[p.c].s));
                b.cells[p.c] = b.cells[p.c].slice(0, r.start);
                if p.c == 0 && right.s.is_empty() && b.cells.len() > 1 {
                } else {
                    b.cells.insert(p.c + 1, right);
                }
                p.c += 1;
                p.u = 0;
                p.anchor = 0;
                self.edit(p.b, 1, vec![b], p)
            } else {
                if b.count() > 2 {
                    b.cells.pop();
                }
                self.edit(
                    p.b,
                    1,
                    vec![b, Block::plain(Cell::default())],
                    Pos {
                        b: p.b + 1,
                        ..Default::default()
                    },
                )
            }
            return;
        }
        if matches!(b.kind, Code | Table | Columns(_)) {
            self.replace("\n");
            return;
        }
        let c = &b.cells[p.c];
        let r = p.range();
        let mut right = c.slice(r.end, units(&c.s));
        right.checked = false;
        b.cells[p.c] = c.slice(0, r.start);
        p.u = 0;
        p.anchor = 0;
        if matches!(b.kind, Tasks | Bullets | Numbers) {
            if b.cells[p.c].s.is_empty() && right.s.is_empty() && b.cells[p.c].depth > 0 {
                self.indent(true);
                return;
            }
            if b.cells[p.c].s.is_empty() && right.s.is_empty() {
                self.exit_item();
                return;
            }
            let at = if right.s.is_empty() {
                b.item_end(p.c)
            } else {
                p.c + 1
            };
            b.cells.insert(at, right);
            p.c = at;
            self.edit(p.b, 1, vec![b], p)
        } else {
            p.b += 1;
            p.c = 0;
            let next = Block {
                level: b.level,
                ..Block::plain(right)
            };
            self.edit(p.b - 1, 1, vec![b, next], p)
        }
    }
    pub fn remove(&mut self, forward: bool) {
        let p = self.pos;
        if self.origin.is_some() || !p.range().is_empty() {
            self.replace("");
            return;
        }
        let other = self.cell().step(p.u, forward);
        if other != p.u {
            self.pos.anchor = other;
            self.replace("");
            self.undo.back_mut().unwrap().from = p;
            return;
        }
        let mut b = self.blocks[p.b].clone();
        if !forward && p.u == 0 && b.cells[p.c].depth > 0 {
            self.indent(true);
            return;
        }
        if matches!(b.kind, Tasks | Bullets | Numbers) {
            let i = p.c + usize::from(forward);
            if i > 0 && i < b.count() {
                let next = b.cells.remove(i);
                let u = units(&b.cells[i - 1].s);
                b.cells[i - 1].append(&next);
                self.edit(
                    p.b,
                    1,
                    vec![b],
                    Pos {
                        c: i - 1,
                        u,
                        anchor: u,
                        ..p
                    },
                );
                return;
            }
        }
        let boundary = p.b + usize::from(forward);
        if boundary == 0 || boundary >= self.blocks.len() {
            return;
        }
        let mut prev = self.blocks[boundary - 1].clone();
        let next = &self.blocks[boundary];
        if matches!(prev.kind, Picture | Rule) && !forward {
            self.edit(
                boundary - 1,
                1,
                vec![],
                Pos {
                    b: boundary - 1,
                    ..p
                },
            );
            return;
        }
        if matches!(next.kind, Picture | Rule) && forward {
            self.edit(boundary, 1, vec![], p);
            return;
        }
        if matches!(prev.kind, P | H1 | H2 | Heading(_) | Quote)
            && matches!(next.kind, P | H1 | H2 | Heading(_) | Quote)
        {
            let u = units(&prev.cells[0].s);
            prev.cells[0].append(&next.cells[0]);
            self.edit(
                boundary - 1,
                2,
                vec![prev],
                Pos {
                    b: boundary - 1,
                    c: 0,
                    u,
                    anchor: u,
                },
            );
        }
    }
    pub fn navigate(&mut self, forward: bool, vertical: bool, shift: bool) {
        let anchor = self.anchor();
        if self.origin.is_some() && !shift && !vertical {
            let (a, b) = self.bounds();
            let dest = if forward { b } else { a };
            self.select(dest, dest);
            self.follow = true;
            return;
        }
        self.navigate_inner(forward, vertical, shift);
        if shift {
            self.select(anchor, self.pos)
        } else {
            self.origin = None;
        }
    }
    fn navigate_inner(&mut self, forward: bool, vertical: bool, shift: bool) {
        let mut p = self.pos;
        let r = p.range();
        let u = self.cell().step(p.u, forward);
        if vertical {
            let cell = self.cell();
            let text = &cell.s;
            let cursor = byte(text, p.u);
            let start = text[..cursor].rfind('\n').map_or(0, |i| i + 1);
            let end = text[cursor..].find('\n').map_or(text.len(), |i| i + cursor);
            let col = text[start..cursor].graphemes(true).count();
            let dest = if forward && end < text.len() {
                Some(end + 1)
            } else if !forward && start > 0 {
                Some(text[..start - 1].rfind('\n').map_or(0, |i| i + 1))
            } else {
                None
            };
            if let Some(a) = dest {
                let line = text[a..].split('\n').next().unwrap();
                p.u = units(&text[..a]) + line.graphemes(true).take(col).map(units).sum::<u32>();
                if !shift {
                    p.anchor = p.u;
                }
                self.pos = p;
                self.follow = true;
                return;
            }
        }
        if !vertical && !shift && !r.is_empty() {
            p.u = if forward { r.end } else { r.start };
        } else if !vertical && u != p.u {
            p.u = u
        } else {
            if forward {
                if p.c + 1 < self.blocks[p.b].count() {
                    p.c += 1
                } else {
                    if p.b + 1 >= self.blocks.len() {
                        return;
                    }
                    let mut next = p.b + 1;
                    while next < self.blocks.len() && self.heights.hidden(next) {
                        next += 1;
                    }
                    if next == self.blocks.len() {
                        return;
                    }
                    p.b = next;
                    p.c = 0;
                }
            } else if p.c > 0 {
                p.c -= 1
            } else {
                if p.b == 0 {
                    return;
                }
                p.b -= 1;
                while p.b > 0 && self.heights.hidden(p.b) {
                    p.b -= 1;
                }
                p.c = self.blocks[p.b].count() - 1;
            }
            let cell = &self.blocks[p.b].cells[p.c];
            p.u = if vertical {
                cell.snap(p.u)
            } else if forward {
                0
            } else {
                units(&cell.s)
            };
        }
        if !shift {
            p.anchor = p.u
        }
        let block = &self.blocks[p.b];
        if block.kind == Table && block.master(p.c) != p.c {
            let n = block.cols();
            let next = if forward {
                (p.c..block.count()).find(|&j| block.master(j) == j)
            } else {
                (0..=p.c).rev().find(|&j| block.master(j) == j)
            };
            p.c = next.unwrap_or_else(|| block.master(p.c));
            p.u = block.cells[p.c].snap(p.u);
            p.anchor = p.u;
            debug_assert!(n > 0);
        }
        self.pos = p;
        self.follow = true;
    }
}
