// Conservative three-way merge, at the granularity of top-level MD constructs.
// A whole list/table/fence is one unit. No line-based merge inside them.
use super::*;
use std::ops::Range;
fn span(a: &Base, b: &Base) -> (Range<usize>, Range<usize>) {
    let n = a.len().min(b.len());
    let first = (0..n).take_while(|&i| a.raw(i) == b.raw(i)).count();
    let same = (0..n - first)
        .take_while(|&i| a.raw(a.len() - i - 1) == b.raw(b.len() - i - 1))
        .count();
    (first..a.len() - same, first..b.len() - same)
}
fn conflict() -> Error {
    Error::other("同一内容块或结构被双方修改")
}
fn unique_edge(doc: &Base, at: usize) -> bool {
    at >= doc.len()
        || (0..doc.len())
            .filter(|&i| doc.raw(i) == doc.raw(at))
            .take(2)
            .count()
            == 1
}
pub(super) fn combine(b: &Base, l: &Base, e: &Base, dest: &Path) -> io::Result<()> {
    if [b, l, e].iter().any(|d| {
        d.opaque_count() > 0 || d.text().starts_with('\u{feff}') != b.text().starts_with('\u{feff}')
    }) {
        return Err(conflict());
    }
    let mut out = io::BufWriter::new(File::create_new(dest)?);
    if b.text().starts_with('\u{feff}') {
        out.write_all("\u{feff}".as_bytes())?;
    }
    let mut expected = 0;
    if b.len() == l.len() && b.len() == e.len() {
        // Do not auto-merge an apparent move, duplicated paragraph or
        // unbounded rewrite by index alone.
        let slots = (0..b.len())
            .filter(|&i| b.raw(i) != l.raw(i) || b.raw(i) != e.raw(i))
            .take(33)
            .collect::<Vec<_>>();
        if slots.len() > 32 {
            return Err(conflict());
        }
        for &i in &slots {
            if !unique_edge(b, i) {
                return Err(conflict());
            }
            for doc in [l, e] {
                if doc.raw(i) != b.raw(i) && (0..b.len()).any(|k| k != i && doc.raw(i) == b.raw(k))
                {
                    return Err(conflict());
                }
            }
        }
        for i in 0..b.len() {
            let (a, x, y) = (b.raw(i), l.raw(i), e.raw(i));
            let text = if x == y || x == a {
                y
            } else if y == a {
                x
            } else {
                return Err(conflict());
            };
            out.write_all(text.as_bytes())?;
            expected += 1;
        }
    } else {
        let (lx, ly) = span(b, l);
        let (ex, ey) = span(b, e);
        if lx.start == ex.start {
            return Err(conflict());
        }
        let mut edits = [(lx, ly, l), (ex, ey, e)];
        edits.sort_by_key(|(r, _, _)| r.start);
        let mut start = 0;
        for (r, v, d) in edits {
            if r.start < start
                || !unique_edge(b, r.start)
                || !unique_edge(b, r.end)
                || (r.is_empty() && v.is_empty())
            {
                return Err(conflict());
            }
            if start > 0 && r.start == start && r.is_empty() {
                return Err(conflict());
            }
            for n in start..r.start {
                out.write_all(b.raw(n).as_bytes())?;
                expected += 1;
            }
            for n in v {
                out.write_all(d.raw(n).as_bytes())?;
                expected += 1;
            }
            start = r.end;
        }
        for n in start..b.len() {
            out.write_all(b.raw(n).as_bytes())?;
            expected += 1;
        }
    }
    out.flush()?;
    drop(out);
    let merged = Base::open(dest, 1)?;
    if merged.len() != expected || merged.opaque_count() > 0 {
        return Err(conflict());
    }
    Ok(())
}

// Preserve links and caret anchors for stable positions and for a uniquely
// bounded insertion/deletion. Do not use text alone to match repeated blocks.
pub(super) fn identities(before: &Base, blocks: &Blocks, next: &mut Arc<Base>) {
    if before.len() != blocks.len() {
        return;
    }
    let mut ids = Vec::with_capacity(next.len());
    let (old, new) = span(before, next);
    for i in 0..next.len() {
        let slot = if i < new.start || old.len() == new.len() {
            Some(i)
        } else if i >= new.end {
            Some(i - new.end + old.end)
        } else {
            None
        };
        let uid = slot
            .map(|n| blocks.stable_id(n))
            .filter(|&x| x != 0)
            .unwrap_or_else(|| next.uid(i));
        ids.push(uid);
    }
    if let Some(d) = Arc::get_mut(next) {
        d.ids = ids;
    }
}
