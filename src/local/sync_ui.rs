use super::storage::sync::{Choice, Command, Proposal, Report, Service, Status};
use super::style::{BODY, DANGER, EDGE, Glyph, INK, MUTED, icon, text};
use super::*;
use std::path::Path;

#[derive(Default)]
pub(super) struct SyncUi {
    pub service: Option<Service>,
    pub report: Report,
    pub open: bool,
    pub waiting: bool,
    pub backup: Option<std::sync::mpsc::Receiver<io::Result<PathBuf>>>,
    pub result: Option<String>,
}
fn bounds(v: Viewport) -> Rect {
    Rect::new(
        ((v.width - 590.) / 2.).round(),
        ((v.height - 395.) / 2.).round(),
        590.,
        395.,
    )
}
#[derive(Clone, Copy)]
enum Do {
    Folder,
    History,
    Check,
    Pause,
    Resolve(Choice),
    Close,
}
fn buttons(b: Rect, state: &Status, paused: bool) -> Vec<(Rect, &'static str, Do)> {
    let mut list = vec![
        (
            Rect::new(b.x + 534., b.y + 14., 36., 36.),
            "关闭",
            Do::Close,
        ),
        (
            Rect::new(b.x + 24., b.y + 331., 146., 40.),
            "打开同步文件夹",
            Do::Folder,
        ),
        (
            Rect::new(b.x + 179., b.y + 331., 112., 40.),
            "查看快照",
            Do::History,
        ),
        (
            Rect::new(b.x + 300., b.y + 331., 125., 40.),
            if paused {
                "继续同步"
            } else {
                "暂停同步"
            },
            Do::Pause,
        ),
        (
            Rect::new(b.x + 434., b.y + 331., 132., 40.),
            "立即核对",
            Do::Check,
        ),
    ];
    if !paused && state.conflict {
        for (n, (name, action)) in [
            ("两份都保留", Choice::Both),
            ("采用外部版", Choice::Remote),
            ("采用本机版", Choice::Local),
        ]
        .into_iter()
        .enumerate()
        {
            list.push((
                Rect::new(b.x + 24. + n as f32 * 184., b.y + 260., 174., 38.),
                name,
                Do::Resolve(action),
            ));
        }
    } else if !paused && state.hold {
        list.push((
            Rect::new(b.x + 24., b.y + 260., 230., 38.),
            "保留并发副本并重新核对",
            Do::Resolve(Choice::Recover),
        ));
    } else if !paused && state.missing {
        list.push((
            Rect::new(b.x + 24., b.y + 260., 218., 38.),
            "从本机重新创建文件",
            Do::Resolve(Choice::Recreate),
        ));
    }
    list
}
pub(super) fn reveal(dir: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    let command = "open";
    #[cfg(target_os = "windows")]
    let command = "explorer.exe";
    std::process::Command::new(command)
        .arg(dir)
        .spawn()
        .map(|_| ())
}
impl Workspace {
    pub(super) fn start_sync(&mut self, wake: Box<dyn Fn() + Send>) {
        if self.sync_ui.service.is_none() {
            self.sync_ui.waiting = true;
            match Service::start(&self.db, wake) {
                Ok(service) => self.sync_ui.service = Some(service),
                Err(e) => {
                    self.sync_ui.report.issue = e.to_string();
                    self.sync_ui.waiting = false;
                }
            }
        }
    }
    pub(super) fn send_sync(&mut self, cmd: Command) {
        self.db.pulse.request(cmd);
        self.sync_ui.waiting = true;
        self.revision += 1;
    }
    pub(super) fn check_sync(&mut self) {
        self.send_sync(Command::Check)
    }
    pub(super) fn poll_sync(&mut self) {
        if let Some(pending) = &self.sync_ui.backup {
            match pending.try_recv() {
                Ok(result) => {
                    self.sync_ui.backup = None;
                    self.sync_ui.result = Some(match result {
                        Ok(path) => format!(
                            "已完成完整备份    {}",
                            path.file_name().unwrap().to_string_lossy()
                        ),
                        Err(err) => format!("备份失败   {err}"),
                    });
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.sync_ui.backup = None;
                    self.sync_ui.result = Some("备份任务未完成".into())
                }
                _ => (),
            }
        }
        if self.sync_ui.result.is_some() && self.panel.as_ref().is_some_and(Panel::backup_notice) {
            let message = self.sync_ui.result.take().unwrap();
            self.notice(message);
        }
        if self.sync_ui.service.is_none() {
            return;
        }
        let e = &self.editor.editor;
        let ready = !self.db.pending()
            && self.db.error.is_none()
            && self.rename.is_none()
            && self.panel.is_none()
            && self.settings.is_none()
            && self.md_task.is_none()
            && !self.choosing()
            && self.menu.is_none()
            && !self.body_drag
            && self.pressed.is_none()
            && self.dragging.is_none()
            && self.interaction.idle()
            && e.mark.is_none()
            && e.parents.is_empty()
            && !e.selecting
            && e.resize.is_none()
            && !e.menu
            && e.editing_url.is_none();
        if self.db.pulse.delivered() {
            self.sync_ui.waiting = false;
        }
        let result = self.db.pulse.poll(ready, &mut self.sync_ui.report);
        let Some(proposal) = result else { return };
        match proposal {
            Proposal::Renamed(id, path, title) => {
                if self.tree.pages.iter().any(|p| p.id == id) {
                    self.tree.edit(id).name = title.clone();
                    self.db.rename_external(&self.tree, id, path, title);
                    self.refresh();
                }
            }
            Proposal::Content(page, mut change) => {
                let id = page.unwrap_or_else(|| self.tree.add(0, change.title.clone()));
                let order: Vec<u8> = (0..change.base.len() as u32)
                    .flat_map(|n| (n | crate::markdown::TAG).to_le_bytes())
                    .collect();
                if self.tree.active == id {
                    match Blocks::restore_inner(
                        &order,
                        change.overlay.iter().map(|(&i, v)| Ok((i, v.clone()))),
                        Some(change.base.clone()),
                    ) {
                        Ok(blocks) => {
                            let e = &mut self.editor.editor;
                            e.d.receive(blocks);
                            e.flow = Default::default();
                            e.boxes = None;
                            self.checkpoint();
                        }
                        Err(e) => {
                            self.notice(e.to_string());
                            return;
                        }
                    }
                }
                let delta = Delta {
                    order: Some(order),
                    origin: Some(change.base.id),
                    rows: std::mem::take(&mut change.overlay),
                    incoming: Some(change),
                };
                self.db.queue(Some(&self.tree), Some((id, delta)));
                self.refresh();
            }
        }
    }
    pub(super) fn sync_label(&self) -> (&'static str, bool) {
        if self.sync_ui.backup.is_some() {
            return ("正在完整备份", false);
        }
        if self.sync_ui.result.is_some() {
            return ("备份结果 · 查看", true);
        }
        let r = &self.sync_ui.report;
        if r.paused {
            return ("同步已暂停", true);
        }
        if !r.issue.is_empty() {
            return ("同步需检查", true);
        }
        let state = r.files.get(&self.tree.active);
        if state.is_some_and(|s| s.conflict) {
            return ("同步冲突 · 处理", true);
        }
        if state.is_some_and(|s| s.missing) {
            return ("文件缺失 · 查看", true);
        }
        if state.is_some_and(|s| !s.error.is_empty()) {
            return ("仅本机 · 查看", true);
        }
        if self.sync_ui.waiting || r.busy || state.is_none() {
            return ("正在核对 MD", false);
        }
        if r.files.values().any(|s| !s.error.is_empty()) {
            return ("其他页面需检查", true);
        }
        ("已同步到 MD", false)
    }
    pub(super) fn sync_event(&mut self, event: Event<'_>) -> Option<Update> {
        if !self.sync_ui.open {
            return None;
        }
        let b = self.motion.sheet(bounds(self.view));
        let action = match event {
            Event::Resize(_) | Event::Closing | Event::Focus(_) => return None,
            Event::Key {
                key: Key::Escape,
                pressed: true,
                ..
            } => Some(Do::Close),
            Event::Pointer {
                phase: Pointer::Down,
                at,
                ..
            } if !b.contains(at) => Some(Do::Close),
            Event::Pointer {
                phase: Pointer::Down,
                at,
                ..
            } => {
                let status = self
                    .sync_ui
                    .report
                    .files
                    .get(&self.tree.active)
                    .cloned()
                    .unwrap_or_default();
                buttons(b, &status, self.sync_ui.report.paused)
                    .into_iter()
                    .find(|(r, _, _)| r.contains(at))
                    .map(|(_, _, a)| a)
            }
            _ => return Some(Update::Idle),
        };
        if let Some(a) = action {
            match a {
                Do::Close => self.sync_ui.open = false,
                Do::Folder | Do::History => {
                    let name = if matches!(a, Do::Folder) {
                        "Notes"
                    } else {
                        "SyncHistory"
                    };
                    if let Err(e) = reveal(&self.db.dir.join(name)) {
                        self.sync_ui.open = false;
                        self.notice(e.to_string());
                    }
                }
                Do::Check => {
                    if self.flush() {
                        self.check_sync();
                    }
                }
                Do::Pause => self.send_sync(Command::Pause(!self.sync_ui.report.paused)),
                Do::Resolve(choice) => {
                    if !self.db.pending()
                        && let Some(s) = self.sync_ui.report.files.get(&self.tree.active).cloned()
                    {
                        self.send_sync(Command::Resolve(self.tree.active, s, choice));
                        self.sync_ui.open = false;
                    }
                }
            }
        }
        Some(Update::Redraw)
    }
    pub(super) fn sync_panel(&self, f: &mut Frame<'_>) {
        if !self.sync_ui.open {
            return;
        }
        let b = self.motion.sheet(bounds(f.viewport()));
        let r = &self.sync_ui.report;
        let current = r.files.get(&self.tree.active).cloned().unwrap_or_default();
        let x = b.x + 24.;
        let y = b.y;
        let a = self.prefs.accent();
        f.overlay(
            Rect::new(0., 0., self.view.width, self.view.height),
            0x18231d,
            self.motion.darken(0.21),
        );
        let _ = f.plane(b, 0, |f| {
            style::card(f, b);
            text(f, x, y + 16., "Markdown 双向同步", 20., INK, true);
            text(
                f,
                x,
                y + 58.,
                &sidebar::trim(f, &current.path, 527., 14.),
                14.,
                MUTED,
                false,
            );
            f.fill(Rect::new(x, y + 91., 542., 1.), EDGE, 0.);
            let (label, warning) = self.sync_label();
            text(
                f,
                x,
                y + 106.,
                label,
                16.,
                if warning { DANGER } else { a },
                true,
            );
            let msg = if !r.issue.is_empty() {
                &r.issue
            } else if !current.error.is_empty() {
                &current.error
            } else if r.paused {
                "本机继续保存。恢复同步后将重新检查磁盘。"
            } else {
                "同步目录内的 Markdown 文件可用其他编辑器直接修改。"
            };
            text(
                f,
                x,
                y + 138.,
                &sidebar::trim(f, msg, 540., 14.),
                14.,
                BODY,
                false,
            );
            if current.conflict {
                text(
                    f,
                    x,
                    y + 173.,
                    &sidebar::trim(f, &format!("本机   {}", current.local_line), 540., 13.),
                    13.,
                    INK,
                    false,
                );
                text(
                    f,
                    x,
                    y + 199.,
                    &sidebar::trim(f, &format!("外部   {}", current.remote_line), 540., 13.),
                    13.,
                    INK,
                    false,
                );
                text(
                    f,
                    x,
                    y + 226.,
                    "采用一方前会保留双方快照。建议优先保留两份。",
                    13.,
                    MUTED,
                    false,
                );
            } else {
                text(
                    f,
                    x,
                    y + 182.,
                    "新建页面会自动写到同步文件夹。也可以把 .md 文件复制到其中。",
                    14.,
                    BODY,
                    false,
                );
                text(
                    f,
                    x,
                    y + 212.,
                    "高级格式保存在 .witchnotion，迁移请用「备份与恢复」。",
                    14.,
                    BODY,
                    false,
                );
                if !current.missing && !current.hold {
                    let errors = r.files.values().filter(|s| !s.error.is_empty()).count();
                    text(
                        f,
                        x,
                        y + 263.,
                        &format!("共 {} 个页面    ·    {} 个需要检查", r.files.len(), errors),
                        13.,
                        MUTED,
                        false,
                    );
                }
            }
            f.fill(Rect::new(x, y + 314., 542., 1.), EDGE, 0.);
            for (rect, name, action) in buttons(b, &current, r.paused) {
                if matches!(action, Do::Close) {
                    icon(f, Glyph::Close, rect.x + 18., rect.y + 18., MUTED);
                    continue;
                }
                let primary = matches!(action, Do::Folder | Do::Resolve(Choice::Both));
                if primary {
                    style::capsule(f, rect, false, self.prefs.palette())
                } else {
                    style::bordered(f, rect, 13., EDGE, style::SOFT)
                }
                let t = Text::new(14., if primary { 0xffffff } else { BODY });
                f.label(
                    Point {
                        x: rect.x + ((rect.w - f.text_width(name, t)) * 0.5).round(),
                        y: rect.y + 10.,
                    },
                    rect.w,
                    name,
                    t,
                );
            }
            Ok(())
        });
    }
}
