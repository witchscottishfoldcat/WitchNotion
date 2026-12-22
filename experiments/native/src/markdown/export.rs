use super::*;
use crate::{model::units, store::Blocks};
use std::io::BufWriter;

fn unsupported(i: usize) -> Error {
    err(&format!(
        "第 {} 块无法无损转换，已停止导出。本机内容仍保留，请使用完整备份。",
        i + 1
    ))
}

fn escape(text: &str, code: bool) -> String {
    if code {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_ascii_punctuation() {
            out.push('\\')
        }
        out.push(ch)
    }
    out
}
fn inline(c: &Cell) -> Option<String> {
    if c.content.is_some() {
        return None;
    }
    let mut out = String::new();
    let mut points = vec![0, units(&c.s)];
    for r in &c.runs {
        if r.color != 0 || r.flags & !23 != 0 {
            return None;
        }
        points.extend([r.a, r.b]);
    }
    for a in c.links() {
        if a.mention || !crate::rich::safe_url(&a.target) {
            return None;
        }
        points.extend([a.a, a.b]);
    }
    points.sort_unstable();
    points.dedup();
    let mut chars = c.s.chars().peekable();
    let mut cursor = 0;
    for pair in points.windows(2) {
        let start = pair[0];
        let stop = pair[1];
        let flags = c
            .runs
            .iter()
            .filter(|r| r.a <= start && r.b >= stop)
            .fold(0, |a, r| a | r.flags);
        let url = c.links().iter().find(|r| r.a <= start && r.b >= stop);
        let mut value = String::new();
        while cursor < stop {
            let ch = chars.next()?;
            cursor += ch.len_utf16() as u32;
            value.push(ch);
        }
        if cursor != stop {
            return None;
        }
        let mut part = escape(&value, flags & 4 != 0);
        if flags & 4 != 0 {
            let marker = char::from(96);
            let n = part.split(|c| c != marker).map(str::len).max().unwrap_or(0) + 1;
            let delim = marker.to_string().repeat(n);
            part = format!("{delim} {part} {delim}");
        }
        for (mask, delim) in [(16, "~~"), (2, "*"), (1, "**")] {
            if flags & mask != 0 {
                part = format!("{delim}{part}{delim}");
            }
        }
        if let Some(a) = url {
            part = format!("[{part}](<{}>)", a.target);
        }
        out.push_str(&part)
    }
    Some(out)
}
fn encode(b: &Block) -> Option<String> {
    use Kind::*;
    if b.level != 0 || b.open || !crate::rich::valid(b) {
        return None;
    }
    #[cfg(feature = "mdsync")]
    if b.kind == Picture
        && let Some(key) = b
            .extras
            .as_ref()
            .and_then(|e| e.asset.as_deref())
            .filter(|v| asset_key(v))
    {
        let ext = if b.language().is_empty() {
            "png"
        } else {
            b.language()
        };
        if !safe_ext(ext) {
            return None;
        }
        return Some(format!("![WitchNotion](assets/wn-{key}.{ext})"));
    }
    if b.kind == Code {
        let text = &b.cells[0].s;
        let n = text.split(|c| c != '~').map(str::len).max().unwrap_or(0) + 1;
        let fence = "~".repeat(n.max(3));
        return Some(format!("{fence}{}\n{text}\n{fence}", b.language()));
    }
    let items = b.cells.iter().map(inline).collect::<Option<Vec<_>>>()?;
    let first = &items[0];
    Some(match b.kind {
        P => first.clone(),
        H1 | H2 | Heading(_) => {
            let n = match b.kind {
                H1 => 1,
                H2 => 2,
                Heading(n) => n,
                _ => unreachable!(),
            };
            format!("{} {first}", "#".repeat(n as usize))
        }
        Quote => first
            .split('\n')
            .map(|s| format!("> {s}"))
            .collect::<Vec<_>>()
            .join("\n"),
        Rule => "---".to_owned(),
        Bullets | Numbers | Tasks => {
            let mut lines = vec![];
            let mut counters = [0; 9];
            for (c, value) in b.cells.iter().zip(items) {
                let d = c.depth as usize;
                counters[d + 1..].fill(0);
                let marker = match c.role.unwrap_or(b.kind) {
                    Tasks => if c.checked { "- [x]" } else { "- [ ]" }.to_owned(),
                    Numbers => {
                        counters[d] += 1;
                        format!("{}.", counters[d])
                    }
                    Bullets => "-".into(),
                    _ => return None,
                };
                lines.push(format!("{}{marker} {value}", "    ".repeat(d)));
            }
            lines.join("\n")
        }
        Table => {
            let mut lines = vec![];
            for (i, row) in items.chunks(b.cols()).enumerate() {
                lines.push(format!("| {} |", row.join(" | ")));
                if i == 0 {
                    lines.push(format!("|{}", " --- |".repeat(b.cols())));
                }
            }
            lines.join("\n")
        }
        _ => return None,
    })
}
// Compare native content including annotations and structure. Page-scoped
// link IDs are not a portable Markdown property.
fn equal(mut a: Block, mut b: Block) -> bool {
    a.uid = 0;
    b.uid = 0;
    if a.kind == Kind::Code
        && b.kind == Kind::Code
        && a.language() == b.language()
        && a.extras.is_none()
    {
        a.extras = b.extras.clone()
    }
    a == b
}
// Preserve delimiters, whitespace, reference spelling and hard breaks for
// single-cell edits. Accept a splice only when re-parsing recovers the full
// native block. Ambiguous mappings fall back to the checked serializer.
fn patch(raw: &str, old: &Block, new: &Block) -> Option<String> {
    if old.kind != new.kind || old.cells.len() != new.cells.len() {
        return None;
    }
    let mut changed = old.cells.iter().zip(&new.cells).filter(|(a, b)| a != b);
    let (before, after) = changed.next()?;
    if changed.next().is_some() {
        return None;
    }
    let a = before.s.as_ref();
    let b = after.s.as_ref();
    if a == b {
        return None;
    }
    let prefix: usize = a
        .chars()
        .zip(b.chars())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum();
    let tail: usize = a[prefix..]
        .chars()
        .rev()
        .zip(b[prefix..].chars().rev())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum();
    let mut offset = 0;
    let single = old.cells.len() == 1;
    for (event, range) in codec::parser(raw).into_offset_iter() {
        use pulldown_cmark::Event;
        let value = match event {
            Event::SoftBreak | Event::HardBreak => {
                offset += 1;
                continue;
            }
            Event::Code(v) => {
                offset += v.len();
                continue;
            }
            Event::Text(v) => v,
            _ => continue,
        };
        let at = offset;
        offset += value.len();
        if raw.get(range.clone())? != value.as_ref() {
            continue;
        }
        let from = if single {
            at
        } else if a == value.as_ref() && raw.match_indices(a).take(2).count() == 1 {
            0
        } else {
            continue;
        };
        if prefix < from || a.len() - tail > from + value.len() {
            continue;
        }
        let mut candidate = raw.to_owned();
        let change = range.start + (prefix - from)..range.start + (a.len() - tail - from);
        if candidate.get(change.clone())? != a.get(prefix..a.len() - tail)? {
            continue;
        }
        candidate.replace_range(change, &b[prefix..b.len() - tail]);
        if let Some(block) = codec::parse(&candidate)
            && equal(block, new.clone())
        {
            return Some(candidate);
        }
    }
    None
}

// A typed and then deleted character leaves a materialized overlay row.
// The original bytes still win when identity, text, formatting and extras match.
#[cfg(feature = "mdsync")]
impl Blocks {
    pub(crate) fn exact_source(&self, i: usize) -> Option<usize> {
        self.source_at(i).or_else(|| {
            let b = self.base.as_ref()?;
            if i >= b.len() || self.stable_id(i) != b.uid(i) {
                return None;
            }
            (*self.read(i) == b.decode(i)).then_some(i)
        })
    }
}
fn write_copy(blocks: &Blocks, out: &mut impl Write) -> io::Result<bool> {
    let base = blocks.base.as_deref();
    let mut original = base.is_some_and(|b| b.len() == blocks.len());
    let mut eol = "\n";
    if let Some(b) = base {
        out.write_all(&b.bytes()[..b.start(0)])?;
        if b.text()
            .split_once('\n')
            .is_some_and(|(line, _)| line.ends_with('\r'))
        {
            eol = "\r\n";
        }
    }
    let mut prev = None;
    for i in 0..blocks.len() {
        #[cfg(feature = "mdsync")]
        let src = blocks.exact_source(i);
        #[cfg(not(feature = "mdsync"))]
        let src = blocks.source_at(i);
        original &= src == Some(i);
        if let Some((b, j)) = base.zip(src) {
            if let Some(last) = prev
                && last + 1 != j
                && !b.raw(last).ends_with("\n\n")
                && !b.raw(last).ends_with("\r\n\r\n")
            {
                out.write_all(eol.as_bytes())?;
                if !b.raw(last).ends_with('\n') {
                    out.write_all(eol.as_bytes())?
                }
            }
            out.write_all(b.raw(j).as_bytes())?;
            prev = Some(j);
            continue;
        }
        let block = blocks.read(i);
        let prior = base.and_then(|b| b.origin(block.uid).map(|j| (b, j)));
        if let Some((b, last)) = base.zip(prev.take())
            && !prior.is_some_and(|(_, j)| j == last + 1)
        {
            let raw = b.raw(last);
            if !raw.ends_with('\n') {
                out.write_all(eol.as_bytes())?;
            }
            if !raw.ends_with("\n\n") && !raw.ends_with("\r\n\r\n") {
                out.write_all(eol.as_bytes())?;
            }
        }
        if let Some((b, j)) = prior
            && !b.opaque(j)
            && let Some(candidate) = patch(b.raw(j), &b.decode(j), &block)
            && (i + 1 == blocks.len() || candidate.ends_with('\n'))
        {
            out.write_all(candidate.as_bytes())?;
            prev = Some(j);
            continue;
        }
        let value = if let Some((b, j)) = prior
            && b.opaque(j)
            && block.kind == Kind::Code
            && block.language() == "markdown"
        {
            block.cells[0].s.to_string()
        } else {
            encode(&block).ok_or_else(|| unsupported(i))?
        };
        let local = prior.map(|(b, j)| b.raw(j));
        let nl = if local.is_some_and(|s| s.contains("\r\n")) {
            "\r\n"
        } else {
            eol
        };
        #[cfg(feature = "mdsync")]
        let value = if value.is_empty() && block.kind == Kind::P && blocks.len() > 1 {
            "<!-- wn:empty -->".to_owned()
        } else {
            value
        };
        let value = value.replace('\n', nl);
        out.write_all(value.as_bytes())?;
        let mut lines = 0;
        if let Some(raw) = local {
            let suffix = &raw[raw.trim_end_matches(['\n', '\r']).len()..];
            out.write_all(suffix.as_bytes())?;
            lines = suffix.matches('\n').count();
        }
        if i + 1 < blocks.len() {
            let adjacent = prior.is_some_and(|(_, j)| blocks.source_at(i + 1) == Some(j + 1));
            for _ in lines..if adjacent { 1 } else { 2 } {
                out.write_all(nl.as_bytes())?
            }
        } else if local.is_none() {
            out.write_all(nl.as_bytes())?;
        }
    }
    Ok(original)
}
pub(crate) fn export_copy(blocks: &Blocks, path: &Path) -> io::Result<()> {
    if path.try_exists()? {
        return Err(err("目标已存在，请另选新文件名。不会覆盖原件。"));
    }
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    let original = {
        let mut w = BufWriter::new(tmp.as_file_mut());
        let same = write_copy(blocks, &mut w)?;
        w.flush()?;
        same
    };
    tmp.as_file().sync_all()?;
    // Verification is independent of the input and happens before publication.
    let check = Base::open(tmp.path(), 1)?;
    if original {
        if check.bytes() != blocks.base.as_ref().unwrap().bytes() {
            return Err(err("原文校验失败"));
        }
    } else {
        if check.len() != blocks.len() {
            return Err(err("块边界变化，无法无损导出。请使用完整备份。"));
        }
        for i in 0..blocks.len() {
            if let Some(b) = &blocks.base
                && let Some(j) = blocks.source_at(i)
                && b.raw(j) == check.raw(i)
                && b.opaque(j) == check.opaque(i)
            {
                continue;
            }
            if !equal(blocks.read(i).into_owned(), check.decode(i)) {
                return Err(unsupported(i));
            }
        }
    }
    tmp.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(feature = "mdsync")]
pub(crate) fn needs_extension(b: &Block) -> bool {
    if b.kind == Kind::P
        && b.cells.len() == 1
        && b.cells[0] == Cell::default()
        && b.extras.is_none()
        && b.level == 0
        && !b.open
    {
        return false;
    }
    !encode(b)
        .and_then(|v| codec::parse(&v))
        .is_some_and(|v| equal(b.clone(), v))
}
