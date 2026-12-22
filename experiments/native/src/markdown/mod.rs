// M1: immutable, private Markdown bases + the editor's existing sparse overlay.
// Input files are never mapped or opened for writing. The worker freezes bytes
// in an unlinked temporary file before indexing, so external replacements are safe.
mod codec;
mod export;
use crate::model::{Block, Cell, Extras, Kind};
pub(crate) use export::export_copy;
use memmap2::Mmap;
use std::{
    fs::File,
    io::{self, Error, Read, Write},
    path::Path,
    sync::Arc,
};
pub(crate) const TAG: u32 = 1 << 31;
const RAW: u32 = 1 << 31;
const LIMIT: usize = 64 * 1024 * 1024;
const MAX_ROWS: usize = 300_000;
const GROUP: usize = 30 * 1024;
const PIECE: usize = 16 * 1024;
const BOM: &str = "\u{feff}";
pub(crate) struct Base {
    pub id: i64,
    #[cfg(feature = "mdsync")]
    pub(crate) ids: Vec<u64>,
    data: Mmap,
    // Keep immutable offsets with the private file-backed data. A file read
    // is never needed on the UI thread to recover an evicted block index.
    index: Option<Mmap>,
}
fn err(reason: &str) -> Error {
    Error::new(io::ErrorKind::InvalidData, reason)
}
fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().unwrap())
}
impl Base {
    pub fn index(&self) -> &[u8] {
        self.index.as_deref().unwrap_or_default()
    }
    fn map_index(index: &[u8]) -> io::Result<Option<Mmap>> {
        if index.is_empty() {
            return Ok(None);
        }
        let mut file = tempfile::tempfile()?;
        file.write_all(index)?;
        // SAFETY: private anonymous file, never modified after mapping.
        unsafe { Mmap::map(&file).map(Some) }
    }
    pub fn len(&self) -> usize {
        self.index().len() / 8
    }
    pub fn bytes(&self) -> &[u8] {
        &self.data[1..]
    }
    pub fn text(&self) -> &str {
        // SAFETY: freeze validates all UTF-8; only the read-only private map survives.
        unsafe { std::str::from_utf8_unchecked(self.bytes()) }
    }
    fn start(&self, i: usize) -> usize {
        if i == self.len() {
            self.bytes().len()
        } else {
            word(&self.index()[i * 8..]) as usize
        }
    }
    pub fn raw(&self, i: usize) -> &str {
        &self.text()[self.start(i)..self.start(i + 1)]
    }
    fn flags(&self, i: usize) -> u32 {
        word(&self.index()[i * 8 + 4..])
    }
    pub fn estimate(&self, i: usize) -> f32 {
        (self.flags(i) & !RAW) as f32
    }
    pub fn opaque(&self, i: usize) -> bool {
        self.flags(i) & RAW != 0
    }
    pub fn opaque_count(&self) -> usize {
        (0..self.len()).filter(|&i| self.opaque(i)).count()
    }
    pub fn uid(&self, i: usize) -> u64 {
        #[cfg(feature = "mdsync")]
        if let Some(&v) = self.ids.get(i) {
            return v;
        }
        (1u64 << 63) | ((self.id as u64) << 32) | (i as u64 + 1)
    }
    pub fn origin(&self, uid: u64) -> Option<usize> {
        #[cfg(feature = "mdsync")]
        if !self.ids.is_empty() {
            let at = (uid as u32).wrapping_sub(1) as usize;
            if self.ids.get(at) == Some(&uid) {
                return Some(at);
            }
            return self.ids.iter().position(|&v| v == uid);
        }
        let i = (uid as u32).checked_sub(1)? as usize;
        (i < self.len() && self.uid(i) == uid).then_some(i)
    }
    pub fn decode(&self, i: usize) -> Block {
        let raw = self.raw(i);
        let mut b = if self.opaque(i) {
            literal(raw)
        } else {
            codec::parse(raw).unwrap_or_else(|| literal(raw))
        };
        b.uid = self.uid(i);
        b
    }
    pub fn open(path: &Path, id: i64) -> io::Result<Arc<Self>> {
        let meta = path.symlink_metadata()?;
        if !meta.is_file() || meta.len() > LIMIT as u64 {
            return Err(err("仅支持 64 MiB 以内的本地普通文件"));
        }
        let mut input = File::open(path)?;
        let mut file = tempfile::tempfile()?;
        file.write_all(&[0])?;
        let n = io::copy(&mut (&mut input).take(LIMIT as u64 + 1), &mut file)?;
        let end = path.symlink_metadata()?;
        if n != meta.len()
            || n != end.len()
            || meta.modified()? != end.modified()?
            || !end.is_file()
        {
            return Err(err("文件读取期间发生变动，请重试"));
        }
        // Check content as well as size/mtime, including in-place saves.
        let mut base = Self::freeze(file, id, Vec::new())?;
        let mut again = File::open(path)?;
        let mut scratch = [0; 32768];
        for bytes in base.bytes().chunks(scratch.len()) {
            again.read_exact(&mut scratch[..bytes.len()])?;
            if &scratch[..bytes.len()] != bytes {
                return Err(err("文件正在保存，请重试"));
            }
        }
        if again.read(&mut scratch)? != 0 {
            return Err(err("文件正在保存，请重试"));
        }
        base.index = Self::map_index(&scan(base.text())?)?;
        Ok(Arc::new(base))
    }
    fn freeze(file: File, id: i64, index: Vec<u8>) -> io::Result<Self> {
        if !(1..=i32::MAX as i64).contains(&id) || file.metadata()?.len() > LIMIT as u64 + 1 {
            return Err(err("Markdown 快照超限"));
        }
        // SAFETY: this file was created by tempfile::tempfile, has no public path
        // or other writer, and the only handle is dropped on return.
        let data = unsafe { Mmap::map(&file)? };
        let s = std::str::from_utf8(&data[1..])
            .map_err(|_| err("仅接受 UTF-8 Markdown，原件未修改"))?;
        if s.contains('\0') {
            return Err(err("文件包含二进制数据"));
        }
        Ok(Self {
            #[cfg(feature = "mdsync")]
            ids: vec![],
            id,
            data,
            index: Self::map_index(&index)?,
        })
    }
    pub fn stored(file: File, id: i64, index: Vec<u8>) -> io::Result<Arc<Self>> {
        let b = Self::freeze(file, id, index)?;
        if b.len() == 0
            || b.len() > MAX_ROWS
            || !b.index().len().is_multiple_of(8)
            || b.start(0) != b.text().len() - b.text().trim_start_matches('\u{feff}').len()
        {
            return Err(err("Markdown 索引无效"));
        }
        let mut last = b.start(0);
        for i in 0..b.len() {
            let end = b.start(i + 1);
            if end < last
                || end - last > GROUP * 2
                || !b.text().is_char_boundary(end)
                || !(1. ..=10_000_000.).contains(&b.estimate(i))
            {
                return Err(err("Markdown 块边界无效"));
            }
            last = end;
        }
        Ok(Arc::new(b))
    }
}
fn literal(raw: &str) -> Block {
    let mut b = Block::plain(Cell {
        s: raw.trim_end_matches(['\r', '\n']).to_owned().into(),
        ..Default::default()
    });
    b.kind = Kind::Code;
    b.extras = Some(Box::new(Extras {
        language: "markdown".into(),
        ..Default::default()
    }));
    b
}

fn push(index: &mut Vec<u8>, start: usize, raw: bool, b: &Block) -> io::Result<()> {
    if index.len() / 8 >= MAX_ROWS {
        return Err(err("超过 30 万块，未导入"));
    }
    index.extend_from_slice(&(start as u32).to_le_bytes());
    index.extend_from_slice(&((b.estimate() as u32) | if raw { RAW } else { 0 }).to_le_bytes());
    Ok(())
}
fn verbatim(mut s: &str, mut at: usize, out: &mut Vec<u8>) -> io::Result<()> {
    while !s.is_empty() {
        let mut n = s.len().min(PIECE);
        if n < s.len() {
            while !s.is_char_boundary(n) {
                n -= 1;
            }
            if let Some(nl) = s[..n].rfind('\n') {
                n = nl + 1;
            }
        }
        push(out, at, true, &literal(&s[..n]))?;
        at += n;
        s = &s[n..];
    }
    Ok(())
}
fn group(s: &str, base: usize, out: &mut Vec<u8>) -> io::Result<()> {
    if s.len() > GROUP
        || s.bytes()
            .filter(|c| matches!(c, b'[' | b'<' | b'>' | b'|' | b'*' | b'_' | b'~' | b'\n'))
            .take(8193)
            .count()
            > 8192
    {
        return verbatim(s, base, out);
    }
    let starts = codec::starts(s);
    if starts.is_empty() {
        if s.trim().is_empty() {
            return push(out, base, false, &Block::plain(Cell::default()));
        }
        return verbatim(s, base, out);
    }
    for (i, &start) in starts.iter().enumerate() {
        let text = &s[start..starts.get(i + 1).copied().unwrap_or(s.len())];
        if let Some(block) = codec::parse(text) {
            push(out, base + start, false, &block)?;
        } else {
            verbatim(text, base + start, out)?
        }
    }
    Ok(())
}
// Use only explicit top-level restart points for large documents. Cross-document
// syntax is kept as source, never guessed by cutting at an arbitrary blank line.
pub fn scan(input: &str) -> io::Result<Vec<u8>> {
    let s = input.trim_start_matches(BOM);
    let offset = input.len() - s.len();
    let mut index = Vec::new();
    if s.is_empty() {
        push(&mut index, offset, false, &Block::plain(Cell::default()))?;
        return Ok(index);
    }
    let mut start = 0;
    let mut pos = 0;
    let mut blank = true;
    let mut fence: Option<(u8, usize)> = None;
    let mut uncertain = false;
    let mut front = s.starts_with("---\n")
        || s.starts_with("---\r\n")
        || s.starts_with("+++\n")
        || s.starts_with("+++\r\n");
    let marker = if s.starts_with("---") { "---" } else { "+++" };
    for raw in s.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\r', '\n']);
        let next = pos + raw.len();
        if front {
            if pos > 0 && (line == marker || (marker == "---" && line == "...")) {
                verbatim(&s[..next], offset, &mut index)?;
                start = next;
                front = false;
            }
            pos = next;
            continue;
        }
        let t = line.trim_start_matches([' ', '\t']);
        let c = t.as_bytes().first().copied().unwrap_or(0);
        let run = t.bytes().take_while(|&z| z == c).count();
        if let Some((a, n)) = fence {
            if c == a && run >= n && t[run..].trim().is_empty() && line.len() - t.len() <= 3 {
                fence = None;
            }
        } else {
            if s.len() > GROUP
                && blank
                && pos - start >= GROUP * 2 / 3
                && line == t
                && !t.is_empty()
                && ((c == b'#' && run <= 6 && t[run..].starts_with(' '))
                    || t.chars().next().is_some_and(|z| z.is_alphabetic()))
            {
                group(&s[start..pos], offset + start, &mut index)?;
                start = pos;
            }
            if matches!(c, b'~' | 96) && run >= 3 && line.len() - t.len() <= 3 {
                fence = Some((c, run));
            } else if (t.starts_with('<')
                && !(cfg!(feature = "mdsync") && t == "<!-- wn:empty -->"))
                || (t.starts_with('[')
                    && !t.starts_with("[ ] ")
                    && !t.starts_with("[x] ")
                    && !t.starts_with("[X] "))
                || t.contains("]:")
                || t.contains("~~~")
                || t.as_bytes().windows(3).any(|p| p == [96; 3])
            {
                uncertain = true;
            }
        }
        blank = t.is_empty();
        pos = next;
    }
    if front || (uncertain && s.len() > GROUP) {
        index.clear();
        verbatim(s, offset, &mut index)?;
    } else if start < s.len() {
        group(&s[start..], offset + start, &mut index)?;
    }
    Ok(index)
}
#[cfg(test)]
mod tests;

#[cfg(feature = "mdsync")]
pub(crate) fn asset_key(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(feature = "mdsync")]
pub(crate) fn safe_ext(s: &str) -> bool {
    matches!(s, "png" | "jpg" | "gif" | "webp" | "tiff" | "bmp")
}
#[cfg(feature = "mdsync")]
pub(crate) fn image_ext(bytes: &[u8]) -> Option<&'static str> {
    use image::ImageFormat::*;
    match image::guess_format(bytes).ok()? {
        Png => Some("png"),
        Jpeg => Some("jpg"),
        Gif => Some("gif"),
        WebP => Some("webp"),
        Tiff => Some("tiff"),
        Bmp => Some("bmp"),
        _ => None,
    }
}

#[cfg(feature = "mdsync")]
pub(crate) use export::needs_extension;
