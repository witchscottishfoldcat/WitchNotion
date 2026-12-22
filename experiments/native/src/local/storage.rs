use super::tree::{Id, Tree};
#[cfg(feature = "mdsync")]
pub(super) mod pack;
#[cfg(feature = "mdsync")]
pub(crate) mod sync;
use crate::{
    model::{Block, Cell},
    store::Blocks,
};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Error},
    path::Path,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

#[cfg(feature = "markdown")]
use crate::markdown::{self, Base, TAG};
#[cfg(feature = "markdown")]
use std::io::Write;
#[cfg(feature = "markdown")]
use std::sync::Arc;
#[cfg(feature = "markdown")]
include!("markdown_db.rs");
#[derive(Default, Clone)]
pub struct Delta {
    #[cfg(feature = "mdsync")]
    pub(crate) incoming: Option<sync::Incoming>,
    #[cfg(feature = "markdown")]
    pub origin: Option<Id>,
    pub order: Option<Vec<u8>>,
    pub(super) rows: BTreeMap<usize, Vec<u8>>,
}
impl Delta {
    pub fn put(&mut self, i: usize, b: &Block) {
        self.rows.insert(
            i,
            serde_json::to_vec(b).expect("block contains serializable fields"),
        );
    }
    fn merge(&mut self, next: Self) {
        #[cfg(feature = "mdsync")]
        if self.incoming.is_some() && next.incoming.is_none() {
            // A failed receipt can be followed by another edit before retry.
            // Keep its base alive, and do not acknowledge the later edit.
            let mut incoming = self.incoming.take().unwrap();
            incoming.merged = true;
            if next.order.is_some() {
                *self = next;
            } else {
                self.rows.extend(next.rows);
            }
            self.incoming = Some(incoming);
            return;
        }
        if next.order.is_some() {
            *self = next
        } else {
            self.rows.extend(next.rows)
        }
    }
}
#[derive(Default)]
struct Batch {
    #[cfg(feature = "mdsync")]
    rename: Option<(Id, String, String)>,
    seq: u64,
    tree: Option<Vec<u8>>,
    docs: BTreeMap<Id, Delta>,
}
impl Batch {
    fn merge(&mut self, next: Self) {
        self.seq = next.seq;
        #[cfg(feature = "mdsync")]
        if next.rename.is_some() {
            self.rename = next.rename;
        }
        if next.tree.is_some() {
            self.tree = next.tree
        }
        for (id, delta) in next.docs {
            self.docs.entry(id).or_default().merge(delta);
        }
    }
}

pub fn blank() -> Blocks {
    Blocks::owned(vec![Block::plain(Cell::default())])
}
#[cfg(wn_type_lab)]
fn welcome() -> Blocks {
    super::type_lab::sample()
}
#[cfg(not(wn_type_lab))]
fn welcome() -> Blocks {
    use crate::model::Kind::*;
    let mut items = Vec::new();
    for (kind, text) in [
        (H1, "欢迎使用 WitchNotion"),
        (
            P,
            "这里是你的本地工作空间。直接在页面上写作，所有改动都会自动保存在这台电脑上。",
        ),
        (H2, "从一篇笔记开始"),
        (Tasks, "在左侧打开「我的第一篇笔记」，写下今天的想法"),
        (Tasks, "点击顶部的页面名称，给笔记换个标题"),
        (Tasks, "将页面拖到另一个页面上，整理成子页面"),
        (H2, "试试块编辑器"),
        (
            P,
            "在新行输入 / 插入标题、待办、表格或代码块。选中文字后可以调整格式。",
        ),
        (
            Quote,
            "想看看长文档的滚动效果？打开左侧的「万块编辑体验」。",
        ),
        (P, ""),
    ] {
        let mut b = Block::plain(Cell {
            s: text.into(),
            ..Default::default()
        });
        b.kind = kind;
        items.push(b);
    }
    Blocks::owned(items)
}

const SCHEMA: i64 = if cfg!(feature = "mdsync") {
    3
} else if cfg!(feature = "markdown") {
    2
} else {
    1
};
struct Database {
    con: Connection,
    version: i64,
    _lock: File,
    indexed: std::collections::HashSet<Id>,
    dir: std::path::PathBuf,
}
impl Database {
    fn open(dir: &Path) -> io::Result<(Self, Tree)> {
        Self::open_mode(dir, true)
    }
    fn open_mode(dir: &Path, _seed: bool) -> io::Result<(Self, Tree)> {
        fs::create_dir_all(dir)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join("workspace.lock"))?;
        lock.try_lock()
            .map_err(|e| Error::other(format!("工作空间已打开或无法加锁：{e}")))?;
        let con = Connection::open(dir.join("workspace.sqlite3")).map_err(Error::other)?;
        let schema: i64 = con
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(Error::other)?;
        if schema != 0 && schema != SCHEMA {
            return Err(Error::other("工作空间版本不兼容，未修改数据"));
        }
        con.busy_timeout(Duration::from_millis(300))
            .map_err(Error::other)?;
        con.execute_batch("PRAGMA cache_size=-384; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
            PRAGMA foreign_keys=ON; PRAGMA wal_autocheckpoint=96; PRAGMA journal_size_limit=524288;").map_err(Error::other)?;
        if schema == 0 {
            con.execute_batch("BEGIN IMMEDIATE;
                CREATE TABLE workspace(id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL, tree BLOB);
                CREATE TABLE docs(page INTEGER PRIMARY KEY, layout BLOB NOT NULL);
                CREATE TABLE blocks(page INTEGER NOT NULL REFERENCES docs(page), slot INTEGER NOT NULL, data BLOB NOT NULL, PRIMARY KEY(page,slot)) WITHOUT ROWID;
                INSERT INTO workspace VALUES(1,0,NULL);
                ").map_err(Error::other)?;
            #[cfg(feature = "markdown")]
            con.execute_batch(MARKDOWN_SCHEMA).map_err(Error::other)?;
            #[cfg(feature = "mdsync")]
            con.execute_batch(sync::SCHEMA).map_err(Error::other)?;
            con.pragma_update(None, "user_version", SCHEMA)
                .map_err(Error::other)?;
            con.execute_batch("COMMIT;").map_err(Error::other)?;
        }
        let (version, bytes): (i64, Option<Vec<u8>>) = con
            .query_row("SELECT revision,tree FROM workspace WHERE id=1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(Error::other)?;
        let mut db = Self {
            con,
            version,
            _lock: lock,
            indexed: Default::default(),
            dir: dir.to_owned(),
        };
        #[cfg(feature = "markdown")]
        if _seed
            && bytes.is_none()
            && version == 0
            && let Some(files) = super::md::samples()?
        {
            let tree = db.seed_markdown(files)?;
            db.initialize_library()?;
            return Ok((db, tree));
        }
        let tree: Tree = match bytes {
            Some(bytes) => serde_json::from_slice(&bytes)?,
            None if version == 0 => {
                let tree = Tree::first();
                let mut seed = Batch {
                    tree: Some(serde_json::to_vec(&tree)?),
                    ..Default::default()
                };
                for (id, rows) in [(1, welcome()), (2, blank()), (3, Blocks::open())] {
                    seed.docs.insert(id, rows.snapshot(usize::MAX));
                }
                db.commit(&seed)?;
                tree
            }
            _ => return Err(Error::other("页面树丢失")),
        };
        if !tree.validate() {
            return Err(Error::other("页面树损坏，未覆盖现有数据"));
        }
        db.initialize_library()?;
        #[cfg(feature = "mdsync")]
        db.con
            .execute_batch(
                "DELETE FROM sync_ids WHERE root NOT IN (SELECT root FROM md_pages);
        DELETE FROM md_source WHERE root>=1073741824 AND root NOT IN (SELECT root FROM md_pages);",
            )
            .map_err(Error::other)?;
        Ok((db, tree))
    }
    fn commit(&mut self, b: &Batch) -> io::Result<()> {
        let tx = self.con.transaction().map_err(Error::other)?;
        let count=tx.execute("UPDATE workspace SET revision=revision+1,tree=coalesce(?1,tree) WHERE id=1 AND revision=?2",params![b.tree,self.version]).map_err(Error::other)?;
        if count != 1 {
            return Err(Error::other("工作空间已被外部修改，未覆盖"));
        }
        for (&page, delta) in &b.docs {
            #[cfg(feature = "mdsync")]
            if let Some(incoming) = &delta.incoming {
                put_source(&tx, &incoming.base)?;
            }
            if let Some(order) = &delta.order {
                tx.execute("INSERT INTO docs VALUES(?1,?2) ON CONFLICT(page) DO UPDATE SET layout=excluded.layout",params![page,order]).map_err(Error::other)?;
                #[cfg(feature = "markdown")]
                if let Some(id) = delta.origin {
                    tx.execute(
                        "INSERT OR REPLACE INTO md_pages VALUES(?1,?2)",
                        params![page, id],
                    )
                    .map_err(Error::other)?;
                } else {
                    tx.execute("DELETE FROM md_pages WHERE page=?1", [page])
                        .map_err(Error::other)?;
                }
                tx.execute("DELETE FROM blocks WHERE page=?1", [page])
                    .map_err(Error::other)?;
            }
            let mut insert = tx
                .prepare_cached("INSERT OR REPLACE INTO blocks VALUES(?1,?2,?3)")
                .map_err(Error::other)?;
            for (&at, data) in &delta.rows {
                insert
                    .execute(params![page, at, data])
                    .map_err(Error::other)?;
            }
        }
        #[cfg(feature = "mdsync")]
        for (&page, delta) in &b.docs {
            sync::outbox(&tx, page, delta.incoming.as_ref())?;
        }
        #[cfg(feature = "mdsync")]
        if let Some((id, path, title)) = &b.rename {
            tx.execute(
                "UPDATE sync_files SET path=?,title=? WHERE page=?",
                params![path, title, id],
            )
            .map_err(Error::other)?;
        }
        tx.commit().map_err(Error::other)?;
        // Index maintenance must never make a committed note look unsaved.
        // Replace single-block entries in place, rebuilding only after a reorder.
        for (&page, delta) in &b.docs {
            if self.indexed.contains(&page)
                && (delta.order.is_some() || self.patch_index(page, delta).is_err())
            {
                self.indexed.remove(&page);
            }
        }
        self.version += 1;
        Ok(())
    }
    fn load(&self, page: Id) -> io::Result<Snapshot> {
        Self::snapshot_from(&self.con, page)
    }
    fn snapshot_from(con: &Connection, page: Id) -> io::Result<Snapshot> {
        let order = con
            .query_row("SELECT layout FROM docs WHERE page=?1", [page], |r| {
                r.get(0)
            })
            .optional()
            .map_err(Error::other)?
            .ok_or_else(|| Error::other("页面内容缺失"))?;
        let mut stmt = con
            .prepare("SELECT slot,data FROM blocks WHERE page=?1 ORDER BY slot")
            .map_err(Error::other)?;
        let rows = stmt
            .query_map([page], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(Error::other)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Error::other)?;
        Ok(Snapshot {
            order,
            rows,
            #[cfg(feature = "markdown")]
            base: Self::md_base(con, page)?,
        })
    }
}
pub(super) struct Snapshot {
    #[cfg(feature = "markdown")]
    base: Option<Arc<Base>>,
    order: Vec<u8>,
    rows: Vec<(usize, Vec<u8>)>,
}
impl Snapshot {
    pub(super) fn blocks(self) -> io::Result<Blocks> {
        #[cfg(feature = "markdown")]
        if self.base.is_some() {
            return Blocks::restore_inner(&self.order, self.rows.into_iter().map(Ok), self.base);
        }
        Blocks::restore(&self.order, self.rows.into_iter().map(Ok))
    }
}

type Wake = Box<dyn Fn() + Send>;
enum Request {
    Work(Box<dyn FnOnce(&mut Database) + Send>),
    Wake(Wake),
    Change(Batch),
    Barrier(Option<Id>, Sender<io::Result<Option<Snapshot>>>),
    End,
}
pub struct Storage {
    #[cfg(feature = "mdsync")]
    pub(super) home: PathBuf,
    #[cfg(feature = "mdsync")]
    lock: Option<File>,
    #[cfg(feature = "mdsync")]
    pub(crate) pulse: Arc<sync::Pulse>,
    tx: Sender<Request>,
    results: Receiver<(u64, io::Result<()>)>,
    worker: Option<thread::JoinHandle<()>>,
    pub dir: std::path::PathBuf,
    serial: u64,
    saved: u64,
    pub error: Option<String>,
}
impl Storage {
    pub fn open(path: &Path) -> io::Result<(Self, Tree, Blocks)> {
        #[cfg(feature = "mdsync")]
        {
            fs::create_dir_all(path)?;
            let lock = File::options()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(path.join("vault.lock"))?;
            lock.try_lock()
                .map_err(|_| Error::other("工作空间已经打开"))?;
            let live = pack::active(path)?;
            let result = Self::open_inner(&live, path, Some(lock))?;
            let home = path.to_owned();
            let pulse = result.0.pulse.clone();
            let _ = result.0.job(move |db| {
                let _guard = pulse.gate.lock().unwrap();
                if let Err(e) = db.daily(&home) {
                    eprintln!("每日完整备份失败: {e}")
                }
                Ok(())
            });
            Ok(result)
        }
        #[cfg(not(feature = "mdsync"))]
        Self::open_inner(path)
    }
    fn open_inner(
        path: &Path,
        #[cfg(feature = "mdsync")] home: &Path,
        #[cfg(feature = "mdsync")] lock: Option<File>,
    ) -> io::Result<(Self, Tree, Blocks)> {
        let (mut db, tree) = Database::open(path)?;
        let blocks = db.load(tree.active)?.blocks()?;
        let (tx, rx) = mpsc::channel();
        let (notify, results) = mpsc::channel();
        #[cfg(feature = "mdsync")]
        let pulse = Arc::new(sync::Pulse::new(db.version));
        #[cfg(feature = "mdsync")]
        let signal = pulse.clone();
        let worker = thread::Builder::new()
            .name("workspace-save".into())
            .spawn(move || {
                let mut pending = Batch::default();
                let mut wake: Option<Wake> = None;
                let mut start = None;
                let mut due = None;
                loop {
                    let request = if let Some(deadline) = due {
                        let now = Instant::now();
                        if now >= deadline {
                            None
                        } else {
                            match rx.recv_timeout(deadline - now) {
                                Ok(r) => Some(r),
                                Err(RecvTimeoutError::Timeout) => None,
                                Err(_) => break,
                            }
                        }
                    } else {
                        match rx.recv() {
                            Ok(r) => Some(r),
                            Err(_) => break,
                        }
                    };
                    match request {
                        Some(Request::End) => break,
                        Some(Request::Work(task)) => {
                            task(&mut db);
                            #[cfg(feature = "mdsync")]
                            signal.committed(db.version);
                            if let Some(f) = &wake {
                                f()
                            }
                        }
                        Some(Request::Wake(f)) => wake = Some(f),
                        Some(Request::Change(b)) => {
                            #[cfg(feature = "mdsync")]
                            let immediate =
                                b.rename.is_some() || b.docs.values().any(|d| d.incoming.is_some());
                            pending.merge(b);
                            let now = Instant::now();
                            due = Some(
                                (now + Duration::from_millis(500))
                                    .min(*start.get_or_insert(now) + Duration::from_secs(3)),
                            );
                            #[cfg(feature = "mdsync")]
                            if immediate {
                                due = Some(now);
                            }
                        }
                        other => {
                            due = None;
                            start = None;
                            let seq = pending.seq;
                            let result = if seq == 0 {
                                Ok(())
                            } else {
                                db.commit(&pending)
                            };
                            if result.is_ok() {
                                #[cfg(feature = "mdsync")]
                                signal.committed(db.version);
                                pending = Batch::default()
                            }
                            // On error the worker keeps all deltas for a later retry.
                            if let Some(Request::Barrier(page, reply)) = other {
                                let _ = reply.send(
                                    result.and_then(|()| page.map(|id| db.load(id)).transpose()),
                                );
                            } else {
                                let _ = notify.send((seq, result));
                                if let Some(f) = &wake {
                                    f()
                                }
                            }
                        }
                    }
                }
            })?;
        Ok((
            Self {
                tx,
                #[cfg(feature = "mdsync")]
                pulse,
                #[cfg(feature = "mdsync")]
                home: home.to_owned(),
                #[cfg(feature = "mdsync")]
                lock,
                results,
                worker: Some(worker),
                dir: path.to_owned(),
                serial: 0,
                saved: 0,
                error: None,
            },
            tree,
            blocks,
        ))
    }
    #[cfg(feature = "mdsync")]
    pub fn notify_after_jobs(&self, w: Wake) {
        let _ = self.tx.send(Request::Work(Box::new(move |_| w())));
    }
    pub fn wake(&self, w: Wake) {
        let _ = self.tx.send(Request::Wake(w));
    }
    pub fn queue(&mut self, tree: Option<&Tree>, doc: Option<(Id, Delta)>) {
        self.queue_docs(tree, doc.into_iter().collect())
    }
    pub fn queue_docs(&mut self, tree: Option<&Tree>, docs: BTreeMap<Id, Delta>) {
        self.serial += 1;
        let b = Batch {
            #[cfg(feature = "mdsync")]
            rename: None,
            seq: self.serial,
            tree: tree.map(|t| serde_json::to_vec(t).unwrap()),
            docs,
        };
        if self.tx.send(Request::Change(b)).is_err() {
            self.error = Some("保存线程已停止".into())
        }
    }
    #[cfg(feature = "mdsync")]
    pub(super) fn rename_external(&mut self, tree: &Tree, id: Id, path: String, title: String) {
        self.serial += 1;
        let batch = Batch {
            seq: self.serial,
            tree: Some(serde_json::to_vec(tree).unwrap()),
            rename: Some((id, path, title)),
            ..Default::default()
        };
        if self.tx.send(Request::Change(batch)).is_err() {
            self.error = Some("保存线程已停止".into())
        }
    }
    pub fn pending(&self) -> bool {
        self.saved != self.serial
    }
    pub fn poll(&mut self) {
        while let Ok((seq, result)) = self.results.try_recv() {
            if seq <= self.saved {
                continue;
            }
            match result {
                Ok(()) => {
                    self.saved = seq;
                    self.error = None
                }
                Err(e) => self.error = Some(e.to_string()),
            }
        }
    }
    pub fn sync(&mut self, page: Option<Id>) -> io::Result<Option<Blocks>> {
        let (tx, rx) = mpsc::channel();
        let res = (|| {
            self.tx
                .send(Request::Barrier(page, tx))
                .map_err(|_| Error::other("写入队列已关闭"))?;
            let snapshot = rx.recv().map_err(Error::other)??;
            snapshot.map(Snapshot::blocks).transpose()
        })();
        match &res {
            Ok(_) => {
                self.saved = self.serial;
                self.error = None
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        res
    }
}
impl Drop for Storage {
    fn drop(&mut self) {
        if self.pending() {
            let _ = self.sync(None);
        }
        let _ = self.tx.send(Request::End);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

use std::path::PathBuf;
#[derive(Clone, Debug)]
pub struct Match {
    pub id: Id,
    pub slot: Option<usize>,
    pub snippet: String,
}
impl Storage {
    // Called only after a successful save barrier, while the command panel
    // owns keyboard focus. Never read mutable editor state on the worker.
    fn job<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Database) -> io::Result<T> + Send + 'static,
    ) -> Receiver<io::Result<T>> {
        let (tx, rx) = mpsc::channel();
        let _ = self.tx.send(Request::Work(Box::new(move |db| {
            let _ = tx.send(f(db));
        })));
        rx
    }
    pub fn search(
        &self,
        q: String,
        scope: Option<Id>,
        ticket: std::sync::Arc<std::sync::atomic::AtomicU64>,
        seq: u64,
    ) -> Receiver<io::Result<Vec<Match>>> {
        self.job(move |db| {
            if ticket.load(std::sync::atomic::Ordering::Relaxed) != seq {
                return Ok(vec![]);
            }
            db.search(&q, scope)
        })
    }
    pub fn backup(&mut self) -> io::Result<PathBuf> {
        self.sync(None)?;
        #[cfg(feature = "mdsync")]
        return self.full("manual").recv().map_err(Error::other)?;
        #[cfg(not(feature = "mdsync"))]
        self.job(|db| db.snapshot("manual"))
            .recv()
            .map_err(Error::other)?
    }
    pub fn backups(&self) -> io::Result<Vec<PathBuf>> {
        let mut files = vec![];
        #[cfg(feature = "mdsync")]
        let root = &self.home;
        #[cfg(not(feature = "mdsync"))]
        let root = &self.dir;
        for item in fs::read_dir(root.join("Backups"))? {
            let item = item?;
            if item.file_type()?.is_file()
                && item.path().extension().is_some_and(|e| {
                    if cfg!(feature = "mdsync") {
                        e == "wnbackup"
                    } else {
                        e == "sqlite3"
                    }
                })
            {
                files.push(item.path());
            }
        }
        files.sort_by_key(|p| std::cmp::Reverse(p.metadata().ok().and_then(|m| m.modified().ok())));
        Ok(files)
    }
    pub fn recover(&mut self, path: PathBuf) -> io::Result<(Tree, Blocks)> {
        self.sync(None)?;
        #[cfg(feature = "mdsync")]
        if path.extension().is_some_and(|e| e == "wnbackup") {
            return self.switch_to(&path);
        }
        let (tree, snap) = self
            .job(move |db| db.restore(&path))
            .recv()
            .map_err(Error::other)??;
        Ok((tree, snap.blocks()?))
    }
}
fn readable(b: &Block, text: &mut String) {
    for c in &b.cells {
        if !text.is_empty() {
            text.push(' ')
        }
        if let Some(inner) = &c.content {
            for child in inner.iter() {
                readable(child, text)
            }
        } else {
            text.push_str(&c.s)
        }
    }
}
fn preview(text: &str, query: &str) -> String {
    let folded = text.to_lowercase();
    let at = folded
        .find(query)
        .map_or(0, |byte| folded[..byte].chars().count());
    let start = at.saturating_sub(14);
    let mut line = if start > 0 {
        String::from("…")
    } else {
        String::new()
    };
    line.extend(
        text.chars()
            .skip(start)
            .take(90)
            .map(|c| if c.is_control() { ' ' } else { c }),
    );
    line
}
impl Database {
    fn tree(&self) -> io::Result<Tree> {
        let bytes: Vec<u8> = self
            .con
            .query_row("SELECT tree FROM workspace WHERE id=1", [], |r| r.get(0))
            .map_err(Error::other)?;
        let tree: Tree = serde_json::from_slice(&bytes)?;
        if !tree.validate() {
            return Err(Error::other("无效页面树"));
        }
        Ok(tree)
    }
    fn initialize_library(&self) -> io::Result<()> {
        fs::create_dir_all(self.dir.join("Backups"))?;
        let exists: bool = self
            .con
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='media')",
                [],
                |r| r.get(0),
            )
            .map_err(Error::other)?;
        if !exists && self.version > 1 {
            self.snapshot("before-upgrade")?;
        }
        self.con.execute_batch("CREATE TABLE IF NOT EXISTS media(id TEXT PRIMARY KEY, original BLOB NOT NULL, preview BLOB NOT NULL);
          PRAGMA temp_store=FILE; PRAGMA temp.cache_size=-256;
          CREATE TEMP TABLE search_text(page INTEGER,slot INTEGER,body TEXT,folded TEXT,PRIMARY KEY(page,slot)) WITHOUT ROWID;").map_err(Error::other)?;
        let today: String = self
            .con
            .query_row("SELECT strftime('%Y%m%d','now','localtime')", [], |r| {
                r.get(0)
            })
            .map_err(Error::other)?;
        let mut automatic: Vec<_> = fs::read_dir(self.dir.join("Backups"))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.to_string_lossy().ends_with("-daily.sqlite3"))
            .collect();
        if !cfg!(feature = "mdsync")
            && self.version > 1
            && !automatic
                .iter()
                .any(|p| p.file_name().unwrap().to_string_lossy().starts_with(&today))
        {
            if let Err(e) = self.snapshot("daily") {
                eprintln!("Daily backup failed: {e}");
                return Ok(());
            }
            automatic.sort();
            for old in automatic.iter().rev().skip(6) {
                let _ = fs::remove_file(old);
            }
        }
        Ok(())
    }
    fn snapshot(&self, kind: &str) -> io::Result<PathBuf> {
        let stamp:String=self.con.query_row("SELECT strftime('%Y%m%d-%H%M%f','now','localtime') || '-' || lower(hex(randomblob(3)))",[],|r|r.get(0)).map_err(Error::other)?;
        let path = self
            .dir
            .join("Backups")
            .join(format!("{stamp}-{kind}.sqlite3"));
        let tmp = path.with_extension("partial");
        let result = (|| {
            self.con
                .execute("VACUUM main INTO ?1", [tmp.to_string_lossy().as_ref()])
                .map_err(Error::other)?;
            File::options()
                .read(true)
                .write(true)
                .open(&tmp)?
                .sync_all()?;
            fs::rename(&tmp, &path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result.map(|()| path)
    }
    fn check_asset(&self, block: &Block) -> io::Result<()> {
        if let Some(key) = block.extras.as_ref().and_then(|e| e.asset.as_ref()) {
            self.con.query_row("SELECT 1 FROM main.media WHERE id=?1 AND length(original)>0 AND length(preview)>0",[key],|_|Ok(())).map_err(Error::other)?;
        }
        for c in &block.cells {
            if let Some(body) = &c.content {
                for nested in body.iter() {
                    self.check_asset(nested)?
                }
            }
        }
        Ok(())
    }
    fn restore(&mut self, path: &Path) -> io::Result<(Tree, Snapshot)> {
        if path.parent() != Some(&self.dir.join("Backups")) || !path.symlink_metadata()?.is_file() {
            return Err(Error::other("备份路径无效"));
        }
        self.con
            .execute(
                "ATTACH DATABASE ?1 AS copy",
                [path.to_string_lossy().as_ref()],
            )
            .map_err(Error::other)?;
        let result = (|| {
            let version: i64 = self
                .con
                .query_row("PRAGMA copy.user_version", [], |r| r.get(0))
                .map_err(Error::other)?;
            let integrity: String = self
                .con
                .query_row("PRAGMA copy.quick_check", [], |r| r.get(0))
                .map_err(Error::other)?;
            if version != SCHEMA || integrity != "ok" {
                return Err(Error::other("备份版本或完整性检查失败"));
            }
            let media:bool=self.con.query_row("SELECT EXISTS(SELECT 1 FROM copy.sqlite_master WHERE name='media' AND type='table')",[],|r|r.get(0)).map_err(Error::other)?;
            self.snapshot("before-restore")?;
            let tx = self.con.unchecked_transaction().map_err(Error::other)?;
            #[cfg(feature = "mdsync")]
            sync::before_restore(&tx)?;
            tx.execute_batch("DELETE FROM main.blocks; DELETE FROM main.docs; DELETE FROM main.media;
                INSERT INTO main.docs SELECT page,layout FROM copy.docs;
                INSERT INTO main.blocks SELECT page,slot,data FROM copy.blocks;
                UPDATE main.workspace SET tree=(SELECT tree FROM copy.workspace WHERE id=1),revision=revision+1 WHERE id=1;").map_err(Error::other)?;
            #[cfg(feature = "markdown")]
            tx.execute_batch(
                "DELETE FROM main.md_pages;DELETE FROM main.md_source;
            INSERT INTO main.md_source SELECT * FROM copy.md_source;
            INSERT INTO main.md_pages SELECT * FROM copy.md_pages;",
            )
            .map_err(Error::other)?;
            if media {
                tx.execute_batch(
                    "INSERT INTO main.media SELECT id,original,preview FROM copy.media;",
                )
                .map_err(Error::other)?;
            }
            #[cfg(feature = "mdsync")]
            sync::restore_files(&tx)?;
            let tree = self.tree()?;
            for page in &tree.pages {
                if !page.cover.is_empty() && !page.cover.starts_with("scene-") {
                    self.con.query_row("SELECT 1 FROM main.media WHERE id=?1 AND length(original)>0 AND length(preview)>0",[&page.cover],|_|Ok(())).map_err(Error::other)?;
                }
                let blocks = self.load(page.id)?.blocks()?;
                for block in blocks.iter() {
                    if !crate::rich::valid(&block) {
                        return Err(Error::other("备份中的块结构无效"));
                    }
                    self.check_asset(&block)?;
                }
            }
            let snap = self.load(tree.active)?;
            tx.commit().map_err(Error::other)?;
            self.version += 1;
            self.indexed.clear();
            Ok((tree, snap))
        })();
        let _ = self.con.execute_batch("DETACH DATABASE copy");
        result
    }
    fn patch_index(&self, page: Id, delta: &Delta) -> io::Result<()> {
        let mut update = self
            .con
            .prepare_cached("INSERT OR REPLACE INTO search_text VALUES(?1,?2,?3,?4)")
            .map_err(Error::other)?;
        for (&slot, bytes) in &delta.rows {
            let mut text = String::new();
            readable(&serde_json::from_slice(bytes)?, &mut text);
            update
                .execute(params![page, slot, text, text.to_lowercase()])
                .map_err(Error::other)?;
        }
        Ok(())
    }
    fn index(&mut self, id: Id) -> io::Result<()> {
        if self.indexed.contains(&id) {
            return Ok(());
        }
        let blocks = self.load(id)?.blocks()?;
        let tx = self.con.transaction().map_err(Error::other)?;
        tx.execute("DELETE FROM search_text WHERE page=?1", [id])
            .map_err(Error::other)?;
        {
            let mut s = tx
                .prepare("INSERT INTO search_text VALUES(?1,?2,?3,?4)")
                .map_err(Error::other)?;
            let mut text = String::new();
            for (i, b) in blocks.iter().enumerate() {
                text.clear();
                readable(&b, &mut text);
                if !text.is_empty() {
                    s.execute(params![id, i, text, text.to_lowercase()])
                        .map_err(Error::other)?;
                }
            }
        }
        tx.commit().map_err(Error::other)?;
        self.indexed.insert(id);
        Ok(())
    }
    fn search(&mut self, q: &str, scope: Option<Id>) -> io::Result<Vec<Match>> {
        let q = q.trim().to_lowercase();
        let tree = self.tree()?;
        let mut hits = vec![];
        let pages: Vec<_> = tree
            .pages
            .iter()
            .filter(|p| scope.is_none_or(|id| id == p.id) && !tree.hidden(p.id))
            .collect();
        if scope.is_none() {
            for p in &pages {
                if p.title().to_lowercase().contains(&q) {
                    hits.push(Match {
                        id: p.id,
                        slot: None,
                        snippet: String::new(),
                    });
                }
            }
            hits.sort_by_key(|h| tree.page(h.id).title().to_lowercase() != q);
        }
        if !q.is_empty() {
            // Let each page contribute a match before a repetitive long document
            // can fill every result slot.
            let mut rest = Vec::new();
            for p in pages {
                if hits.len() >= 100 {
                    break;
                }
                self.index(p.id)?;
                let mut stmt=self.con.prepare_cached("SELECT slot,body FROM search_text WHERE page=?1 AND instr(folded,?2)>0 ORDER BY slot LIMIT ?3").map_err(Error::other)?;
                let found = stmt
                    .query_map(params![p.id, q, 100 - hits.len()], |row| {
                        Ok((row.get::<_, usize>(0)?, row.get::<_, String>(1)?))
                    })
                    .map_err(Error::other)?;
                for (i, row) in found.enumerate() {
                    let (slot, text) = row.map_err(Error::other)?;
                    let hit = Match {
                        id: p.id,
                        slot: Some(slot),
                        snippet: preview(&text, &q),
                    };
                    if i == 0 {
                        hits.push(hit)
                    } else if rest.len() < 100 {
                        rest.push(hit)
                    } else {
                        break;
                    }
                }
            }
            hits.extend(rest);
        }
        hits.truncate(100);
        Ok(hits)
    }
}
