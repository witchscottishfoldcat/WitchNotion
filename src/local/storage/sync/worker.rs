use super::*;
use rusqlite::OpenFlags;
use std::io::ErrorKind;
type Stamp = (u64, SystemTime);
#[derive(Clone)]
struct Binding {
    id: Id,
    name: String,
    title: String,
    rev: i64,
    dirty: bool,
    key: String,
    hold: String,
}
pub(super) struct Engine {
    con: Connection,
    pub root: PathBuf,
    history: PathBuf,
    catalog_rev: Option<i64>,
    pub(super) editing_title: Id,
    cache: HashMap<String, (Stamp, String)>,
    #[cfg(test)]
    pub interrupt: bool,
}
fn ioerr(e: rusqlite::Error) -> Error {
    Error::other(e)
}
fn changed() -> Error {
    Error::other("文件或本机版本已变化，等待重新核对")
}
fn name_of(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .take(120)
        .collect()
}

impl Engine {
    pub(super) fn open(dir: &Path) -> io::Result<Self> {
        let con = Connection::open_with_flags(
            dir.join("workspace.sqlite3"),
            OpenFlags::SQLITE_OPEN_READ_WRITE,
        )
        .map_err(ioerr)?;
        con.busy_timeout(Duration::from_millis(600))
            .map_err(ioerr)?;
        con.execute_batch("PRAGMA cache_size=-192; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON; PRAGMA temp_store=FILE;").map_err(ioerr)?;
        let root = dir.join("Notes");
        let history = dir.join("SyncHistory");
        if !root.try_exists()? {
            let existing: bool = con
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sync_files WHERE path IS NOT NULL)",
                    [],
                    |r| r.get(0),
                )
                .map_err(ioerr)?;
            if existing {
                return Err(Error::other("Notes 文件夹已移走，请还原目录后重新启动"));
            }
            fs::create_dir(&root)?;
        }
        safe_dir(&root)?;
        fs::create_dir_all(&history)?;
        safe_dir(&history)?;
        Ok(Self {
            con,
            root: root.canonicalize()?,
            history: history.canonicalize()?,
            cache: HashMap::new(),
            catalog_rev: None,
            editing_title: 0,
            #[cfg(test)]
            interrupt: false,
        })
    }
    pub(super) fn invalidate(&mut self, name: &str) {
        self.cache.remove(name);
    }
    fn bindings(&self) -> io::Result<Vec<Binding>> {
        self.con.prepare("SELECT page,coalesce(path,''),title,rev,dirty,hash,hold FROM sync_files ORDER BY page").map_err(ioerr)?
        .query_map([],|row|Ok(Binding{id:row.get(0)?,name:row.get(1)?,title:row.get(2)?,rev:row.get(3)?,dirty:row.get(4)?,key:row.get(5)?,hold:row.get(6)?})).map_err(ioerr)?
        .collect::<rusqlite::Result<_>>().map_err(ioerr)
    }
    fn check(&self, b: &Binding) -> io::Result<()> {
        let ok:bool=self.con.query_row("SELECT EXISTS(SELECT 1 FROM sync_files WHERE page=? AND rev=? AND path=? AND hash=? AND (SELECT paused FROM sync_settings)=0)",params![b.id,b.rev,b.name,b.key],|r|r.get(0)).map_err(ioerr)?;
        if ok { Ok(()) } else { Err(changed()) }
    }
    fn next_root(&self) -> io::Result<Id> {
        self.con
            .query_row(
                "SELECT max(1073741824,coalesce(max(root),0))+1 FROM md_source",
                [],
                |r| r.get(0),
            )
            .map_err(ioerr)
    }
    fn unique(&self, title: &str, id: Id) -> io::Result<String> {
        let plain = filename(title, id);
        for i in 0..1000 {
            let name = if i == 0 {
                plain.clone()
            } else {
                format!("{}-{id}-{i}.md", plain.trim_end_matches(".md"))
            };
            if !resolve(&self.root, &name)?.try_exists()?
                && !self
                    .con
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM sync_files WHERE path=?1)",
                        [&name],
                        |r| r.get::<_, bool>(0),
                    )
                    .map_err(ioerr)?
            {
                return Ok(name);
            }
        }
        Err(Error::other("重名文件过多"))
    }
    fn pin(&self, file: &Path, key: &str) -> io::Result<()> {
        retain(&self.history, file, key)?;
        self.con
            .execute("INSERT OR IGNORE INTO sync_pinned VALUES(?)", [key])
            .map_err(ioerr)?;
        Ok(())
    }
    // Retain two prior confirmed versions per page. Explicit conflict
    // resolutions and displaced race versions are never pruned here.
    fn prune(&self) -> io::Result<()> {
        let mut q=self.con.prepare("SELECT seq,hash FROM sync_history h WHERE
          (SELECT count(*) FROM sync_history x WHERE x.page=h.page AND x.seq>h.seq LIMIT 3)>=3 LIMIT 8").map_err(ioerr)?;
        let retired = q
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
            .map_err(ioerr)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(ioerr)?;
        for (seq, key) in retired {
            let protected:bool=self.con.query_row("SELECT EXISTS(SELECT 1 FROM sync_files WHERE hash=?1 UNION ALL SELECT 1 FROM sync_pinned WHERE hash=?1 UNION ALL SELECT 1 FROM sync_history WHERE hash=?1 AND seq!=?2 UNION ALL SELECT 1 FROM sync_ops WHERE expected=?1 OR target=?1)",params![key,seq],|r|r.get(0)).map_err(ioerr)?;
            if !protected && let Ok(p) = historical(&self.history, &key) {
                let _ = fs::remove_file(p);
            }
            self.con
                .execute("DELETE FROM sync_history WHERE seq=?", [seq])
                .map_err(ioerr)?;
        }
        Ok(())
    }
    fn acknowledge(&self, b: &Binding, key: &str) -> io::Result<()> {
        let tx = self.con.unchecked_transaction().map_err(ioerr)?;
        let n = tx
            .execute(
                "UPDATE sync_files SET hash=?1,dirty=(rev!=?2),hold='' WHERE page=?3 AND path=?4",
                params![key, b.rev, b.id, b.name],
            )
            .map_err(ioerr)?;
        if n != 1 {
            return Err(changed());
        }
        tx.execute(
            "INSERT OR REPLACE INTO sync_history(page,hash) VALUES(?,?)",
            params![b.id, key],
        )
        .map_err(ioerr)?;
        tx.execute("DELETE FROM sync_ops WHERE page=?1", [b.id])
            .map_err(ioerr)?;
        tx.commit().map_err(ioerr)
    }

    fn finish(&self, id: Id) -> io::Result<()> {
        let (rev, name, expected, target, tmp, old): (i64, String, String, String, String, String) =
            self.con
                .query_row(
                    "SELECT rev,path,expected,target,tmp,old FROM sync_ops WHERE page=?1",
                    [id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                        ))
                    },
                )
                .map_err(ioerr)?;
        let path = resolve(&self.root, &name)?;
        let temp = resolve(&self.root, &tmp)?;
        let backup = resolve(&self.root, &old)?;
        if !ignored(&temp)
            || !ignored(&backup)
            || temp.parent() != path.parent()
            || backup.parent() != path.parent()
        {
            return Err(Error::other("同步日志路径无效"));
        }
        let current = if path.try_exists()? {
            hash(&path)?
        } else {
            String::new()
        };
        let displaced = if backup.try_exists()? {
            hash(&backup)?
        } else {
            String::new()
        };
        let installed = if expected.is_empty() {
            !temp.try_exists()?
        } else {
            displaced == expected
        };
        if installed {
            // A different current hash can be an editor save AFTER the swap.
            // The displaced version proves which bytes the swap replaced.
            // Acknowledge our archived target, then reconcile the newer bytes.
            historical(&self.history, &target)?;
            sync_dir(path.parent().unwrap())?;
            let b = Binding {
                id,
                name,
                rev,
                key: expected.clone(),
                title: String::new(),
                dirty: true,
                hold: String::new(),
            };
            self.acknowledge(&b, &target)?;
            if !expected.is_empty()
                && displaced == expected
                && hash(&backup).is_ok_and(|k| k == expected)
            {
                let _ = fs::remove_file(backup);
            }
        } else if temp.try_exists()?
            && hash(&temp)? == target
            && (temp == backup || displaced.is_empty())
            && current != target
        {
            // The process stopped before exchanging the files. Re-evaluate the
            // source on the next pass rather than replaying a stale write.
            self.con
                .execute("DELETE FROM sync_ops WHERE page=?1", [id])
                .map_err(ioerr)?;
            let _ = fs::remove_file(temp);
        } else {
            if !displaced.is_empty() {
                self.pin(&backup, &displaced)?;
            }
            let msg = format!(
                "替换时检测到并发修改，已暂停。恢复版本 {} 请检查 SyncHistory",
                displaced
            );
            let tx = self.con.unchecked_transaction().map_err(ioerr)?;
            tx.execute(
                "UPDATE sync_files SET hold=?1 WHERE page=?2",
                params![msg, id],
            )
            .map_err(ioerr)?;
            tx.execute("DELETE FROM sync_ops WHERE page=?1", [id])
                .map_err(ioerr)?;
            tx.commit().map_err(ioerr)?;
            return Err(Error::other(msg));
        }
        Ok(())
    }

    fn publish(&self, b: &Binding, prepared: &Path, key: &str, expected: &str) -> io::Result<()> {
        let path = resolve(&self.root, &b.name)?;
        let dir = path.parent().unwrap();
        if expected.is_empty() {
            if path.try_exists()? {
                return Err(changed());
            }
        } else {
            let m = regular(&path)?;
            if m.permissions().readonly() {
                return Err(Error::other("Markdown 文件只读"));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if m.nlink() != 1 {
                    return Err(Error::other("不替换硬链接文件"));
                }
            }
            if hash(&path)? != expected {
                return Err(changed());
            }
            retain(&self.history, &path, expected)?;
            fs::set_permissions(prepared, m.permissions())?;
        }
        if hash(prepared)? != key {
            return Err(changed());
        }
        retain(&self.history, prepared, key)?;
        #[cfg(target_os = "macos")]
        let old = prepared.to_owned();
        #[cfg(windows)]
        let old = fresh(dir)?;
        let tx = self.con.unchecked_transaction().map_err(ioerr)?;
        self.check(b)?;
        tx.execute(
            "INSERT INTO sync_ops VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                b.id,
                b.rev,
                b.name,
                expected,
                key,
                rel(&self.root, prepared),
                rel(&self.root, &old)
            ],
        )
        .map_err(ioerr)?;
        tx.commit().map_err(ioerr)?;
        if expected.is_empty() {
            exclusive(prepared, &path)?;
        } else {
            if hash(&path)? != expected {
                return Err(changed());
            }
            exchange(prepared, &path, &old)?;
        }
        sync_dir(dir)?;
        #[cfg(test)]
        if self.interrupt {
            return Err(Error::other("injected stop after swap"));
        }
        self.finish(b.id)
    }
    fn pending(&self) -> io::Result<()> {
        let jobs = self
            .con
            .prepare("SELECT page FROM sync_ops")
            .map_err(ioerr)?
            .query_map([], |r| r.get(0))
            .map_err(ioerr)?
            .collect::<rusqlite::Result<Vec<Id>>>()
            .map_err(ioerr)?;
        for id in jobs {
            self.finish(id)?;
        }
        Ok(())
    }
    fn local(&self, b: &Binding, path: &Path, disk: &str) -> io::Result<(Blocks, String)> {
        let tx = self.con.unchecked_transaction().map_err(ioerr)?;
        self.check(b)?;
        let snapshot = Database::snapshot_from(&self.con, b.id)?;
        tx.commit().map_err(ioerr)?;
        let mut blocks = snapshot.blocks()?;
        Self::attachments(&self.con, &blocks, path.parent().unwrap())?;
        // Pure reverts and freshly seeded documents share verified source
        // bytes. No canonicalization or parser pass is needed for these.
        if let Some(base) = &blocks.base
            && base.len() == blocks.len()
            && (0..blocks.len()).all(|i| blocks.exact_source(i) == Some(i))
        {
            let key = digest(base.bytes());
            if key != disk {
                let mut file = File::create_new(path)?;
                file.write_all(base.bytes())?;
                file.sync_all()?;
            }
            return Ok((blocks, key));
        }
        rich::publish(&mut blocks, path, &self.root)?;
        Ok((blocks, hash(path)?))
    }
    fn check_images(&self, b: &Base) -> io::Result<()> {
        if !b.text().contains("![") {
            return Ok(());
        }
        for i in 0..b.len() {
            if b.raw(i).starts_with("![")
                && let Some(key) = b.decode(i).extras.and_then(|e| e.asset)
            {
                let ok: bool = self
                    .con
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM media WHERE id=?)",
                        [key],
                        |r| r.get(0),
                    )
                    .map_err(ioerr)?;
                if !ok {
                    return Err(Error::other("缺少本机图片，保留文件，等待重新关联"));
                }
            }
        }
        Ok(())
    }
    pub(in crate::local::storage) fn attachments(
        con: &Connection,
        blocks: &Blocks,
        dir: &Path,
    ) -> io::Result<()> {
        let contains_image = blocks
            .base
            .as_ref()
            .is_some_and(|b| b.text().contains("!["));
        for i in 0..blocks.len() {
            if let Some(base) = &blocks.base
                && let Some(at) = blocks.source_at(i)
                && (!contains_image || !base.raw(at).starts_with("!["))
            {
                continue;
            }
            let b = blocks.read(i);
            if let Some(asset) = b.extras.as_ref().and_then(|e| e.asset.as_deref()) {
                if !crate::markdown::asset_key(asset) {
                    return Err(Error::other("图片标识无效"));
                }
                let folder = dir.join("assets");
                if !folder.try_exists()? {
                    fs::create_dir(&folder)?;
                }
                safe_dir(&folder)?;
                let ext = if b.language().is_empty() {
                    "png"
                } else {
                    b.language()
                };
                if !crate::markdown::safe_ext(ext) {
                    return Err(Error::other("不支持的附件类型"));
                }
                let dest = folder.join(format!("wn-{asset}.{ext}"));
                let mut stmt = con
                    .prepare("SELECT original FROM media WHERE id=?")
                    .map_err(ioerr)?;
                let mut rows = stmt.query([asset]).map_err(ioerr)?;
                let row = rows
                    .next()
                    .map_err(ioerr)?
                    .ok_or_else(|| Error::other("缺少原图"))?;
                let bytes = row
                    .get_ref(0)
                    .map_err(ioerr)?
                    .as_blob()
                    .map_err(Error::other)?;
                if crate::markdown::image_ext(bytes) != Some(ext) {
                    return Err(Error::other("原图类型不符，停止写回"));
                }
                if dest.try_exists()? {
                    if hash(&dest)? != digest(bytes) {
                        return Err(Error::other("外部图片已修改，不自动覆盖"));
                    }
                } else {
                    let mut tmp = tempfile::NamedTempFile::new_in(&folder)?;
                    tmp.write_all(bytes)?;
                    tmp.as_file().sync_all()?;
                    tmp.persist_noclobber(dest).map_err(|e| e.error)?;
                    sync_dir(&folder)?;
                }
            }
        }
        Ok(())
    }
    fn content(
        &self,
        b: Option<&Binding>,
        name: &str,
        key: &str,
        source: &Path,
        merged: bool,
    ) -> io::Result<Proposal> {
        let base = Base::open(source, self.next_root()?)?;
        self.check_images(&base)?;
        let (overlay, rewrite) = rich::read(&self.root, &base)?;
        let target = resolve(&self.root, name)?;
        if !merged && digest(base.bytes()) != key {
            return Err(changed());
        }
        retain(&self.history, &target, key)?;
        if hash(&target)? != key {
            return Err(changed());
        }
        Ok(Proposal::Content(
            b.map(|b| b.id),
            Incoming {
                base,
                path: name.into(),
                title: b.map_or_else(|| name_of(name), |b| b.title.clone()),
                hash: key.into(),
                merged: merged || rewrite,
                overlay,
            },
        ))
    }
    fn one(
        &mut self,
        b: &Binding,
        st: &mut Status,
        choice: Option<Choice>,
        check_all: bool,
    ) -> io::Result<Option<Proposal>> {
        let path = resolve(&self.root, &b.name)?;
        let dir = path.parent().unwrap();
        let disk = if path.try_exists()? {
            let m = regular(&path)?;
            let stamp = (m.len(), m.modified()?);
            if !check_all
                && b.hold.is_empty()
                && !b.dirty
                && self
                    .cache
                    .get(&b.name)
                    .is_some_and(|(t, k)| *t == stamp && *k == b.key)
            {
                st.disk = b.key.clone();
                return Ok(None);
            }
            let k = hash(&path)?;
            self.cache.insert(b.name.clone(), (stamp, k.clone()));
            k
        } else {
            String::new()
        };
        st.disk = disk.clone();
        if !b.hold.is_empty() {
            if choice != Some(Choice::Recover) {
                st.hold = true;
                return Err(Error::other(b.hold.clone()));
            }
            let key = b
                .hold
                .split_whitespace()
                .find(|k| k.len() == 64 && k.bytes().all(|x| x.is_ascii_hexdigit()))
                .ok_or_else(|| Error::other("请先核对恢复快照"))?;
            let rescue = historical(&self.history, key)?;
            let name = self.unique("并发恢复", b.id)?;
            let mut saved = tempfile::NamedTempFile::new_in(&self.root)?;
            io::copy(&mut File::open(rescue)?, &mut saved)?;
            saved.as_file().sync_all()?;
            saved
                .persist_noclobber(resolve(&self.root, &name)?)
                .map_err(|e| e.error)?;
            sync_dir(&self.root)?;
            self.con
                .execute(
                    "UPDATE sync_files SET hold='' WHERE page=? AND hold=?",
                    params![b.id, b.hold],
                )
                .map_err(ioerr)?;
            return Ok(None);
        }
        if disk.is_empty() && !b.key.is_empty() && choice != Some(Choice::Recreate) {
            st.missing = true;
            return Err(Error::other("文件已移走，本机笔记仍保留"));
        }
        if disk == b.key && !b.dirty {
            if check_all
                && self
                    .con
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM blocks WHERE page=?)",
                        [b.id],
                        |r| r.get::<_, bool>(0),
                    )
                    .map_err(ioerr)?
                && has_marker(&path)?
            {
                let frozen = Base::open(&path, 1)?;
                if rich::read(&self.root, &frozen).is_err() {
                    let mut local = Database::snapshot_from(&self.con, b.id)?.blocks()?;
                    let tmp = fresh(dir)?;
                    let r = rich::publish(&mut local, &tmp, &self.root)
                        .and_then(|_| rich::read(&self.root, &frozen));
                    let _ = fs::remove_file(tmp);
                    r?;
                }
            }
            return Ok(None);
        }
        let tmp = fresh(dir)?;
        let (blocks, local) = self.local(b, &tmp, &disk)?;
        let created = local != disk || tmp.try_exists()?;
        let result = (|| {
            if local == disk {
                retain(&self.history, &path, &disk)?;
                self.acknowledge(b, &disk)?;
                return Ok(None);
            }
            if choice == Some(Choice::Local) && !disk.is_empty() {
                self.pin(&path, &disk)?;
            }
            if disk == b.key
                || choice == Some(Choice::Local)
                || (disk.is_empty() && choice == Some(Choice::Recreate))
            {
                self.publish(b, &tmp, &local, &disk)?;
                st.disk = local;
                return Ok(None);
            }
            // Either side can have changed while a choice was on screen.
            if choice == Some(Choice::Recreate) {
                return Err(changed());
            }
            if disk.is_empty() {
                return Err(changed());
            }
            retain(&self.history, &path, &disk)?;
            retain(&self.history, &tmp, &local)?;
            if regular(&tmp)?.len() <= 1024 * 1024 && regular(&path)?.len() <= 1024 * 1024 {
                use std::io::{BufRead, BufReader};
                let mut left = BufReader::new(File::open(&tmp)?).lines();
                let mut right = BufReader::new(File::open(&path)?).lines();
                for _ in 0..50000 {
                    let l = left.next().transpose()?;
                    let r = right.next().transpose()?;
                    if l != r {
                        st.local_line = l.unwrap_or_default().chars().take(96).collect();
                        st.remote_line = r.unwrap_or_default().chars().take(96).collect();
                        break;
                    }
                    if l.is_none() {
                        break;
                    }
                }
            }
            let force = matches!(choice, Some(Choice::Remote | Choice::Both));
            if force {
                self.pin(&tmp, &local)?;
            }
            if !force
                && (b.key.is_empty()
                    || regular(&path)?.len() == 0
                    || historical(&self.history, &b.key)
                        .and_then(|p| regular(&p))
                        .is_ok_and(|m| {
                            m.len() > 1024 && regular(&path).is_ok_and(|d| d.len() * 4 < m.len())
                        }))
            {
                st.conflict = true;
                return Err(Error::other("文件大幅缩短、被清空或尚无共同版本"));
            }
            let current = Base::open(&tmp, 1)?;
            if !force && current.text().contains("~~~wn1-") {
                st.conflict = true;
                let incoming = Base::open(&path, 1)?;
                rich::protect(&current, &incoming)?;
                rich::read(&self.root, &incoming)?;
                st.conflict = false;
            }
            let mut proposal = if local == b.key || force {
                // Validate the external extension before creating a second
                // user-visible file. A failed retry must not multiply copies.
                let incoming = self.content(Some(b), &b.name, &disk, &path, false)?;
                if choice == Some(Choice::Both) {
                    self.check(b)?;
                    if hash(&path)? != disk {
                        return Err(changed());
                    }
                    let dest = self.unique(&format!("本机副本-{}", name_of(&b.name)), b.id)?;
                    exclusive(&tmp, &resolve(&self.root, &dest)?)?;
                }
                incoming
            } else {
                st.conflict = true;
                let common = Base::open(&historical(&self.history, &b.key)?, 1)?;
                let other = Base::open(&path, 1)?;
                if digest(other.bytes()) != disk {
                    return Err(changed());
                }
                let combined = fresh(dir)?;
                let r = merge::combine(&common, &current, &other, &combined)
                    .and_then(|_| self.content(Some(b), &b.name, &disk, &combined, true));
                let _ = fs::remove_file(&combined);
                let item = r?;
                st.conflict = false;
                item
            };
            if let Proposal::Content(_, incoming) = &mut proposal {
                merge::identities(&current, &blocks, &mut incoming.base);
            }
            Ok(Some(proposal))
        })();
        if created
            && !self
                .con
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sync_ops WHERE page=?)",
                    [b.id],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(ioerr)?
        {
            let _ = fs::remove_file(&tmp);
        }
        result
    }

    pub(super) fn pass(
        &mut self,
        cmd: Option<Command>,
        force: bool,
    ) -> io::Result<(Report, Option<(i64, Proposal)>)> {
        let mut report = Report::default();
        if let Some(Command::Pause(value)) = cmd {
            self.con
                .execute("UPDATE sync_settings SET paused=?", [value])
                .map_err(ioerr)?;
        }
        report.paused = self
            .con
            .query_row("SELECT paused FROM sync_settings", [], |r| r.get(0))
            .map_err(ioerr)?;
        if report.paused {
            return Ok((report, None));
        }
        safe_dir(&self.root)?;
        safe_dir(&self.history)?;
        self.pending()?;
        self.prune()?;
        let (rev, tree): (i64, Vec<u8>) = self
            .con
            .query_row("SELECT revision,tree FROM workspace WHERE id=1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(ioerr)?;
        let tree: Tree = serde_json::from_slice(&tree)?;
        if !tree.validate() {
            return Err(Error::other("页面树异常，停止同步"));
        }
        let files = scan(&self.root)?;
        let mut bindings = self.bindings()?;
        let mut known: HashSet<_> = bindings.iter().map(|b| b.name.clone()).collect();
        let mut unknown = files
            .keys()
            .filter(|n| !known.contains(*n))
            .cloned()
            .collect::<Vec<_>>();
        unknown.sort();
        self.cache.retain(|k, _| files.contains_key(k));
        let mut proposal = None;
        let mut extra = HashMap::new();
        if !unknown.is_empty()
            && bindings
                .iter()
                .any(|b| !b.key.is_empty() && !files.contains_key(&b.name))
        {
            for n in &unknown {
                if let Ok(k) = hash(&resolve(&self.root, n)?) {
                    extra.entry(k).or_insert_with(Vec::new).push(n.clone())
                }
            }
        }
        let mut missing = HashMap::new();
        for b in &bindings {
            if !b.key.is_empty() && !files.contains_key(&b.name) {
                *missing.entry(b.key.clone()).or_insert(0) += 1;
            }
        }
        // A decision is tied to exactly one displayed revision and disk digest.
        if let Some(Command::Resolve(id, _, _)) = &cmd {
            bindings.sort_by_key(|b| b.id != *id);
        }
        for mut b in bindings {
            let Some(page) = tree.pages.iter().find(|p| p.id == b.id) else {
                continue;
            };
            if tree.hidden(b.id) {
                continue;
            }
            let mut s = Status {
                path: b.name.clone(),
                rev: b.rev,
                ..Default::default()
            };
            let result = (|| -> io::Result<Option<Proposal>> {
                if b.id == self.editing_title && b.name.is_empty() {
                    report.busy = true;
                    return Ok(None);
                }
                let label = if b.id == self.editing_title {
                    b.title.clone()
                } else {
                    page.name.clone()
                };
                if b.name.is_empty() {
                    b.name = self.unique(&label, b.id)?;
                    b.title = label.clone();
                    if self.con.execute("UPDATE sync_files SET path=?,title=? WHERE page=? AND path IS NULL AND rev=?",params![b.name,b.title,b.id,b.rev]).map_err(ioerr)?!=1{return Err(changed())}
                    known.insert(b.name.clone());
                    s.path = b.name.clone();
                } else if b.hold.is_empty()
                    && !files.contains_key(&b.name)
                    && !b.key.is_empty()
                    && missing.get(&b.key) == Some(&1)
                    && let Some(matches) = extra.get(&b.key)
                    && matches.len() == 1
                    && !known.contains(&matches[0])
                {
                    if proposal.is_some() {
                        report.busy = true;
                        return Ok(None);
                    }
                    let dest = &matches[0];
                    let new_title = name_of(dest);
                    self.check(&b)?;
                    if resolve(&self.root, &b.name)?.try_exists()?
                        || hash(&resolve(&self.root, dest)?)? != b.key
                    {
                        return Err(changed());
                    }
                    known.insert(dest.clone());
                    return Ok(Some(Proposal::Renamed(b.id, dest.clone(), new_title)));
                } else if b.hold.is_empty()
                    && label != b.title
                    && !b.key.is_empty()
                    && files.contains_key(&b.name)
                    && !label.is_empty()
                {
                    let from = resolve(&self.root, &b.name)?;
                    if hash(&from)? == b.key {
                        self.check(&b)?;
                        let dest = self.unique(&label, b.id)?;
                        exclusive(&from, &resolve(&self.root, &dest)?)?;
                        sync_dir(&self.root)?;
                        self.con
                            .execute(
                                "UPDATE sync_files SET path=?,title=? WHERE page=? AND path=?",
                                params![dest, label, b.id, b.name],
                            )
                            .map_err(ioerr)?;
                        b.name = dest.clone();
                        b.title = label;
                        s.path = dest.clone();
                        known.insert(dest);
                    }
                }
                let mut decision = None;
                if let Some(Command::Resolve(id, seen, choice)) = &cmd
                    && *id == b.id
                {
                    let path = resolve(&self.root, &b.name)?;
                    let k = if path.try_exists()? {
                        hash(&path)?
                    } else {
                        String::new()
                    };
                    if seen.path == b.name && seen.rev == b.rev && seen.disk == k {
                        decision = Some(*choice);
                    } else {
                        report.issue = "版本已改变，请重新确认".into();
                    }
                }
                if proposal.is_some() {
                    report.busy = true;
                    return Ok(None);
                }
                self.one(&b, &mut s, decision, force || cmd.is_some())
            })();
            match result {
                Ok(Some(change)) => {
                    proposal = Some((rev, change));
                    report.busy = true;
                }
                Ok(None) => (),
                Err(e) => {
                    if !s.conflict
                        && !s.missing
                        && b.hold.is_empty()
                        && e.kind() != ErrorKind::InvalidData
                    {
                        report.busy = true;
                    }
                    s.error = e.to_string();
                }
            }
            report.files.insert(b.id, s);
        }
        for name in unknown {
            if known.contains(&name) {
                continue;
            }
            if proposal.is_some() {
                break;
            }
            let res = (|| {
                let p = resolve(&self.root, &name)?;
                let key = hash(&p)?;
                self.content(None, &name, &key, &p, false)
            })();
            match res {
                Ok(msg) => {
                    proposal = Some((rev, msg));
                    report.busy = true;
                }
                Err(e) => report.issue = format!("{name} · {e}"),
            }
        }
        if proposal.is_none()
            && report.issue.is_empty()
            && report.files.values().all(|s| s.error.is_empty())
            && (self.catalog_rev != Some(rev)
                || force
                || !self.root.join(".witchnotion/catalog.json").is_file())
        {
            catalog::write(&self.con, &self.root, tree, rev)?;
            self.catalog_rev = Some(rev);
        }
        Ok((report, proposal))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_after_swap_and_retry_after_failed_publication() {
        let dir = tempfile::tempdir().unwrap();
        let (mut db, _, _) = Storage::open(dir.path()).unwrap();
        let mut w = Engine::open(dir.path()).unwrap();
        w.con
            .execute("DELETE FROM sync_files WHERE page!=2", [])
            .unwrap();
        w.pass(None, true).unwrap();
        let path = w.root.join("我的第一篇笔记.md");
        assert!(path.is_file());
        let mut doc = Blocks::owned(vec![Block::plain(Cell {
            s: "已提交".into(),
            ..Default::default()
        })]);
        db.queue(None, Some((2, doc.snapshot(usize::MAX))));
        db.sync(None).unwrap();
        w.interrupt = true;
        let (report, _) = w.pass(None, true).unwrap();
        assert!(!report.files[&2].error.is_empty());
        assert_eq!(fs::read_to_string(&path).unwrap(), "已提交\n");
        // A second external replacement before journal recovery must be
        // detected as the next edit, not confused with the old displaced file.
        fs::write(&path, "紧随其后的外部修改").unwrap();
        drop(w);
        let mut w = Engine::open(dir.path()).unwrap();
        let (report, proposal) = w.pass(None, true).unwrap();
        assert!(report.files[&2].error.is_empty());
        assert!(matches!(proposal, Some((_, Proposal::Content(Some(2), _)))));
        assert_eq!(fs::read_to_string(&path).unwrap(), "紧随其后的外部修改");
        fs::write(&path, "已提交\n").unwrap();
        assert!(!w.bindings().unwrap()[0].dirty);
        doc.splice(
            0,
            1,
            &[Block::plain(Cell {
                s: "恢复写入".into(),
                ..Default::default()
            })],
        );
        db.queue(None, Some((2, doc.snapshot(0))));
        db.sync(None).unwrap();
        let perm = path.metadata().unwrap().permissions();
        let mut ro = perm.clone();
        ro.set_readonly(true);
        fs::set_permissions(&path, ro).unwrap();
        let (report, _) = w.pass(None, true).unwrap();
        assert!(report.files[&2].error.contains("只读"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "已提交\n");
        assert!(w.bindings().unwrap()[0].dirty);
        fs::set_permissions(&path, perm).unwrap();
        w.pass(None, true).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "恢复写入\n");
    }
    #[test]
    fn swap_race_recovers_displaced_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let (_db, _, _) = Storage::open(dir.path()).unwrap();
        let mut w = Engine::open(dir.path()).unwrap();
        w.con
            .execute("DELETE FROM sync_files WHERE page!=2", [])
            .unwrap();
        w.pass(None, true).unwrap();
        let b = w.bindings().unwrap().remove(0);
        let path = resolve(&w.root, &b.name).unwrap();
        let tmp = fresh(&w.root).unwrap();
        fs::write(&tmp, "本机").unwrap();
        #[cfg(target_os = "macos")]
        let backup = tmp.clone();
        #[cfg(windows)]
        let backup = fresh(&w.root).unwrap();
        w.con
            .execute(
                "INSERT INTO sync_ops VALUES(?,?,?,?,?,?,?)",
                params![
                    b.id,
                    b.rev,
                    b.name,
                    b.key,
                    hash(&tmp).unwrap(),
                    rel(&w.root, &tmp),
                    rel(&w.root, &backup)
                ],
            )
            .unwrap();
        fs::write(&path, "刚刚保存的版本").unwrap();
        let other = hash(&path).unwrap();
        exchange(&tmp, &path, &backup).unwrap();
        assert!(w.pending().is_err());
        assert_eq!(
            fs::read_to_string(historical(&w.history, &other).unwrap()).unwrap(),
            "刚刚保存的版本"
        );
        assert!(!w.bindings().unwrap()[0].hold.is_empty());
        let (report, _) = w.pass(None, true).unwrap();
        let state = report.files[&2].clone();
        assert!(state.hold);
        w.pass(Some(Command::Resolve(2, state, Choice::Recover)), true)
            .unwrap();
        assert!(w.bindings().unwrap()[0].hold.is_empty());
        assert_eq!(
            fs::read_to_string(w.root.join("并发恢复.md")).unwrap(),
            "刚刚保存的版本"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "本机");
    }
    #[test]
    fn writer_lock_and_sqlite_full_do_not_replace_or_lose_the_pending_revision() {
        let dir = tempfile::tempdir().unwrap();
        let (mut db, _, _) = Storage::open(dir.path()).unwrap();
        let mut w = Engine::open(dir.path()).unwrap();
        w.con
            .execute("DELETE FROM sync_files WHERE page!=2", [])
            .unwrap();
        w.pass(None, true).unwrap();
        let path = w.root.join("我的第一篇笔记.md");
        let before = fs::read(&path).unwrap();
        let doc = Blocks::owned(vec![Block::plain(Cell {
            s: "空间恢复后写出".into(),
            ..Default::default()
        })]);
        db.queue(None, Some((2, doc.snapshot(usize::MAX))));
        db.sync(None).unwrap();

        let lock = Connection::open(dir.path().join("workspace.sqlite3")).unwrap();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        let (r, _) = w.pass(None, true).unwrap();
        assert!(!r.files[&2].error.is_empty());
        assert_eq!(fs::read(&path).unwrap(), before);
        lock.execute_batch("ROLLBACK").unwrap();

        // Bound only this temporary database. SQLite returns SQLITE_FULL
        // when the publication intent cannot be written. Never fill the host volume.
        w.con
            .execute_batch(
                "CREATE TABLE quota(payload BLOB);
            CREATE TRIGGER quota_test BEFORE INSERT ON sync_ops BEGIN
            INSERT INTO quota VALUES(zeroblob(1048576)); END;",
            )
            .unwrap();
        let count: i64 = w
            .con
            .query_row("PRAGMA page_count", [], |r| r.get(0))
            .unwrap();
        w.con.pragma_update(None, "max_page_count", count).unwrap();
        let (r, _) = w.pass(None, true).unwrap();
        assert!(r.files[&2].error.contains("full"), "{:?}", r.files[&2]);
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(w.bindings().unwrap()[0].dirty);
        w.con
            .execute_batch("DROP TRIGGER quota_test; DROP TABLE quota;")
            .unwrap();
        drop(w);
        let mut w = Engine::open(dir.path()).unwrap();
        w.pass(None, true).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "空间恢复后写出\n");
        assert!(!w.bindings().unwrap()[0].dirty);
    }
}
