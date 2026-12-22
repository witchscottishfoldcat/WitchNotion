// The embedded document is one read-only byte stream and an offset table.
// Keep editable blocks, and at most a small window of clean decoded rows.
// A move relocates the source id with its block. Nothing is reloaded by position.
use crate::model::Block;
use std::{
    borrow::Cow,
    cell::OnceCell,
    ops::{Index, Range},
};
const INDEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/index"));
// The file's u32 source order is also the in-memory order. A clean block
// never needs a permanent pointer. Lazily allocate decode slots in small
// groups, independent of the separately owned editable rows.
const GROUP: usize = 64;
const OWNED: u32 = 1 << 30; // distinct from Markdown's high bit
type Chunk = Box<[OnceCell<Box<Block>>; GROUP]>;
#[derive(Default)]
struct Values {
    clean: Vec<OnceCell<Chunk>>,
    edited: Vec<Option<Box<Block>>>,
    free: Vec<usize>,
}
impl Values {
    fn index(source: u32) -> Option<usize> {
        // Only 01xxxx keys can address the editable pool. Never accept such
        // a key from disk, where edits are always serialized as u32::MAX.
        (source >> 30 == 1).then_some((source & (OWNED - 1)) as usize)
    }
    fn own(&mut self, b: Block) -> u32 {
        let slot = if let Some(slot) = self.free.pop() {
            self.edited[slot] = Some(Box::new(b));
            slot
        } else {
            let slot = self.edited.len();
            assert!(slot < OWNED as usize);
            self.edited.push(Some(Box::new(b)));
            slot
        };
        OWNED | slot as u32
    }
    fn forget(&mut self, source: u32) {
        if let Some(s) = Self::index(source) {
            self.edited[s] = None;
            self.free.push(s);
        }
    }
    fn slot(&self, i: usize) -> &OnceCell<Box<Block>> {
        &self.clean[i / GROUP].get_or_init(|| Box::new(std::array::from_fn(|_| OnceCell::new())))
            [i % GROUP]
    }
    fn cached(&self, i: usize, source: u32) -> Option<&Block> {
        if let Some(slot) = Self::index(source) {
            return self.edited[slot].as_deref();
        }
        self.clean[i / GROUP].get()?[i % GROUP]
            .get()
            .map(Box::as_ref)
    }
    fn clear_window(&mut self, len: usize) {
        self.clean.clear();
        self.clean.resize_with(len.div_ceil(GROUP), OnceCell::new);
    }
}
fn decode_fixture(source: u32) -> Block {
    use crate::model::{Cell, Kind::*, Run};
    static PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/data"));
    static POOL: &str = include_str!(concat!(env!("OUT_DIR"), "/text"));
    fn word(input: &mut &[u8]) -> u32 {
        let (word, tail) = input.split_first_chunk::<4>().expect("packed block");
        *input = tail;
        u32::from_le_bytes(*word)
    }
    let id = source as usize * 4;
    let pos = u32::from_le_bytes(INDEX[id..id + 4].try_into().unwrap()) as usize;
    let mut input = &PACKED[pos..];
    let kind = [
        P, H1, H2, Tasks, Bullets, Numbers, Table, Picture, Rule, Code, Fold, Quote,
    ][input[0] as usize];
    let open = input[1] != 0;
    input = &input[2..];
    let count = word(&mut input) as usize;
    let mut cells = Vec::with_capacity(count);
    for _ in 0..count {
        let checked = input[0] != 0;
        input = &input[1..];
        let a = word(&mut input) as usize;
        let b = word(&mut input) as usize;
        let runs = (0..word(&mut input))
            .map(|_| Run {
                a: word(&mut input),
                b: word(&mut input),
                flags: word(&mut input),
                color: 0,
            })
            .collect();
        cells.push(Cell {
            s: Cow::Borrowed(&POOL[a..b]),
            runs,
            checked,
            ..Default::default()
        });
    }
    Block {
        uid: 0,
        kind,
        cells,
        level: 0,
        open,
        extras: None,
    }
}
pub struct Blocks {
    rows: Vec<u32>,
    values: Values,
    #[cfg(feature = "markdown")]
    pub(crate) base: Option<std::sync::Arc<crate::markdown::Base>>,
    #[cfg(feature = "local")]
    dirty: Option<usize>,
    window: Option<Range<usize>>,
}
impl Blocks {
    pub fn owned(items: Vec<Block>) -> Self {
        let mut values = Values::default();
        values.clear_window(items.len());
        let rows = items.into_iter().map(|b| values.own(b)).collect();
        Self {
            rows,
            values,
            window: None,
            #[cfg(feature = "markdown")]
            base: None,
            #[cfg(feature = "local")]
            dirty: None,
        }
    }
    pub fn open() -> Self {
        let len = INDEX.len() / 4 - 1;
        let mut values = Values::default();
        values.clear_window(len);
        Self {
            rows: (0..len as u32).collect(),
            values,
            window: None,
            #[cfg(feature = "markdown")]
            base: None,
            #[cfg(feature = "local")]
            dirty: None,
        }
    }
    pub fn estimate(&self, i: usize) -> f32 {
        const HEIGHTS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/estimates"));
        let source = self.rows[i];
        if let Some(b) = self.values.cached(i, source) {
            return b.estimate();
        }
        #[cfg(feature = "markdown")]
        if let Some(base) = &self.base {
            return base.estimate((source & !crate::markdown::TAG) as usize);
        }
        let at = source as usize * 4;
        u32::from_le_bytes(HEIGHTS[at..at + 4].try_into().unwrap()) as f32
    }
    pub fn len(&self) -> usize {
        self.rows.len()
    }
    pub fn get(&self, i: usize) -> Option<&Block> {
        (i < self.len()).then(|| &self[i])
    }
    // Sequential consumers must not populate the viewport's OnceCells.
    pub fn read(&self, i: usize) -> Cow<'_, Block> {
        match self.values.cached(i, self.rows[i]) {
            Some(b) => Cow::Borrowed(b),
            None => Cow::Owned(self.decode(i)),
        }
    }
    fn decode(&self, i: usize) -> Block {
        let source = self.rows[i];
        #[cfg(feature = "markdown")]
        if let Some(base) = &self.base {
            return base.decode((source & !crate::markdown::TAG) as usize);
        }
        decode_fixture(source)
    }
    #[cfg(test)]
    pub fn resident(&self) -> usize {
        (0..self.len())
            .filter(|&i| self.values.cached(i, self.rows[i]).is_some())
            .count()
    }
    pub fn iter(&self) -> impl Iterator<Item = Cow<'_, Block>> {
        (0..self.len()).map(|i| self.read(i))
    }
    pub fn copy(&self, range: Range<usize>) -> Vec<Block> {
        range.map(|i| self.read(i).into_owned()).collect()
    }
    pub fn prepare(&mut self, first: usize) {
        if self
            .window
            .as_ref()
            .is_some_and(|r| r.contains(&first) && first + 96 <= r.end)
        {
            return;
        }
        let next = first.saturating_sub(32)..first + 112;
        // Cold lookups outside the previous viewport (jump, accessibility,
        // search) may have touched other chunks too. Drop all distant chunks.
        for (n, slot) in self.values.clean.iter_mut().enumerate() {
            if slot.get().is_some() && (n * GROUP >= next.end || (n + 1) * GROUP <= next.start) {
                slot.take();
            }
        }
        self.window = Some(next)
    }
    fn reset(&mut self) {
        self.window = None;
        self.values.clear_window(self.rows.len());
    }
    // Unmodified fixture entries are roots. Only edited or pasted rows
    // can have a parent, so folding never has to decode cold source text.
    pub fn level(&self, i: usize) -> u8 {
        self.values.cached(i, self.rows[i]).map_or(0, |b| b.level)
    }
    pub fn subtree_end(&self, i: usize) -> usize {
        let mut j = i + 1;
        while j < self.len() && self.level(j) > self.level(i) {
            j += 1;
        }
        j
    }
    pub fn relocate(&mut self, i: usize, j: usize, n: usize) {
        #[cfg(feature = "local")]
        {
            self.dirty = Some(usize::MAX);
        }
        if i < j {
            self.rows[i..j + n].rotate_left(n)
        } else if i > j {
            self.rows[j..i + n].rotate_right(n)
        }
        self.reset();
    }
    pub fn splice(&mut self, at: usize, old: usize, new: &[Block]) {
        #[cfg(feature = "local")]
        {
            self.dirty = Some(
                if old == 1 && new.len() == 1 && self.dirty.is_none_or(|p| p == at) {
                    at
                } else {
                    usize::MAX
                },
            );
        }
        if old == 1 && new.len() == 1 {
            if let Some(slot) = Values::index(self.rows[at]) {
                **self.values.edited[slot].as_mut().unwrap() = new[0].clone();
            } else {
                if let Some(page) = self.values.clean[at / GROUP].get_mut() {
                    page[at % GROUP].take();
                }
                self.rows[at] = self.values.own(new[0].clone());
            }
        } else {
            for &s in &self.rows[at..at + old] {
                self.values.forget(s);
            }
            let values = &mut self.values;
            self.rows
                .splice(at..at + old, new.iter().cloned().map(|b| values.own(b)));
            self.reset();
        }
    }
}
impl Index<usize> for Blocks {
    type Output = Block;
    fn index(&self, i: usize) -> &Block {
        if let Some(slot) = Values::index(self.rows[i]) {
            return self.values.edited[slot].as_deref().unwrap();
        }
        self.values.slot(i).get_or_init(|| Box::new(self.decode(i)))
    }
}

// Original fixture ids survive reorders. Only changed rows have a serialized payload.
// A structural edit rewrites the compact order and its sparse overrides atomically.
#[cfg(feature = "local")]
impl Blocks {
    pub fn find_link(&self, uid: u64) -> Option<usize> {
        if uid == 0 {
            return None;
        }
        self.rows
            .iter()
            .copied()
            .enumerate()
            .position(|(i, source)| {
                if let Some(b) = self.values.cached(i, source) {
                    return b.uid == uid;
                }
                #[cfg(feature = "markdown")]
                if let Some(base) = &self.base {
                    return base.uid((source & !crate::markdown::TAG) as usize) == uid;
                }
                false
            })
    }
    #[cfg(feature = "mdsync")]
    pub(crate) fn stable_id(&self, i: usize) -> u64 {
        if let Some(b) = self.values.cached(i, self.rows[i]) {
            return b.uid;
        }
        self.base.as_ref().map_or(0, |b| {
            b.uid((self.rows[i] & !crate::markdown::TAG) as usize)
        })
    }
    #[cfg(feature = "mdsync")]
    pub(crate) fn invalidate_all(&mut self) {
        self.dirty = Some(usize::MAX);
    }
    pub fn take_dirty(&mut self) -> Option<usize> {
        self.dirty.take()
    }
    pub fn snapshot(&self, change: usize) -> crate::local::Delta {
        let mut delta = crate::local::Delta::default();
        if change != usize::MAX {
            delta.put(change, &self[change]);
        } else {
            let mut order = Vec::with_capacity(self.rows.len() * 4);
            for (i, row) in self.rows.iter().enumerate() {
                let dirty = Values::index(*row).is_some();
                order.extend_from_slice(&if dirty { u32::MAX } else { *row }.to_le_bytes());
                if dirty {
                    delta.put(i, &self[i]);
                }
            }
            #[cfg(feature = "markdown")]
            {
                delta.origin = self.base.as_ref().map(|b| b.id);
            }
            delta.order = Some(order);
        }
        delta
    }
    #[cfg(feature = "markdown")]
    pub fn source_at(&self, i: usize) -> Option<usize> {
        let base = self.base.as_ref()?;
        let source = self.rows[i];
        if Values::index(source).is_some() {
            let b = self.values.cached(i, source)?;
            let original = base.origin(b.uid)?;
            (base.decode(original) == *b).then_some(original)
        } else {
            Some((source & !crate::markdown::TAG) as usize)
        }
    }
    pub fn restore(
        order: &[u8],
        changes: impl Iterator<Item = std::io::Result<(usize, Vec<u8>)>>,
    ) -> std::io::Result<Self> {
        Self::restore_inner(
            order,
            changes,
            #[cfg(feature = "markdown")]
            None,
        )
    }
    pub(crate) fn restore_inner(
        order: &[u8],
        changes: impl Iterator<Item = std::io::Result<(usize, Vec<u8>)>>,
        #[cfg(feature = "markdown")] base: Option<std::sync::Arc<crate::markdown::Base>>,
    ) -> std::io::Result<Self> {
        use std::io::{Error, ErrorKind};
        let invalid = || Error::new(ErrorKind::InvalidData, "页面块索引异常");
        if order.is_empty() || !order.len().is_multiple_of(4) {
            return Err(invalid());
        }
        let rows: Vec<u32> = order
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| u32::from_le_bytes(*bytes))
            .collect();
        if rows.iter().any(|&v| Values::index(v).is_some()) {
            return Err(invalid());
        }
        let mut values = Values::default();
        values.clear_window(rows.len());
        let mut blocks = Self {
            rows,
            values,
            #[cfg(feature = "markdown")]
            base,
            window: None,
            dirty: None,
        };
        for item in changes {
            let (at, data) = item?;
            let block: Block = serde_json::from_slice(&data)?;
            if block.cells.is_empty() || block.cols() == 0 {
                return Err(invalid());
            }
            let source = blocks.rows.get_mut(at).ok_or_else(invalid)?;
            if Values::index(*source).is_some() {
                return Err(invalid());
            }
            *source = blocks.values.own(block);
        }
        if blocks.rows.iter().any(|&source| {
            if Values::index(source).is_some() {
                return false;
            }
            #[cfg(feature = "markdown")]
            if let Some(b) = &blocks.base {
                return source & crate::markdown::TAG == 0
                    || (source & !crate::markdown::TAG) as usize >= b.len();
            }
            source as usize >= INDEX.len() / 4 - 1
        }) {
            return Err(invalid());
        }
        Ok(blocks)
    }
}
