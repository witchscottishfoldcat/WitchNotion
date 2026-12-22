// Native records are immutable and durable before their Markdown references.
// Only the editor's own versioned fences opt in. No path comes from JSON.
use super::*;
use crate::model::{Extras, Kind, units};
use std::rc::Rc;

pub(super) fn folder(parent: &Path, name: &str) -> io::Result<PathBuf> {
    let dir = parent.join(name);
    if !dir.try_exists()? {
        fs::create_dir(&dir)?;
        sync_dir(parent)?;
    }
    safe_dir(&dir)?;
    Ok(dir)
}
fn invalid() -> Error {
    Error::new(
        io::ErrorKind::InvalidData,
        "高级格式扩展已改变或缺失，已保护本机版本。请核对 .witchnotion 或从完整备份恢复",
    )
}
fn ambiguous() -> Error {
    Error::new(
        io::ErrorKind::InvalidData,
        "外部修改跨越格式或结构边界，无法安全合并",
    )
}
fn record(dir: &Path, block: &Block) -> io::Result<String> {
    if !crate::rich::valid(block) {
        return Err(invalid());
    }
    let bytes = serde_json::to_vec(&(1u8, block))?;
    if bytes.len() > 64 * 1024 * 1024 {
        return Err(invalid());
    }
    let key = digest(&bytes);
    let dir = folder(&folder(dir, ".witchnotion")?, "blocks")?;
    let target = dir.join(format!("{key}.json"));
    if target.try_exists()? {
        if hash(&target)? != key {
            return Err(invalid());
        }
    } else {
        let mut file = tempfile::NamedTempFile::new_in(&dir)?;
        file.write_all(&bytes)?;
        file.as_file().sync_all()?;
        file.persist_noclobber(&target).map_err(|e| e.error)?;
        sync_dir(&dir)?;
    }
    Ok(key)
}
fn load(dir: &Path, key: &str) -> io::Result<Block> {
    if key.len() != 64 || !key.bytes().all(|x| x.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let folder = dir.join(".witchnotion");
    safe_dir(&folder).map_err(|_| invalid())?;
    let folder = folder.join("blocks");
    safe_dir(&folder).map_err(|_| invalid())?;
    let path = folder.join(format!("{key}.json"));
    regular(&path).map_err(|_| invalid())?;
    let bytes = fs::read(path)?;
    if digest(&bytes) != key {
        return Err(invalid());
    }
    let (version, b): (u8, Block) = serde_json::from_slice(&bytes)?;
    if version != 1 || !crate::rich::valid(&b) {
        return Err(invalid());
    }
    Ok(b)
}
fn leaf(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}
fn show(block: &Block, out: &mut Vec<String>) {
    for c in &block.cells {
        if let Some(children) = &c.content {
            for child in children.iter() {
                show(child, out)
            }
        } else {
            let prefix = if block.cells.len() == 1 && out.is_empty() {
                String::new()
            } else {
                format!("[{}] ", out.len() + 1)
            };
            out.push(format!("{prefix}{}", leaf(&c.s)));
        }
    }
}
fn visible(b: &Block) -> String {
    let mut out = vec![];
    show(b, &mut out);
    out.join("\n")
}
fn update(c: &mut Cell, value: &str) -> io::Result<()> {
    let old = &*c.s;
    if old == value {
        return Ok(());
    }
    let left = old
        .chars()
        .zip(value.chars())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum::<usize>();
    let tail = old[left..]
        .chars()
        .rev()
        .zip(value[left..].chars().rev())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum::<usize>();
    let a = units(&old[..left]);
    let b = units(&old[..old.len() - tail]);
    let adjust = units(value) as i64 - units(old) as i64;
    let shift = |start: &mut u32, end: &mut u32| -> io::Result<()> {
        if *end <= a {
            return Ok(());
        }
        if *start >= b {
            *start = (*start as i64 + adjust) as u32;
            *end = (*end as i64 + adjust) as u32;
            return Ok(());
        }
        Err(ambiguous())
    };
    for r in &mut c.runs {
        shift(&mut r.a, &mut r.b)?
    }
    for r in &mut c.annotations {
        shift(&mut r.a, &mut r.b)?
    }
    c.s = value.to_owned().into();
    Ok(())
}
fn edit(b: &mut Block, lines: &[&str], n: &mut usize) -> io::Result<()> {
    let single = b.cells.len() == 1;
    for c in &mut b.cells {
        if let Some(children) = &mut c.content {
            let prior = children.clone();
            for child in Rc::make_mut(children) {
                edit(child, lines, n)?
            }
            if *children != prior && !c.s.is_empty() {
                c.s = Cell::from_blocks((**children).clone()).s;
            }
        } else {
            let line = *lines.get(*n).ok_or_else(ambiguous)?;
            let raw = if single && *n == 0 {
                line
            } else {
                line.strip_prefix(&format!("[{}] ", *n + 1))
                    .ok_or_else(ambiguous)?
            };
            *n += 1;
            if leaf(&c.s) != raw {
                if b.kind == Kind::Math || b.kind == Kind::Picture {
                    return Err(ambiguous());
                }
                let mut parsed = String::new();
                let mut chars = raw.chars();
                while let Some(ch) = chars.next() {
                    parsed.push(if ch == '\\' {
                        match chars.next() {
                            Some('n') => '\n',
                            Some('r') => '\r',
                            Some('\\') => '\\',
                            _ => return Err(ambiguous()),
                        }
                    } else {
                        ch
                    });
                }
                update(c, &parsed)?;
            }
        }
    }
    Ok(())
}
fn keys(base: &Base) -> impl Iterator<Item = (usize, &str)> {
    (0..base.len()).filter_map(|i| {
        let head = base.raw(i).lines().next()?.trim_start_matches('\u{feff}');
        if !head.starts_with("~~~") {
            return None;
        }
        Some((i, head.trim_start_matches('~').strip_prefix("wn1-")?))
    })
}
pub(crate) type Rows = BTreeMap<usize, Vec<u8>>;
pub(crate) fn read(dir: &Path, base: &Base) -> io::Result<(Rows, bool)> {
    let mut rows = Rows::new();
    let mut changed = false;
    if !base.text().contains("~~~wn1-") {
        return Ok((rows, false));
    }
    for (i, key) in keys(base) {
        let mut native = load(dir, key)?;
        let code = base.decode(i);
        let text = &code.cells[0].s;
        let raw = base.raw(i).trim_end();
        let start = raw.lines().next().ok_or_else(invalid)?;
        let fence = start.trim_end_matches(key).trim_end_matches("wn1-");
        if code.kind != Kind::Code
            || !raw.ends_with(&format!("\n{fence}"))
            || code.language() != format!("wn1-{key}")
        {
            return Err(ambiguous());
        }
        if visible(&native) != *text {
            let lines = text.split('\n').collect::<Vec<_>>();
            let mut n = 0;
            edit(&mut native, &lines, &mut n)?;
            if n != lines.len() || !crate::rich::valid(&native) || visible(&native) != *text {
                return Err(ambiguous());
            }
            changed = true;
        }
        rows.insert(i, serde_json::to_vec(&native)?);
    }
    Ok((rows, changed))
}
pub(super) fn protect(before: &Base, after: &Base) -> io::Result<()> {
    if before.text().contains("~~~wn1-")
        && !keys(before).map(|(_, k)| k).eq(keys(after).map(|(_, k)| k))
    {
        return Err(ambiguous());
    }
    Ok(())
}
pub(crate) fn publish(blocks: &mut Blocks, path: &Path, dir: &Path) -> io::Result<()> {
    for i in 0..blocks.len() {
        if blocks.source_at(i).is_some() {
            continue;
        }
        let b = blocks.read(i);
        if !markdown::needs_extension(&b) {
            continue;
        }
        let key = record(dir, &b)?;
        let mut proxy = Block::plain(Cell {
            s: visible(&b).into(),
            ..Default::default()
        });
        proxy.uid = b.uid;
        proxy.kind = Kind::Code;
        proxy.extras = Some(Box::new(Extras {
            language: format!("wn1-{key}"),
            ..Default::default()
        }));
        blocks.splice(i, 1, &[proxy]);
    }
    markdown::export_copy(blocks, path)
}
