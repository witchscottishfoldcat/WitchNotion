// One independent I/O executor per workspace. Only the foreground save
// protocol can commit editor state. This connection owns publication metadata.
use super::*;
use notify::{RecursiveMode, Watcher};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicI64, Ordering},
    },
    time::SystemTime,
};
pub(super) mod catalog;
pub(super) mod files;
mod merge;
pub(crate) mod rich;
mod worker;
use files::*;
use worker::Engine;

pub(super) fn export_assets(con: &Connection, blocks: &Blocks, path: &Path) -> io::Result<()> {
    if path.try_exists()? {
        return Err(Error::other("目标已存在，请另选新文件名。不会覆盖原件。"));
    }
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Engine::attachments(con, blocks, dir)
}

pub(super) const SCHEMA:&str="
CREATE TABLE sync_files(page INTEGER PRIMARY KEY REFERENCES docs(page) ON DELETE CASCADE,
 path TEXT UNIQUE, title TEXT NOT NULL DEFAULT '', rev INTEGER NOT NULL DEFAULT 1,
 dirty INTEGER NOT NULL DEFAULT 1, hash TEXT NOT NULL DEFAULT '', hold TEXT NOT NULL DEFAULT '');
CREATE TABLE sync_ops(page INTEGER PRIMARY KEY, rev INTEGER NOT NULL,path TEXT NOT NULL,
 expected TEXT NOT NULL, target TEXT NOT NULL, tmp TEXT NOT NULL, old TEXT NOT NULL);
CREATE TABLE sync_history(seq INTEGER PRIMARY KEY,page INTEGER NOT NULL,hash TEXT NOT NULL,UNIQUE(page,hash));
CREATE INDEX sync_recency ON sync_history(page,seq);
CREATE TABLE sync_pinned(hash TEXT PRIMARY KEY);
CREATE TABLE sync_settings(id INTEGER PRIMARY KEY CHECK(id=1),paused INTEGER NOT NULL);
INSERT INTO sync_settings VALUES(1,0);
CREATE TABLE sync_ids(root INTEGER PRIMARY KEY,data BLOB NOT NULL);";

#[derive(Clone)]
pub(crate) struct Incoming {
    pub base: Arc<Base>,
    pub overlay: rich::Rows,
    pub path: String,
    pub hash: String,
    pub merged: bool,
    pub title: String,
}
pub(super) fn outbox(
    tx: &rusqlite::Transaction<'_>,
    id: Id,
    incoming: Option<&Incoming>,
) -> io::Result<()> {
    if let Some(msg) = incoming {
        tx.execute(
            "INSERT OR REPLACE INTO sync_history(page,hash) VALUES(?,?)",
            params![id, msg.hash],
        )
        .map_err(Error::other)?;
        tx.execute("INSERT INTO sync_files(page,path,title,dirty,hash) VALUES(?1,?2,?3,?4,?5)
        ON CONFLICT(page) DO UPDATE SET path=excluded.path,title=excluded.title,dirty=excluded.dirty,hash=excluded.hash,rev=rev+1,hold=''",
        params![id,msg.path,msg.title,msg.merged,msg.hash]).map_err(Error::other)?;
    } else {
        tx.execute("INSERT INTO sync_files(page) VALUES(?1) ON CONFLICT(page) DO UPDATE SET rev=rev+1,dirty=1",[id]).map_err(Error::other)?;
    }
    Ok(())
}
pub(super) fn before_restore(tx: &rusqlite::Transaction<'_>) -> io::Result<()> {
    if tx
        .query_row("SELECT EXISTS(SELECT 1 FROM main.sync_ops)", [], |r| {
            r.get::<_, bool>(0)
        })
        .map_err(Error::other)?
    {
        return Err(Error::other("文件同步尚未完成，请稍后重试恢复"));
    }
    tx.execute_batch("DELETE FROM main.sync_files; DELETE FROM main.sync_ids; UPDATE main.sync_settings SET paused=1;").map_err(Error::other)
}
pub(super) fn restore_files(tx: &rusqlite::Transaction<'_>) -> io::Result<()> {
    // Never import a backup's paths as write permissions. Restored pages
    // start detached, under new non-colliding names, after explicit resume.
    tx.execute_batch(
        "INSERT INTO main.sync_ids SELECT * FROM copy.sync_ids;
        INSERT INTO main.sync_files(page) SELECT page FROM main.docs;",
    )
    .map_err(Error::other)
}

#[derive(Clone, Default, PartialEq, Debug)]
pub(crate) struct Status {
    pub local_line: String,
    pub remote_line: String,
    pub path: String,
    pub rev: i64,
    pub disk: String,
    pub error: String,
    pub conflict: bool,
    pub missing: bool,
    pub hold: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    Local,
    Remote,
    Both,
    Recreate,
    Recover,
}
#[derive(Clone)]
pub(crate) enum Command {
    Check,
    Pause(bool),
    Resolve(Id, Status, Choice),
}
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Report {
    pub files: HashMap<Id, Status>,
    pub paused: bool,
    pub issue: String,
    pub busy: bool,
}
pub(crate) enum Proposal {
    Content(Option<Id>, Incoming),
    Renamed(Id, String, String),
}
struct Mail {
    report: Report,
    proposal: Option<(i64, Proposal)>,
}
pub(crate) struct Pulse {
    pub(super) gate: Mutex<()>,
    pub revision: AtomicI64,
    signal: Mutex<Option<mpsc::SyncSender<()>>>,
    command: Mutex<Option<Command>>,
    stopped: AtomicBool,
    editing_title: AtomicI64,
    changed: AtomicBool,
    mail: Mutex<Mail>,
}
impl Pulse {
    pub(super) fn new(rev: i64) -> Self {
        Self {
            gate: Mutex::new(()),
            revision: AtomicI64::new(rev),
            signal: Mutex::new(None),
            command: Mutex::new(None),
            stopped: AtomicBool::new(false),
            editing_title: AtomicI64::new(0),
            changed: AtomicBool::new(false),
            mail: Mutex::new(Mail {
                report: Default::default(),
                proposal: None,
            }),
        }
    }
    pub(crate) fn delivered(&self) -> bool {
        self.changed.load(Ordering::Acquire)
    }
    pub(crate) fn title(&self, id: Id) {
        if self.editing_title.swap(id, Ordering::AcqRel) != 0 && id == 0 {
            self.ping();
        }
    }
    fn ping(&self) {
        if let Some(tx) = &*self.signal.lock().unwrap() {
            let _ = tx.try_send(());
        }
    }
    pub(super) fn committed(&self, rev: i64) {
        if self.revision.swap(rev, Ordering::AcqRel) != rev {
            self.ping();
        }
    }
    pub(crate) fn request(&self, cmd: Command) {
        let mut slot = self.command.lock().unwrap();
        if slot.is_none() || !matches!(cmd, Command::Check) {
            *slot = Some(cmd);
        }
        drop(slot);
        self.ping();
    }
    pub(crate) fn poll(&self, ready: bool, report: &mut Report) -> Option<Proposal> {
        if !self.changed.swap(false, Ordering::AcqRel) {
            return None;
        }
        let mut mail = self.mail.lock().unwrap();
        *report = mail.report.clone();
        if !ready && mail.proposal.is_some() {
            self.changed.store(true, Ordering::Release);
            return None;
        }
        let (rev, proposal) = mail.proposal.take()?;
        if self.revision.load(Ordering::Acquire) != rev {
            drop(mail);
            self.request(Command::Check);
            return None;
        }
        Some(proposal)
    }
    fn send(&self, report: Report, proposal: Option<(i64, Proposal)>, wake: &Wake) {
        let mut m = self.mail.lock().unwrap();

        m.report = report;
        m.proposal = proposal;
        self.changed.store(true, Ordering::Release);
        drop(m);
        wake();
    }
}

pub(crate) struct Service {
    pulse: Arc<Pulse>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Service {
    pub(crate) fn start(store: &Storage, wake: Wake) -> io::Result<Self> {
        let dir = store.dir.clone();
        let pulse = store.pulse.clone();
        pulse.stopped.store(false, Ordering::Release);
        let p = pulse.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        *p.signal.lock().unwrap() = Some(tx.clone());
        let worker = thread::Builder::new()
            .name("markdown-sync".into())
            .spawn(move || {
                let mut engine = match Engine::open(&dir) {
                    Ok(e) => e,
                    Err(e) => {
                        p.send(
                            Report {
                                issue: e.to_string(),
                                ..Default::default()
                            },
                            None,
                            &wake,
                        );
                        return;
                    }
                };
                let changed = Arc::new(Mutex::new(HashSet::new()));
                let paths = changed.clone();
                let rescan = Arc::new(AtomicBool::new(false));
                let full = rescan.clone();
                let mut watcher =
                    notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                        match event {
                            Ok(e) if !e.need_rescan() && !e.paths.is_empty() => {
                                if e.kind.is_access() || e.paths.iter().all(|v| ignored(v)) {
                                    return;
                                }
                                let mut set = paths.lock().unwrap();
                                for path in e.paths {
                                    if set.len() >= 256 {
                                        full.store(true, Ordering::Release);
                                        break;
                                    }
                                    set.insert(path);
                                }
                            }
                            _ => full.store(true, Ordering::Release),
                        }
                        let _ = tx.try_send(());
                    })
                    .ok();
                let mut watch_ok = watcher
                    .as_mut()
                    .is_some_and(|w| w.watch(&engine.root, RecursiveMode::Recursive).is_ok());
                let mut wait = Duration::ZERO;
                loop {
                    let mut forced = wait.is_zero();
                    if !forced {
                        match rx.recv_timeout(wait) {
                            Err(RecvTimeoutError::Disconnected) => break,
                            Err(RecvTimeoutError::Timeout) => forced = true,
                            Ok(()) => {
                                let start = Instant::now();
                                while !p.stopped.load(Ordering::Acquire)
                                    && p.command.lock().unwrap().is_none()
                                    && start.elapsed() < Duration::from_millis(1500)
                                {
                                    if rx.recv_timeout(Duration::from_millis(320)).is_err() {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    let _guard = p.gate.lock().unwrap();
                    engine.editing_title = p.editing_title.load(Ordering::Acquire);
                    let cmd = p.command.lock().unwrap().take();
                    if p.stopped.load(Ordering::Acquire) {
                        let _ = engine.pass(cmd, false);
                        break;
                    }
                    if !watch_ok {
                        watch_ok = watcher.as_mut().is_some_and(|w| {
                            w.watch(&engine.root, RecursiveMode::Recursive).is_ok()
                        });
                    }
                    forced |= rescan.swap(false, Ordering::AcqRel);
                    for path in changed.lock().unwrap().drain() {
                        if let Ok(local) = path.strip_prefix(&engine.root)
                            && let Some(name) = local.to_str()
                        {
                            engine.invalidate(name);
                        }
                    }
                    let explicit = cmd.is_some();
                    let retry;
                    match engine.pass(cmd, forced) {
                        Ok((mut report, proposal)) => {
                            retry = report.busy;
                            if !watch_ok && report.issue.is_empty() {
                                report.issue = "系统监听不可用，已改为定时核对".into();
                            }
                            // Filesystem echoes that do not change status or content
                            // need no new frame. Commands still get an acknowledgement.
                            if explicit || proposal.is_some() || {
                                let last = p.mail.lock().unwrap();
                                last.report != report || last.proposal.is_some()
                            } {
                                p.send(report, proposal, &wake);
                            }
                        }
                        Err(e) => {
                            p.send(
                                Report {
                                    issue: e.to_string(),
                                    ..Default::default()
                                },
                                None,
                                &wake,
                            );
                            retry = true;
                        }
                    }
                    wait = Duration::from_secs(if retry {
                        2
                    } else if watch_ok {
                        90
                    } else {
                        5
                    });
                }
            })?;
        Ok(Self {
            pulse,
            worker: Some(worker),
        })
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        self.pulse.stopped.store(true, Ordering::Release);
        self.pulse.ping();
        if let Some(thread) = self.worker.take() {
            let _ = thread.join();
        }
        self.pulse.signal.lock().unwrap().take();
    }
}
