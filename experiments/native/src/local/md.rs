// Explicit snapshot import and no-clobber export. Neither operation grants
// permission to rewrite the source. Keep the store barrier and editor undo path.
use super::storage::MdReply;
use super::*;
use std::{
    path::Path,
    sync::mpsc::{Receiver, TryRecvError},
};
pub(super) struct Task {
    phase: Phase,
    export: bool,
}
enum Phase {
    Picking(Receiver<Option<PathBuf>>),
    Running(Receiver<io::Result<MdReply>>),
}
pub(super) fn title(path: &Path) -> io::Result<String> {
    if !path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("md") || v.eq_ignore_ascii_case("markdown"))
    {
        return Err(io::Error::other("请选择 .md 或 .markdown 文件"));
    }
    Ok(path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .take(120)
        .collect())
}
pub(super) fn samples() -> io::Result<Option<Vec<PathBuf>>> {
    let folder = std::env::var_os("WN_MD_SAMPLES")
        .map(PathBuf::from)
        .or_else(|| {
            Some(
                std::env::current_exe()
                    .ok()?
                    .parent()?
                    .parent()?
                    .join("Resources/Samples"),
            )
        });
    let Some(dir) = folder.filter(|d| d.is_dir()) else {
        return Ok(None);
    };
    let mut list = vec![];
    for entry in std::fs::read_dir(dir)? {
        let p = entry?.path();
        if p.extension()
            .is_some_and(|v| v == "md" || (cfg!(feature = "mdsync") && v == "wnsample"))
        {
            list.push(p)
        }
    }
    list.sort();
    Ok((!list.is_empty()).then_some(list))
}

#[cfg(target_os = "macos")]
fn pick(save: bool, complete: impl FnOnce(Option<PathBuf>) + Send + 'static) {
    type Completion = Box<dyn FnOnce(Option<PathBuf>) + Send>;
    unsafe extern "C" {
        fn wn_md_dialog(
            save: i32,
            token: *mut std::ffi::c_void,
            callback: unsafe extern "C" fn(*mut std::ffi::c_void, *const u8, usize),
        );
    }
    unsafe extern "C" fn callback(token: *mut std::ffi::c_void, path: *const u8, len: usize) {
        // Native sheet calls once, including cancellation; copy before returning.
        let complete = unsafe { Box::from_raw(token.cast::<Completion>()) };
        let value = if path.is_null() {
            None
        } else {
            std::str::from_utf8(unsafe { std::slice::from_raw_parts(path, len) })
                .ok()
                .map(PathBuf::from)
        };
        complete(value);
    }
    let token: Box<Completion> = Box::new(Box::new(complete));
    unsafe {
        wn_md_dialog(i32::from(save), Box::into_raw(token).cast(), callback);
    }
}
#[cfg(target_os = "windows")]
fn pick(save: bool, complete: impl FnOnce(Option<PathBuf>) + Send + 'static) {
    unsafe extern "C" {
        fn wn_md_dialog(save: i32, buf: *mut u8, len: usize) -> usize;
    }
    std::thread::spawn(move || {
        let mut data = vec![0u8; 131072];
        let n = unsafe { wn_md_dialog(i32::from(save), data.as_mut_ptr(), data.len()) };
        complete(if n == 0 || n > data.len() {
            None
        } else {
            std::str::from_utf8(&data[..n]).ok().map(PathBuf::from)
        });
    });
}
impl Workspace {
    pub(super) fn begin_markdown(&mut self, export: bool) {
        self.editor.editor.finish();
        self.editor.editor.dismiss_query();
        self.menu = None;
        self.end_title(false);
        self.collect();
        if self.checkpoint() {
            self.remember()
        }
        if !self.flush() {
            return;
        }
        let Some(window) = self.window else { return };
        let wake = window.notifier();
        let (tx, rx) = std::sync::mpsc::channel();
        self.md_task = Some(Task {
            phase: Phase::Picking(rx),
            export,
        });
        pick(export, move |value| {
            let _ = tx.send(value);
            wake();
        });
        self.revision += 1;
    }
    pub(super) fn poll_md(&mut self) {
        let Some(t) = &mut self.md_task else { return };
        let reply = match &t.phase {
            Phase::Picking(rx) => {
                let path = match rx.try_recv() {
                    Err(TryRecvError::Empty) => return,
                    Ok(Some(path)) => path,
                    _ => {
                        self.md_task = None;
                        return;
                    }
                };
                if let Err(e) = title(&path) {
                    self.md_task = None;
                    self.notice(e.to_string());
                    return;
                }
                t.phase = Phase::Running(self.db.md_job(self.tree.clone(), path, t.export));
                return;
            }
            Phase::Running(rx) => rx,
        };
        let result = match reply.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(_) => Err(io::Error::other("文件处理线程已退出")),
        };
        self.md_task = None;
        match result {
            Err(e) => self.notice(e.to_string()),
            Ok(MdReply::Exported(p)) => self.notice(format!(
                "已校验并导出副本 · {}",
                p.file_name().unwrap_or_default().to_string_lossy()
            )),
            Ok(MdReply::Imported(tree, snapshot, raw)) => {
                self.tree = tree;
                let id = self.tree.pages.last().unwrap().id;
                match snapshot.blocks() {
                    Ok(blocks) => {
                        self.install(id, blocks, false);
                        if raw > 0 {
                            self.notice(format!(
                                "有 {raw} 个片段按 Markdown 源码保留，原文件未更改。"
                            ))
                        }
                    }
                    Err(e) => self.notice(e.to_string()),
                }
            }
        }
        self.revision += 1;
    }
    pub(super) fn md_status(&self, f: &mut Frame<'_>) {
        let Some(t) = &self.md_task else {
            return;
        };
        if matches!(t.phase, Phase::Picking(_)) {
            return;
        }
        let v = f.viewport();
        f.overlay(Rect::new(0., 0., v.width, v.height), 0x172519, 0.13);
        let b = Rect::new((v.width - 320.) / 2., (v.height - 64.) / 2., 320., 64.);
        let _ = f.plane(b, 0, |f| {
            style::card(f, b);
            style::text(
                f,
                b.x + 24.,
                b.y + 22.,
                if t.export {
                    "正在校验并导出 Markdown 副本…"
                } else {
                    "正在建立索引，原文件保持不变…"
                },
                14.,
                style::INK,
                true,
            );
            Ok(())
        });
    }
}
pub(super) fn cli() -> io::Result<bool> {
    let mut args = std::env::args_os().skip(1);
    let Some(arg) = args.next() else {
        return Ok(false);
    };
    let cmd = arg.to_string_lossy();
    #[cfg(feature = "mdsync")]
    if matches!(
        cmd.as_ref(),
        "--restore-backup" | "--rebuild-notes" | "--migrate-workspace"
    ) {
        let source = PathBuf::from(
            args.next()
                .ok_or_else(|| io::Error::other("缺少源目录或备份文件"))?,
        );
        let dest = PathBuf::from(
            args.next()
                .ok_or_else(|| io::Error::other("请指定新工作空间目录"))?,
        );
        super::storage::pack::import(&cmd, &source, &dest)?;
        println!("verified {}", dest.display());
        return Ok(true);
    }
    if !matches!(
        cmd.as_ref(),
        "--md-import" | "--md-export" | "--md-inspect" | "--md-roundtrip"
    ) {
        return Ok(false);
    }
    let first = args
        .next()
        .ok_or_else(|| io::Error::other("缺少 Markdown 路径或页号"))?;
    if cmd == "--md-inspect" || cmd == "--md-roundtrip" {
        let base = crate::markdown::Base::open(Path::new(&first), 1)?;
        println!(
            "bytes={} blocks={} source_fragments={}",
            base.bytes().len(),
            base.len(),
            base.opaque_count()
        );
        if cmd == "--md-roundtrip" {
            let path = PathBuf::from(
                args.next()
                    .ok_or_else(|| io::Error::other("缺少副本路径"))?,
            );
            title(&path)?;
            let order: Vec<u8> = (0..base.len() as u32)
                .flat_map(|i| (i | crate::markdown::TAG).to_le_bytes())
                .collect();
            let blocks = Blocks::restore_inner(&order, std::iter::empty(), Some(base))?;
            crate::markdown::export_copy(&blocks, &path)?;
        }
        return Ok(true);
    }
    let (db, mut tree, _) = Storage::open(&directory()?)?;
    let export = cmd == "--md-export";
    let path = if export {
        tree.active = first.to_string_lossy().parse().map_err(io::Error::other)?;
        PathBuf::from(
            args.next()
                .ok_or_else(|| io::Error::other("缺少副本路径"))?,
        )
    } else {
        PathBuf::from(first)
    };
    title(&path)?;
    match db
        .md_job(tree, path, export)
        .recv()
        .map_err(io::Error::other)??
    {
        MdReply::Exported(p) => println!("exported {}", p.display()),
        MdReply::Imported(t, s, raw) => println!(
            "page={} blocks={} source_fragments={}",
            t.pages.last().unwrap().id,
            s.blocks()?.len(),
            raw
        ),
    }
    Ok(true)
}
