use super::*;
use Kind::*;
use serde::{Deserialize, Serialize};
pub const LINK: u32 = 64;
pub const MENTION: u32 = 128;
#[derive(Serialize, Deserialize)]
pub(crate) struct Fragment {
    pub(crate) version: u8,
    pub(crate) blocks: Vec<Block>,
    pub(crate) inline: bool,
}
pub fn block_link(s: &str) -> Option<(i64, u64)> {
    let (p, k) = s.strip_prefix("witchnotion://")?.split_once('/')?;
    Some((p.parse().ok()?, k.parse().ok()?))
}
pub fn safe_url(s: &str) -> bool {
    (s.starts_with("https://") || s.starts_with("http://"))
        && s.split_once("://")
            .is_some_and(|(_, tail)| !tail.is_empty() && !tail.starts_with('/'))
        && !s.chars().any(|c| c.is_control() || c.is_whitespace())
}
// Private clipboard formats are not trusted. Check every offset before any
// native drawing, including spans belonging to a different process.
pub(crate) fn valid(b: &Block) -> bool {
    if b.cells.is_empty() {
        return false;
    }
    if let Columns(n) = b.kind
        && (!(2..=5).contains(&n) || b.count() != n as usize)
    {
        return false;
    }
    if matches!(b.kind, Table | Columns(_)) {
        let n = b.cols();
        let w = b.widths();
        if n > 12
            || !b.count().is_multiple_of(n)
            || w.len() != n
            || w.iter().any(|v| !v.is_finite() || *v <= 0.)
            || (w.iter().sum::<f32>() - 1.).abs() > 0.001
        {
            return false;
        }
        if b.merged()
            .iter()
            .any(|r| r[0] > r[2] || r[1] > r[3] || r[2] >= b.count() / n || r[3] >= n)
        {
            return false;
        }
    }
    if let Some(img) = b.extras.as_ref().and_then(|e| e.image.as_ref())
        && (!(1..=1600).contains(&img.width)
            || !(1..=1600).contains(&img.height)
            || img.bgra.len() != img.width as usize * img.height as usize * 4)
    {
        return false;
    }
    b.cells.iter().all(|c| {
        let len = units(&c.s);
        let range = |a: u32, z: u32| {
            a < z
                && z <= len
                && units(&c.s[..byte(&c.s, a)]) == a
                && units(&c.s[..byte(&c.s, z)]) == z
        };
        c.content.as_ref().is_none_or(|children| {
            matches!(b.kind, Table | Columns(_))
                && !children.is_empty()
                && children.iter().all(valid)
        }) && c.depth <= 8
            && c.runs.iter().all(|r| range(r.a, r.b))
            && c.links()
                .iter()
                .all(|t| range(t.a, t.b) && (t.mention || safe_url(&t.target)))
    })
}
impl Doc {
    pub fn tagged(&mut self, text: &str, target: String, mention: bool) {
        if self.origin.is_some() {
            return;
        }
        let mut p = self.pos;
        let r = p.range();
        let mut b = self.blocks[p.b].clone();
        let c = &mut b.cells[p.c];
        let mut end = r.end;
        if !text.is_empty() {
            c.replace(r.start, r.end, text);
            end = r.start + units(text);
        }
        let start = r.start;
        c.annotations.retain(|t| t.b <= start || t.a >= end);
        if !target.is_empty() {
            c.annotate(start, end - u32::from(mention), target, mention)
        }
        p.u = end;
        p.anchor = end;
        self.edit(p.b, 1, vec![b], p);
    }
    fn copy_fragment(&self) -> Option<Fragment> {
        let (a, b) = self.bounds();
        if let Some(r) = self.rect() {
            let table = &self.blocks[a.b];
            let n = table.cols();
            let mut result = table.clone();
            result.cells.clear();
            for y in r[0]..=r[2] {
                for x in r[1]..=r[3] {
                    result.cells.push(table.cells[y * n + x].clone())
                }
            }
            let e = result.extras.get_or_insert_with(Default::default);
            e.widths = table.widths()[r[1]..=r[3]].to_vec();
            let sum = e.widths.iter().sum::<f32>();
            for w in &mut e.widths {
                *w /= sum;
            }
            e.merges = table
                .merged()
                .iter()
                .filter(|t| t[0] >= r[0] && t[2] <= r[2] && t[1] >= r[1] && t[3] <= r[3])
                .map(|t| [t[0] - r[0], t[1] - r[1], t[2] - r[0], t[3] - r[1]])
                .collect();
            return Some(Fragment {
                version: 1,
                inline: false,
                blocks: vec![result],
            });
        }
        if a.b == b.b
            && a.c == b.c
            && a.u == b.u
            && !matches!(self.blocks[a.b].kind, Picture | Rule)
        {
            return None;
        }
        if a.b == b.b
            && a.c == b.c
            && a.u == 0
            && b.u == units(&self.cell().s)
            && let Some(tree) = &self.cell().content
        {
            return Some(Fragment {
                version: 1,
                blocks: tree.as_ref().clone(),
                inline: false,
            });
        }
        let mut blocks = self.blocks.copy(a.b..b.b + 1);
        let last = blocks.len() - 1;
        let inline = last == 0
            && a.c == b.c
            && (a.u != 0 || b.u != units(&self.cell().s) || blocks[0].count() != 1);
        if inline {
            blocks = vec![Block::plain(self.cell().slice(a.u, b.u))]
        } else {
            for (j, block) in blocks.iter_mut().enumerate() {
                if j != 0 && j != last {
                    continue;
                }
                for c in 0..block.count() {
                    let range = self.part(a.b + j, c).unwrap_or(0..0);
                    block.cells[c] = block.cells[c].slice(range.start, range.end);
                }
            }
        }
        Some(Fragment {
            version: 1,
            blocks,
            inline,
        })
    }
    pub fn copy_json(&self) -> String {
        self.copy_fragment()
            .and_then(|f| serde_json::to_string(&f).ok())
            .unwrap_or_default()
    }
    pub fn paste_json(&mut self, s: &str) -> bool {
        let Ok(f) = serde_json::from_str::<Fragment>(s) else {
            return false;
        };
        self.paste_fragment(f)
    }
    pub(crate) fn paste_fragment(&mut self, mut f: Fragment) -> bool {
        if f.version != 1 || f.blocks.is_empty() || !f.blocks.iter().all(valid) {
            return false;
        }
        for block in &mut f.blocks {
            block.uid = 0
        }
        let (a, b) = self.bounds();
        if a.b == b.b
            && a.c == b.c
            && matches!(self.blocks[a.b].kind, Table | Columns(_))
            && !f.inline
            && !(self.blocks[a.b].kind == Table && f.blocks.len() == 1 && f.blocks[0].kind == Table)
        {
            let mut dst = self.blocks[a.b].clone();
            let c = &dst.cells[a.c];
            if a.u > 0 {
                f.blocks.insert(0, Block::plain(c.slice(0, a.u)))
            }
            if b.u < units(&c.s) {
                f.blocks.push(Block::plain(c.slice(b.u, units(&c.s))))
            }
            dst.cells[a.c] = Cell::from_blocks(f.blocks);
            self.edit(
                a.b,
                1,
                vec![dst],
                Pos {
                    b: a.b,
                    c: a.c,
                    ..Default::default()
                },
            );
            return true;
        }
        if self.blocks[a.b].kind == Table && f.blocks.len() == 1 && f.blocks[0].kind == Table {
            let mut table = self.blocks[a.b].clone();
            let from = &f.blocks[0];
            let n = table.cols();
            let w = from.cols();
            let r = self.rect().unwrap_or([
                a.c / n,
                a.c % n,
                a.c / n + from.count() / w - 1,
                a.c % n + w - 1,
            ]);
            for i in 0..table.count() {
                if grid::contains(r, i, n) && table.master(i) == i {
                    table.cells[i] = from.cells
                        [((i / n - r[0]) % (from.count() / w)) * w + (i % n - r[1]) % w]
                        .clone()
                }
            }
            self.edit(
                a.b,
                1,
                vec![table],
                Pos {
                    b: a.b,
                    c: a.c,
                    ..Default::default()
                },
            );
            return true;
        }
        if a.b == b.b
            && a.c == b.c
            && (f.inline
                || self.blocks[a.b].count() != 1
                || (f.blocks.len() == 1 && f.blocks[0].kind == P && !self.cell().s.is_empty()))
        {
            let mut dst = self.blocks[a.b].clone();
            let mut cell = self.cell().slice(0, a.u);
            let suffix = self.cell().slice(b.u, units(&self.cell().s));
            let mut sep = false;
            for c in f.blocks.iter().flat_map(|v| v.cells.iter()) {
                if sep {
                    cell.s.to_mut().push('\n')
                }
                cell.append(c);
                sep = true
            }
            let u = units(&cell.s);
            cell.append(&suffix);
            dst.cells[a.c] = cell;
            self.edit(a.b, 1, vec![dst], Pos { u, anchor: u, ..a });
            return true;
        }
        if a.c > 0 || a.u > 0 {
            let mut prefix = self.blocks[a.b].clone();
            for j in a.c + 1..prefix.count() {
                prefix.cells[j] = Cell::default()
            }
            prefix.cells[a.c] = prefix.cells[a.c].slice(0, a.u);
            f.blocks.insert(0, prefix)
        }
        let mut tail = self.blocks[b.b].clone();
        let len = units(&tail.cells[b.c].s);
        let end = f.blocks.last().unwrap();
        let c = end.count() - 1;
        let u = units(&end.cells[c].s);
        let p = Pos {
            b: a.b + f.blocks.len() - 1,
            c,
            u,
            anchor: u,
        };
        if b.u < len || b.c + 1 < tail.count() {
            tail.cells[..b.c].fill(Cell::default());
            tail.cells[b.c] = tail.cells[b.c].slice(b.u, len);
            f.blocks.push(tail)
        }
        self.edit(a.b, b.b - a.b + 1, f.blocks, p);
        true
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn wn_rich(e: &mut Wn, n: &mut usize) -> *const u8 {
    e.buffer = e.d.copy_json();
    *n = e.buffer.len();
    e.buffer.as_ptr()
}
/// # Safety
/// The source must be a valid buffer of n bytes separate from the editor.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wn_paste(e: &mut Wn, ptr: *const u8, n: usize, mode: i32) -> i32 {
    if ptr.is_null() || n == 0 {
        return 0;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, n) };
    if mode == 3 {
        if e.editing_url.is_some() {
            return 0;
        }
        let Some(f) = crate::rtf::read(bytes) else {
            return 0;
        };
        e.finish();
        e.boxes = None;
        return i32::from(e.d.paste_fragment(f));
    }
    let Ok(s) = std::str::from_utf8(bytes) else {
        return 0;
    };
    e.finish();
    e.boxes = None;
    if e.d.origin.is_none() && e.d.cell().content.is_some() && e.d.pos.range().is_empty() {
        e.enter_cell();
    }
    if mode == 2 {
        if e.editing_url.is_some() {
            return 0;
        }
        return i32::from(crate::html::read(s).is_some_and(|f| e.d.paste_fragment(f)));
    }
    if let Some(url) = &mut e.editing_url {
        if mode == 1 {
            return 0;
        }
        url.push_str(s);
        return 1;
    }
    if mode == 1 {
        #[cfg(feature = "local")]
        if e.media.db.is_some() && s.contains("\"asset\"") {
            let Ok(fragment) = serde_json::from_str::<Fragment>(s) else {
                return 0;
            };
            if fragment
                .blocks
                .iter()
                .filter_map(|b| b.extras.as_ref()?.asset.as_deref())
                .any(|key| e.media.get(key).is_none())
            {
                return 0;
            }
            return i32::from(e.d.paste_fragment(fragment));
        }
        return i32::from(e.d.paste_json(s));
    }
    let t = s.replace("\r\n", "\n").replace('\r', "\n");
    if block_link(t.trim()).is_some() && e.d.origin.is_none() {
        e.d.tagged("↗ 引用块 ", t.trim().to_owned(), true);
        return 1;
    }
    if safe_url(&t) && e.d.origin.is_none() && !e.d.pos.range().is_empty() {
        e.d.tagged("", t, false);
        return 1;
    }
    if let Some(rect) = e.d.rect() {
        e.d.fill_rect(rect, &t);
        return 1;
    }
    if e.d.blocks[e.d.pos.b].kind == Table && t.contains('\t') {
        let b = &e.d.blocks[e.d.pos.b];
        let p = e.d.pos.c;
        let n = b.cols();
        e.d.fill_rect(
            [
                p / n,
                p % n,
                p / n + t.lines().count().saturating_sub(1),
                p % n + t.split('\n').next().unwrap().split('\t').count() - 1,
            ],
            &t,
        );
        return 1;
    }
    if t.contains('\n') && e.d.blocks[e.d.pos.b].kind == P && e.d.origin.is_none() {
        let p = e.d.pos;
        let r = p.range();
        let first = e.d.cell().slice(0, r.start);
        let last = e.d.cell().slice(r.end, units(&e.d.cell().s));
        let mut blocks: Vec<_> = t
            .split('\n')
            .map(|s| {
                Block::plain(Cell {
                    s: s.to_owned().into(),
                    ..Default::default()
                })
            })
            .collect();
        let mut head = first;
        head.append(&blocks[0].cells[0]);
        blocks[0].cells[0] = head;
        let b = p.b + blocks.len() - 1;
        let tail = &mut blocks.last_mut().unwrap().cells[0];
        let u = units(&tail.s);
        tail.append(&last);
        e.d.edit(
            p.b,
            1,
            blocks,
            Pos {
                b,
                c: 0,
                u,
                anchor: u,
            },
        );
        return 1;
    }
    e.input(&t, 0, -1, 0, 0);
    1
}
#[unsafe(no_mangle)]
pub extern "C" fn wn_link(e: &mut Wn, n: &mut usize) -> *const u8 {
    let Some(url) = e.pending_link.take() else {
        *n = 0;
        return std::ptr::null();
    };
    e.buffer = url;
    *n = e.buffer.len();
    e.buffer.as_ptr()
}

// RTF alongside the complete private format lets other editors consume basic
// marks without knowing the document schema.
fn rtf_text(s: &str, out: &mut String) {
    use std::fmt::Write;
    for u in s.encode_utf16() {
        match u {
            10 => out.push_str("\\line "),
            9 => out.push_str("\\tab "),
            92 | 123 | 125 => {
                out.push('\\');
                out.push(u as u8 as char)
            }
            32..=126 => out.push(u as u8 as char),
            _ => {
                let _ = write!(out, "\\u{}?", u as i16);
            }
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn wn_rtf(e: &mut Wn, n: &mut usize) -> *const u8 {
    let Some(f) = e.d.copy_fragment() else {
        *n = 0;
        return std::ptr::null();
    };
    let mut out = String::from(
        r"{\rtf1\ansi\uc1{\fonttbl{\f0 Arial;}{\f1 Courier New;}}{\colortbl;\red250\green243\blue227;}",
    );
    for (j, b) in f.blocks.iter().enumerate() {
        if j > 0 {
            out.push_str("\\par ")
        }
        for (i, c) in b.cells.iter().enumerate() {
            if i > 0 {
                out.push_str(if b.cols() > 1 && !i.is_multiple_of(b.cols()) {
                    "\\tab "
                } else {
                    "\\par "
                })
            }
            let mut at = 0;
            for r in &c.runs {
                let p = byte(&c.s, r.a);
                let z = byte(&c.s, r.b);
                if p < at {
                    continue;
                }
                rtf_text(&c.s[at..p], &mut out);
                out.push('{');
                for (k, s) in [
                    (1, "\\b"),
                    (2, "\\i"),
                    (4, "\\f1"),
                    (8, "\\highlight1"),
                    (16, "\\strike"),
                    (32, "\\ul"),
                    (256, "\\super"),
                    (512, "\\sub"),
                ] {
                    if r.flags & k != 0 {
                        out.push_str(s)
                    }
                }
                out.push(' ');
                rtf_text(&c.s[p..z], &mut out);
                out.push('}');
                at = z;
            }
            rtf_text(&c.s[at..], &mut out)
        }
    }
    out.push('}');
    e.buffer = out;
    *n = e.buffer.len();
    e.buffer.as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn wn_html(e: &mut Wn, n: &mut usize) -> *const u8 {
    e.buffer =
        e.d.copy_fragment()
            .map(|f| crate::html::write(&f))
            .unwrap_or_default();
    *n = e.buffer.len();
    e.buffer.as_ptr()
}
