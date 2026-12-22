// A backup is a bounded manifest and an ordered stream of exact files.
// It contains no executable instructions or externally chosen destinations.
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{BufReader, BufWriter, Read};
use sync::files::{safe_dir, sync_dir};

const MAGIC: &[u8; 8] = b"WNPK0001";
const MAX_MANIFEST: usize = 32 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
struct Manifest {
    version: u32,
    revision: i64,
    pages: usize,
    files: Vec<Entry>,
}
#[derive(Serialize, Deserialize)]
struct Entry {
    name: String,
    len: u64,
    sha: [u8; 32],
}
fn bad() -> Error {
    Error::new(io::ErrorKind::InvalidData, "备份内容、路径或校验值异常")
}
fn normal(name: &str) -> bool {
    let mut parts = name.split('/');
    let first = parts.next().unwrap_or("");
    (matches!(name, "workspace.sqlite3" | "preferences.json")
        || matches!(first, "Notes" | "SyncHistory") && parts.clone().next().is_some())
        && name.len() <= 4096
        && name.split('/').all(|s| {
            !s.is_empty()
                && !matches!(s, "." | "..")
                && !s.contains(['\\', ':', '\0'])
                && !s.ends_with([' ', '.'])
        })
}
fn check_file(path: &Path) -> io::Result<fs::Metadata> {
    let m = path.symlink_metadata()?;
    if !m.is_file() {
        return Err(bad());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err(bad());
        }
    }
    Ok(m)
}
fn list(dir: &Path) -> io::Result<BTreeMap<String, PathBuf>> {
    inventory(dir, false)
}
fn inventory(dir: &Path, notes_only: bool) -> io::Result<BTreeMap<String, PathBuf>> {
    let mut files = BTreeMap::new();
    let mut todo = vec![];
    for n in ["Notes", "SyncHistory", "preferences.json"] {
        if notes_only && n != "Notes" {
            continue;
        }
        let path = dir.join(n);
        match path.symlink_metadata() {
            Ok(_) => todo.push(path),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
    }
    while let Some(path) = todo.pop() {
        let m = path.symlink_metadata()?;
        if m.is_dir() {
            safe_dir(&path)?;
            for item in fs::read_dir(path)? {
                let p = item?.path();
                if p.file_name().is_some_and(|s| s == ".DS_Store") {
                    continue;
                }
                todo.push(p)
            }
        } else {
            check_file(&path)?;
            let relative = path
                .strip_prefix(dir)
                .map_err(|_| bad())?
                .to_str()
                .ok_or_else(bad)?;
            let name = if cfg!(windows) {
                relative.replace('\\', "/")
            } else {
                relative.to_owned()
            };
            if !normal(&name) {
                return Err(bad());
            }
            files.insert(name, path);
        }
    }
    Ok(files)
}
fn stream(input: &mut impl Read, out: &mut impl Write, mut remaining: u64) -> io::Result<[u8; 32]> {
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    while remaining != 0 {
        let n = (buf.len() as u64).min(remaining) as usize;
        input.read_exact(&mut buf[..n])?;
        hash.update(&buf[..n]);
        out.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    Ok(hash.finalize().into())
}
fn verify_file(entry: &Entry, path: &Path, output: &mut impl Write) -> io::Result<()> {
    if check_file(path)?.len() != entry.len
        || stream(&mut File::open(path)?, output, entry.len)? != entry.sha
        || check_file(path)?.len() != entry.len
    {
        return Err(Error::other("备份期间文件发生变化，请重试"));
    }
    Ok(())
}
fn backups(home: &Path) -> io::Result<PathBuf> {
    let path = home.join("Backups");
    fs::create_dir_all(&path)?;
    safe_dir(&path)?;
    Ok(path)
}
impl Database {
    pub(super) fn pack(&self, home: &Path, kind: &str) -> io::Result<PathBuf> {
        let folder = backups(home)?;
        let stamp:String=self.con.query_row("SELECT strftime('%Y%m%d-%H%M%f','now','localtime') || '-' || lower(hex(randomblob(4)))",[],|r|r.get(0)).map_err(Error::other)?;
        let dest = folder.join(format!("{stamp}-{kind}.wnbackup"));
        let work = tempfile::tempdir_in(&folder)?;
        let snapshot = work.path().join("workspace.sqlite3");
        self.con
            .execute("VACUUM main INTO ?", [snapshot.to_str().ok_or_else(bad)?])
            .map_err(Error::other)?;
        let mut paths = list(&self.dir)?;
        paths.insert("workspace.sqlite3".into(), snapshot);
        let mut manifest = Manifest {
            version: 1,
            revision: self.version,
            pages: self.tree()?.pages.len(),
            files: vec![],
        };
        for (name, p) in &paths {
            let len = check_file(p)?.len();
            let sha = stream(&mut File::open(p)?, &mut io::sink(), len)?;
            manifest.files.push(Entry {
                name: name.clone(),
                len,
                sha,
            });
        }
        let bytes = serde_json::to_vec(&manifest)?;
        if bytes.len() > MAX_MANIFEST {
            return Err(bad());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(&folder)?;
        {
            let mut out = BufWriter::new(&mut tmp);
            out.write_all(MAGIC)?;
            out.write_all(&(bytes.len() as u64).to_le_bytes())?;
            out.write_all(&Sha256::digest(&bytes))?;
            out.write_all(&bytes)?;
            for item in &manifest.files {
                verify_file(item, &paths[&item.name], &mut out)?
            }
            out.flush()?;
        }
        tmp.as_file().sync_all()?;
        paths.remove("workspace.sqlite3");
        if list(&self.dir)? != paths {
            return Err(Error::other("目录在备份期间发生变化，请重试"));
        }
        for item in &manifest.files {
            if let Some(p) = paths.get(&item.name) {
                verify_file(item, p, &mut io::sink())?
            }
        }
        unpack(tmp.path(), None)?;
        tmp.persist_noclobber(&dest).map_err(|e| e.error)?;
        sync_dir(&folder)?;
        Ok(dest)
    }
    pub(super) fn daily(&self, home: &Path) -> io::Result<()> {
        if self.version <= 1 {
            return Ok(());
        }
        let today: String = self
            .con
            .query_row("SELECT strftime('%Y%m%d','now','localtime')", [], |r| {
                r.get(0)
            })
            .map_err(Error::other)?;
        let mut items = fs::read_dir(backups(home)?)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .is_some_and(|v| v.to_string_lossy().ends_with("-daily.wnbackup"))
            })
            .collect::<Vec<_>>();
        if items
            .iter()
            .any(|p| p.file_name().unwrap().to_string_lossy().starts_with(&today))
        {
            return Ok(());
        }
        self.pack(home, "daily")?;
        items.sort();
        for p in items.iter().rev().skip(6) {
            let _ = fs::remove_file(p);
        }
        Ok(())
    }
}
fn unpack(path: &Path, dest: Option<&Path>) -> io::Result<Manifest> {
    let size = check_file(path)?.len();
    let mut reader = BufReader::new(File::open(path)?);
    let mut head = [0; 48];
    reader.read_exact(&mut head)?;
    let len = u64::from_le_bytes(head[8..16].try_into().unwrap()) as usize;
    if &head[..8] != MAGIC || len > MAX_MANIFEST || size < 48 + len as u64 {
        return Err(bad());
    }
    let mut buf = vec![0; len];
    reader.read_exact(&mut buf)?;
    if Sha256::digest(&buf)[..] != head[16..] {
        return Err(bad());
    }
    let m: Manifest = serde_json::from_slice(&buf)?;
    drop(buf);
    let mut total = 48 + len as u64;
    let mut seen = std::collections::HashSet::new();
    for item in &m.files {
        if !normal(&item.name) || !seen.insert(&item.name) {
            return Err(bad());
        }
        total = total.checked_add(item.len).ok_or_else(bad)?;
    }
    if m.version != 1 || total != size || !m.files.iter().any(|e| e.name == "workspace.sqlite3") {
        return Err(bad());
    }
    for item in &m.files {
        let digest = if let Some(dir) = dest {
            let file = dir.join(&item.name);
            let parent = file.parent().ok_or_else(bad)?;
            fs::create_dir_all(parent)?;
            safe_dir(parent)?;
            if !parent.canonicalize()?.starts_with(dir.canonicalize()?) {
                return Err(bad());
            }
            let mut f = File::create_new(&file)?;
            let sha = stream(&mut reader, &mut f, item.len)?;
            f.sync_all()?;
            sync_dir(parent)?;
            sha
        } else {
            stream(&mut reader, &mut io::sink(), item.len)?
        };
        if digest != item.sha {
            return Err(bad());
        }
    }
    if let Some(dir) = dest {
        for n in ["Notes", "SyncHistory"] {
            fs::create_dir_all(dir.join(n))?
        }
        sync_dir(dir)?;
    }
    Ok(m)
}
pub(super) fn active(home: &Path) -> io::Result<PathBuf> {
    let ptr = home.join("CURRENT");
    if !ptr.try_exists()? {
        return Ok(home.to_owned());
    }
    if check_file(&ptr)?.len() > 100 {
        return Err(bad());
    }
    let name = fs::read_to_string(ptr)?;
    if !name.starts_with("generation-")
        || !name.bytes().all(|x| x.is_ascii_alphanumeric() || x == b'-')
    {
        return Err(bad());
    }
    let live = home.join(name);
    safe_dir(&live)?;
    check_file(&live.join("workspace.sqlite3"))?;
    Ok(live)
}
fn validate(dir: &Path, m: &Manifest) -> io::Result<()> {
    let path = dir.join("workspace.sqlite3");
    let con = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(Error::other)?;
    con.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA cache_size=-256; PRAGMA temp_store=FILE")
        .map_err(Error::other)?;
    let integrity: String = con
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(Error::other)?;
    let schema: i64 = con
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(Error::other)?;
    let unsafe_schema:bool=con.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type IN ('trigger','view') OR sql LIKE 'CREATE VIRTUAL%') OR EXISTS(SELECT 1 FROM pragma_foreign_key_check)",[],|r|r.get(0)).map_err(Error::other)?;
    if integrity != "ok" || unsafe_schema || schema != SCHEMA {
        return Err(bad());
    }
    let (version, data): (i64, Vec<u8>) = con
        .query_row("SELECT revision,tree FROM workspace WHERE id=1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .map_err(Error::other)?;
    let tree: Tree = serde_json::from_slice(&data)?;
    if !tree.validate() || version != m.revision || m.pages != tree.pages.len() {
        return Err(bad());
    }
    // Convert the working copy's relative path separators only. Never
    // change a live workspace or modify a file in the backup.
    if con
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_files WHERE instr(path,?1)>0)",
            [if cfg!(windows) { "/" } else { "\\" }],
            |r| r.get::<_, bool>(0),
        )
        .map_err(Error::other)?
    {
        let mut copy = Connection::open(&path).map_err(Error::other)?;
        copy.execute_batch("PRAGMA trusted_schema=OFF;")
            .map_err(Error::other)?;
        let tx = copy.transaction().map_err(Error::other)?;
        let pair = if cfg!(windows) {
            ["/", "\\"]
        } else {
            ["\\", "/"]
        };
        tx.execute(
            "UPDATE sync_files SET path=replace(path,?1,?2) WHERE instr(path,?1)>0",
            pair,
        )
        .map_err(Error::other)?;
        tx.execute("UPDATE sync_ops SET path=replace(path,?1,?2),tmp=replace(tmp,?1,?2),old=replace(old,?1,?2)",pair).map_err(Error::other)?;
        tx.commit().map_err(Error::other)?;
    }
    let db = Database {
        con,
        version,
        _lock: File::open(&path)?,
        dir: dir.to_owned(),
        indexed: Default::default(),
    };
    for page in &tree.pages {
        if !page.cover.is_empty() && !page.cover.starts_with("scene-") {
            db.con
                .query_row(
                    "SELECT 1 FROM media WHERE id=? AND length(original)>0 AND length(preview)>0",
                    [&page.cover],
                    |_| Ok(()),
                )
                .map_err(Error::other)?;
        }
        let blocks = db.load(page.id)?.blocks()?;
        for block in blocks.iter() {
            if !crate::rich::valid(&block) {
                return Err(bad());
            }
            db.check_asset(&block)?;
        }
    }
    if dir.join("preferences.json").try_exists()? {
        let _: crate::local::settings::Preferences =
            serde_json::from_reader(File::open(dir.join("preferences.json"))?)?;
    }
    Ok(())
}
impl Storage {
    pub(crate) fn full(&self, kind: &'static str) -> Receiver<io::Result<PathBuf>> {
        let gate = self.pulse.clone();
        let home = self.home.clone();
        self.job(move |db| {
            let _guard = gate.gate.lock().unwrap();
            db.pack(&home, kind)
        })
    }
    pub(super) fn switch_to(&mut self, path: &Path) -> io::Result<(Tree, Blocks)> {
        if path.parent() != Some(backups(&self.home)?.as_path()) {
            return Err(bad());
        }
        let staged = tempfile::Builder::new()
            .prefix("generation-")
            .tempdir_in(&self.home)?;
        let m = unpack(path, Some(staged.path()))?;
        validate(staged.path(), &m)?;
        self.full("before-restore").recv().map_err(Error::other)??;
        let (mut next, tree, blocks) = Self::open_inner(staged.path(), &self.home, None)?;
        let mut pointer = tempfile::NamedTempFile::new_in(&self.home)?;
        pointer.write_all(staged.path().file_name().unwrap().as_encoded_bytes())?;
        pointer.as_file().sync_all()?;
        let _dir = staged.keep();
        sync_dir(&self.home)?;
        pointer
            .persist(self.home.join("CURRENT"))
            .map_err(|e| e.error)?;
        next.lock = self.lock.take();
        *self = next;
        if let Err(e) = sync_dir(&self.home) {
            eprintln!("CURRENT directory sync: {e}")
        }
        Ok((tree, blocks))
    }
}

pub(crate) fn import(mode: &str, source: &Path, dest: &Path) -> io::Result<()> {
    if dest.try_exists()? {
        return Err(Error::other("目标目录必须尚不存在"));
    }
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    let src = source.canonicalize()?;
    if parent.starts_with(&src) {
        return Err(bad());
    }
    let staged = tempfile::tempdir_in(parent)?;
    let dir = staged.path();
    let m = match mode {
        "--restore-backup" => unpack(&src, Some(dir))?,
        "--rebuild-notes" | "--migrate-workspace" => {
            let notes_only = mode == "--rebuild-notes";
            let source = if notes_only {
                src.clone()
            } else {
                active(&src)?
            };
            let _lock = if notes_only {
                None
            } else {
                let f = File::open(source.join("workspace.lock"))?;
                f.try_lock()
                    .map_err(|_| Error::other("迁移前请关闭源工作空间"))?;
                Some(f)
            };
            let original = if notes_only {
                source.parent().ok_or_else(bad)?
            } else {
                source.as_path()
            };
            if notes_only && source.file_name() != Some(std::ffi::OsStr::new("Notes")) {
                return Err(bad());
            }
            let copy = |name: &str, p: &Path| -> io::Result<()> {
                let target = dir.join(name);
                fs::create_dir_all(target.parent().unwrap())?;
                let len = check_file(p)?.len();
                let mut f = File::create_new(target)?;
                let sha = stream(&mut File::open(p)?, &mut f, len)?;
                f.sync_all()?;
                verify_file(
                    &Entry {
                        name: name.into(),
                        len,
                        sha,
                    },
                    p,
                    &mut io::sink(),
                )
            };
            for (name, p) in inventory(original, notes_only)? {
                if !notes_only || name.starts_with("Notes/") {
                    copy(&name, &p)?
                }
            }
            if notes_only {
                sync::catalog::rebuild(dir)?;
            } else {
                for name in ["workspace.sqlite3", "workspace.sqlite3-wal"] {
                    let p = source.join(name);
                    if p.try_exists()? {
                        copy(name, &p)?
                    }
                }
                check_file(&dir.join("workspace.sqlite3"))?;
                let mut c =
                    Connection::open(dir.join("workspace.sqlite3")).map_err(Error::other)?;
                c.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA cache_size=-256")
                    .map_err(Error::other)?;
                let tx = c.transaction().map_err(Error::other)?;
                let v: i64 = tx
                    .query_row("PRAGMA user_version", [], |r| r.get(0))
                    .map_err(Error::other)?;
                if !(1..=SCHEMA).contains(&v) {
                    return Err(bad());
                }
                if v == 1 {
                    tx.execute_batch(MARKDOWN_SCHEMA).map_err(Error::other)?;
                }
                if v < 3 {
                    tx.execute_batch(sync::SCHEMA).map_err(Error::other)?;
                    tx.execute_batch("INSERT INTO sync_files(page) SELECT page FROM docs; PRAGMA user_version=3;").map_err(Error::other)?;
                }
                tx.commit().map_err(Error::other)?;
            }
            let c = Connection::open(dir.join("workspace.sqlite3")).map_err(Error::other)?;
            let (revision, pages) = c
                .query_row(
                    "SELECT revision,(SELECT count(*) FROM docs) FROM workspace WHERE id=1",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(Error::other)?;
            Manifest {
                version: 1,
                revision,
                pages,
                files: vec![],
            }
        }
        _ => return Err(bad()),
    };
    validate(dir, &m)?;
    sync::files::exclusive(dir, dest)?;
    sync_dir(dest.canonicalize()?.parent().ok_or_else(bad)?)
}
