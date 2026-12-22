use super::storage::Match;
use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc::{Receiver, TryRecvError},
};
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mode {
    Global,
    Find,
    Link,
    Move,
    Backups,
    Confirm,
    Notice,
}
use Mode::*;
const ITEM: f32 = 55.;
use super::style::{BODY, DANGER, EDGE, Glyph, ICON, INK, MUTED, icon, text as label, theme};
pub(super) struct Panel {
    mode: Mode,
    pub(super) rise: f32,
    pub input: Input,
    results: Vec<Match>,
    files: Vec<PathBuf>,
    selected: usize,
    start: usize,
    pending: Option<Receiver<io::Result<Vec<Match>>>>,
    generation: Arc<AtomicU64>,
    status: String,
}
impl Panel {
    fn new(mode: Mode) -> Self {
        Self {
            mode,
            rise: 0.,
            input: Input::default(),
            results: vec![],
            files: vec![],
            selected: 0,
            start: 0,
            pending: None,
            generation: Arc::new(AtomicU64::new(0)),
            status: String::new(),
        }
    }
    #[cfg(feature = "mdsync")]
    pub(super) fn backup_notice(&self) -> bool {
        self.mode == Notice && self.status.starts_with("正在创建完整备份")
    }
    pub fn editing(&self) -> bool {
        matches!(self.mode, Global | Find | Link | Move)
    }
    pub(super) fn kind(&self) -> u8 {
        self.mode as u8
    }
    fn len(&self) -> usize {
        match self.mode {
            Backups => 1 + usize::from(cfg!(feature = "mdsync")) + self.files.len(),
            Confirm => 2,
            Notice => 1,
            _ => self.results.len(),
        }
    }
    fn visible(v: Viewport) -> usize {
        (((v.height - 204.) / ITEM) as usize).clamp(3, 8)
    }
    fn bounds(&self, v: Viewport) -> Rect {
        let w = (v.width - 80.).min(650.);
        let rows = self.len().max(1).min(Self::visible(v));
        let h = if self.mode == Notice {
            168.
        } else if self.mode == Confirm {
            222.
        } else {
            120. + ITEM * rows as f32
        };
        Rect::new(
            ((v.width - w) * 0.5).floor(),
            ((v.height - 120. - ITEM * Self::visible(v) as f32) * 0.45)
                .round()
                .clamp(22., 100.)
                + self.rise,
            w,
            h,
        )
    }
    fn field(&self, v: Viewport) -> Rect {
        let b = self.bounds(v);
        Rect::new(b.x + 17., b.y + 44., b.w - 34., 40.)
    }
    fn shift(&mut self, by: isize, v: Viewport) {
        if self.len() == 0 {
            return;
        }
        self.selected = (self.selected as isize + by).rem_euclid(self.len() as isize) as usize;
        self.start = self
            .start
            .min(self.selected)
            .max((self.selected + 1).saturating_sub(Self::visible(v)));
    }
    pub fn prepare(&mut self, f: &Frame<'_>) {
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(v) => Some(v),
                Err(TryRecvError::Disconnected) => Some(Err(io::Error::other("搜索线程已关闭"))),
                Err(_) => None,
            };
            if let Some(result) = result {
                self.pending = None;
                match result {
                    Ok(hits) => {
                        self.status = if hits.is_empty() {
                            "没有匹配结果".into()
                        } else {
                            String::new()
                        };
                        self.results = hits;
                    }
                    Err(e) => self.status = e.to_string(),
                }
            }
        }
        if self.editing() {
            self.input
                .prepare(f, self.field(f.viewport()), true, theme());
        }
    }
}
impl Workspace {
    pub(super) fn notice(&mut self, msg: impl Into<String>) {
        let mut p = Panel::new(Notice);
        p.status = msg.into();
        self.panel = Some(p);
        self.revision += 1;
    }
    pub(super) fn open_panel(&mut self, mode: Mode) {
        self.end_title(false);
        self.menu = None;
        self.editor.editor.menu = false;
        self.editor.editor.finish();
        self.checkpoint_and_save();
        if !self.flush() {
            return;
        }
        let mut p = Panel::new(mode);
        if mode == Backups {
            match self.db.backups() {
                Ok(paths) => p.files = paths,
                Err(e) => {
                    self.notice(e.to_string());
                    return;
                }
            }
        }
        self.panel = Some(p);
        self.revision += 1;
        self.lookup();
    }
    fn checkpoint_and_save(&mut self) {
        if self.checkpoint() {
            self.remember()
        }
    }
    fn lookup(&mut self) {
        let Some(p) = &mut self.panel else { return };
        if !p.editing() {
            return;
        }
        let q = p.input.value().trim().to_lowercase();
        p.selected = 0;
        p.start = 0;
        p.results.clear();
        if matches!(p.mode, Link | Move) || q.is_empty() {
            p.pending = None;
            p.generation.fetch_add(1, Ordering::Relaxed);
            if p.mode != Find {
                p.results = self
                    .tree
                    .pages
                    .iter()
                    .filter(|page| {
                        (p.mode != Move || page.id != self.tree.active)
                            && !self.tree.hidden(page.id)
                            && page.title().to_lowercase().contains(&q)
                    })
                    .map(|page| Match {
                        id: page.id,
                        slot: None,
                        snippet: String::new(),
                    })
                    .collect();
            }
            p.status = if p.mode == Find {
                "输入关键词查找正文"
            } else if p.results.is_empty() {
                "没有匹配的页面"
            } else {
                ""
            }
            .into();
        } else {
            let seq = p.generation.fetch_add(1, Ordering::Relaxed) + 1;
            p.status = "正在查找…".into();
            p.pending = Some(self.db.search(
                q,
                (p.mode == Find).then_some(self.tree.active),
                p.generation.clone(),
                seq,
            ));
        }
    }
    pub(super) fn panel_ime(&mut self, edit: Ime<'_>) {
        if let Some(p) = &mut self.panel
            && p.editing()
            && p.input.ime(edit) == Edit::Changed
        {
            self.lookup()
        }
    }
    pub(super) fn panel_event(&mut self, event: Event<'_>) -> Update {
        let p = self.panel.as_mut().unwrap();
        let v = self.view;
        let b = p.bounds(v);
        match event {
            Event::Key {
                key, pressed: true, ..
            } => match key {
                Key::Escape => self.panel = None,
                Key::Enter => self.accept(),
                Key::Up => p.shift(-1, v),
                Key::Down => p.shift(1, v),
                Key::Tab if matches!(p.mode, Global | Find) => {
                    p.mode = if p.mode == Global { Find } else { Global };
                    self.lookup()
                }
                _ if p.editing() && p.input.handle(event, p.field(v)) == Edit::Changed => {
                    self.lookup()
                }
                _ => {}
            },
            Event::Text(_) | Event::Compose(_) if p.editing() => {
                if p.input.handle(event, p.field(v)) == Edit::Changed {
                    self.lookup()
                }
            }
            Event::Pointer {
                phase: Pointer::Down,
                at,
                ..
            } => {
                let x = at.x - b.x;
                let y = at.y - b.y;
                if !b.contains(at) || (x > b.w - 52. && y < 44.) {
                    self.panel = None
                } else if matches!(p.mode, Global | Find) && y < 43. && x > b.w - 190. {
                    p.mode = if p.mode == Global { Find } else { Global };
                    self.lookup()
                } else if y >= 96. && y < b.h - 12. {
                    let index = p.start + ((y - 96.) / ITEM) as usize;
                    if index < p.len() {
                        p.selected = index;
                        self.accept()
                    }
                } else if p.editing() {
                    p.input.handle(event, p.field(v));
                }
            }
            Event::Pointer {
                phase: Pointer::Move,
                at,
                ..
            } => {
                let y = at.y - b.y - 96.;
                if b.contains(at) && y >= 0. {
                    let i = p.start + (y / ITEM) as usize;
                    if i < p.len() && i != p.selected && p.mode != Confirm {
                        p.selected = i
                    } else {
                        return Update::Idle;
                    }
                } else {
                    return Update::Idle;
                }
            }
            Event::Pointer { .. } if p.editing() => {
                p.input.handle(event, p.field(v));
            }
            Event::Scroll { delta, .. } => {
                if p.mode != Confirm {
                    let max = p.len().saturating_sub(Panel::visible(v));
                    p.start = p
                        .start
                        .saturating_add_signed(delta.y.signum() as isize)
                        .min(max);
                    if p.len() > 0 {
                        p.selected = p
                            .selected
                            .clamp(p.start, p.start + Panel::visible(v) - 1)
                            .min(p.len() - 1)
                    }
                }
            }
            _ => return Update::Idle,
        }
        Update::Redraw
    }
    fn accept(&mut self) {
        let Some(mut p) = self.panel.take() else {
            return;
        };
        let i = p.selected;
        match p.mode {
            Notice => (),
            #[cfg(feature = "mdsync")]
            Backups if i == 0 && self.window.is_some() => {
                if self.sync_ui.backup.is_none() {
                    let id = self.window.unwrap();
                    let receiver = self.db.full("manual");
                    self.db.notify_after_jobs(Box::new(id.notifier()));
                    self.sync_ui.backup = Some(receiver);
                    self.sync_ui.result = None;
                }
                self.notice("正在创建完整备份，可以关闭此提示继续编辑。");
            }
            #[cfg(feature = "mdsync")]
            Backups if i == 1 => {
                if let Err(e) = super::sync_ui::reveal(&self.db.home.join("Backups")) {
                    self.notice(e.to_string())
                }
            }
            Backups if i == 0 => match self.db.backup() {
                Ok(path) => self.notice(format!(
                    "备份成功   {}",
                    path.file_name().unwrap().to_string_lossy()
                )),
                Err(err) => self.notice(format!("备份失败   {err}")),
            },
            Backups => {
                let mut ask = Panel::new(Confirm);
                ask.files
                    .push(p.files[i - 1 - usize::from(cfg!(feature = "mdsync"))].clone());
                self.panel = Some(ask)
            }
            Confirm if i == 0 => self.open_panel(Backups),
            Confirm => {
                let restored = {
                    #[cfg(feature = "mdsync")]
                    {
                        self.sync_ui.service.take();
                    }
                    let result = self.db.recover(p.files.remove(0));
                    #[cfg(feature = "mdsync")]
                    {
                        if result.is_ok() {
                            self.sync_ui = Default::default();
                            self.prefs = settings::Preferences::load(&self.db);
                            self.collapsed = self.prefs.start_collapsed;
                        }
                        if let Some(id) = self.window {
                            self.db.wake(Box::new(id.notifier()));
                            self.start_sync(Box::new(id.notifier()));
                        }
                    }
                    result
                };
                match restored {
                    Ok((tree, blocks)) => {
                        let db = &self.db;
                        self.editor = Self::restore(&tree, tree.active, blocks);
                        self.editor.editor.media.db = Some(db.dir.join("workspace.sqlite3"));
                        self.editor.editor.gutter = self.gutter();
                        self.editor.editor.prefs = self.prefs;
                        self.editor.focused = true;
                        self.header = Default::default();
                        self.tree = tree;
                        self.trash = false;
                        self.scroll = 0.;
                        self.refresh();
                        self.ensure_visible();
                        self.notice("已恢复工作空间。恢复前的版本已自动备份。")
                    }
                    Err(err) => self.notice(format!("恢复失败，工作空间未替换   {err}")),
                }
            }
            _ => {
                let Some(hit) = p.results.get(i) else {
                    self.panel = Some(p);
                    return;
                };
                if p.mode == Move {
                    self.send_group(hit.id)
                } else if p.mode == Link {
                    let title = self.tree.page(hit.id).title();
                    self.editor.editor.d.tagged(
                        &format!("@{title} "),
                        format!("page:{}", hit.id),
                        true,
                    );
                    self.collect();
                } else if self.activate(hit.id)
                    && let Some(index) = hit.slot
                {
                    let e = &mut self.editor.editor;
                    while !e.parents.is_empty() {
                        e.leave_cell()
                    }
                    let doc = &mut e.d;
                    if index >= doc.blocks.len() {
                        return;
                    }
                    while doc.heights.hidden(index) {
                        let Some(fold) = (0..index).rev().find(|&n| {
                            !doc.heights.hidden(n)
                                && doc.blocks[n].kind == crate::model::Kind::Fold
                                && !doc.blocks[n].open
                                && doc.blocks.subtree_end(n) > index
                        }) else {
                            break;
                        };
                        doc.toggle(fold, 0);
                    }
                    doc.jump(index);
                    let query = p.input.value().trim().to_lowercase();
                    let b = &doc.blocks[index];
                    if let Some((c, at)) =
                        b.cells
                            .iter()
                            .take(b.count())
                            .enumerate()
                            .find_map(|(i, c)| {
                                let s = c.s.to_lowercase();
                                s.find(&query).map(|k| (i, crate::model::units(&s[..k])))
                            })
                    {
                        let cell = &b.cells[c];
                        doc.pos.c = c;
                        doc.pos.anchor = cell.snap(at);
                        doc.pos.u = cell.snap(at + crate::model::units(&query));
                    }
                }
            }
        }
    }
    pub(super) fn paint_panel(&self, f: &mut Frame<'_>) {
        let Some(p) = &self.panel else { return };
        let v = f.viewport();
        let b = p.bounds(v);
        f.overlay(
            Rect::new(0., 0., v.width, v.height),
            0x1b2e1b,
            self.motion.darken(0.16),
        );
        let _ = f.plane(b, 0, |f| {
            style::card(f, b);
            let x = b.x + 22.;
            let y = b.y;
            let title = match p.mode {
                Global => "搜索整个工作空间",
                Find => "在当前页面查找",
                Link => "引用页面",
                Move => "移动到页面",
                Backups => "备份与恢复",
                Confirm => "恢复这份备份？",
                Notice => "WitchNotion",
            };
            let header_icon = match p.mode {
                Global | Find => Glyph::Search,
                Link => Glyph::Link,
                Move => Glyph::External,
                Backups | Confirm => Glyph::Archive,
                Notice => Glyph::Page,
            };
            icon(f, header_icon, x + 6., y + 23., ICON);
            label(f, x + 24., y + 12., title, 16., INK, true);
            icon(f, Glyph::Close, b.x + b.w - 28., y + 23., MUTED);
            if matches!(p.mode, Global | Find) {
                label(
                    f,
                    b.x + b.w - 172.,
                    y + 14.,
                    if p.mode == Global {
                        "仅查本页"
                    } else {
                        "查找全部"
                    },
                    13.,
                    MUTED,
                    false,
                );
                style::keycap(f, b.x + b.w - 70., y + 23., "Tab", false);
                f.fill(Rect::new(b.x + b.w - 54., y + 14., 1., 18.), EDGE, 0.);
            }
            if p.editing() {
                p.input.paint(
                    f,
                    p.field(v),
                    "输入关键词，使用 ↑ ↓ 选择，回车打开",
                    true,
                    Theme {
                        accent: self.prefs.accent(),
                        tint: self.prefs.palette().tint,
                        ..theme()
                    },
                )
            } else {
                let subtitle = match p.mode {
                    Backups if cfg!(feature = "mdsync") => {
                        "完整备份包含笔记、附件、同步历史和设置。每日备份保留最近 7 份。"
                    }
                    Confirm if cfg!(feature = "mdsync") => {
                        "校验后切换到独立副本，原目录会保留，并自动创建恢复前备份。"
                    }
                    Backups => {
                        "选择备份可恢复全部笔记与图片。每天首次重开时自动备份，保留最近 7 份。"
                    }
                    Confirm => "将替换当前工作空间。继续前会自动备份当前内容。",
                    _ => &p.status,
                };
                label(
                    f,
                    x,
                    y + 51.,
                    &super::sidebar::trim(f, subtitle, b.w - 44., 14.),
                    14.,
                    BODY,
                    false,
                );
                if p.mode == Confirm {
                    label(
                        f,
                        x,
                        y + 74.,
                        &p.files[0].file_name().unwrap().to_string_lossy(),
                        12.,
                        self.prefs.accent(),
                        false,
                    )
                }
            }
            if p.len() == 0 {
                label(f, x, y + 108., &p.status, 14., INK, false)
            }
            for i in (p.start..p.len()).take(Panel::visible(v)) {
                let yy = y + 96. + (i - p.start) as f32 * ITEM;
                if i == p.selected {
                    f.fill(
                        Rect::new(b.x + 12., yy, b.w - 24., 52.),
                        if p.mode == Confirm && i == 1 {
                            style::ALERT
                        } else {
                            self.prefs.palette().tint
                        },
                        style::ROW_RADIUS,
                    )
                }
                let (title, detail) = match p.mode {
                    Notice => ("知道了".to_owned(), String::new()),
                    Confirm => (
                        (if i == 0 {
                            "取消"
                        } else {
                            "确认恢复并重新载入"
                        })
                        .into(),
                        String::new(),
                    ),
                    Backups if cfg!(feature = "mdsync") && i == 0 => (
                        "创建完整备份".into(),
                        "保存所有页面、Markdown 文件、高级格式和未同步的编辑".into(),
                    ),
                    Backups if cfg!(feature = "mdsync") && i == 1 => (
                        "打开备份文件夹".into(),
                        "把 .wnbackup 放到这里，重新打开此面板即可恢复".into(),
                    ),
                    Backups if i == 0 => {
                        ("立即备份".into(), "创建包含图片的独立 SQLite 快照".into())
                    }
                    Backups => {
                        let file = &p.files[i - 1 - usize::from(cfg!(feature = "mdsync"))];
                        let name = file.file_name().unwrap().to_string_lossy();
                        let kind = if name.contains("daily") {
                            "每日自动备份"
                        } else if name.contains("manual") {
                            "手动备份"
                        } else if name.contains("upgrade") {
                            "升级前备份"
                        } else {
                            "恢复前备份"
                        };
                        (
                            format!(
                                "{kind}     {}",
                                name.split('-').take(2).collect::<Vec<_>>().join(" ")
                            ),
                            name.into_owned(),
                        )
                    }
                    _ => {
                        let hit = &p.results[i];
                        let mut names = vec![];
                        let mut id = hit.id;
                        while id != 0 {
                            let page = self.tree.page(id);
                            names.push(page.title());
                            id = page.parent;
                        }
                        names.reverse();
                        let desc = hit.slot.map_or_else(
                            || "页面".into(),
                            |slot| format!("第 {} 块    {}", slot + 1, hit.snippet),
                        );
                        (names.join("  /  "), desc)
                    }
                };
                let color = if p.mode == Confirm && i == 1 {
                    DANGER
                } else {
                    INK
                };
                let glyph = match p.mode {
                    Backups if i == 0 => Glyph::Plus,
                    Backups => Glyph::Archive,
                    Confirm if i == 0 => Glyph::Close,
                    Confirm => Glyph::Back,
                    Notice => Glyph::Check,
                    Link => Glyph::Link,
                    Move => Glyph::External,
                    _ => Glyph::Page,
                };
                icon(
                    f,
                    glyph,
                    x + 12.,
                    yy + 26.,
                    if color == DANGER {
                        DANGER
                    } else if i == p.selected {
                        self.prefs.accent()
                    } else {
                        ICON
                    },
                );
                if i == p.selected {
                    icon(f, Glyph::Chevron, b.x + b.w - 33., yy + 26., MUTED);
                }
                let x = x + 30.;
                f.clipped(Rect::new(x, yy, b.w - 106., 52.), |f| {
                    let q = p.input.value().trim().to_lowercase();
                    if !q.is_empty() {
                        for (text, size, dy) in [(&title, 14., 5.), (&detail, 12., 27.)] {
                            let lower = text.to_lowercase();
                            if let Some(at) = lower.find(&q)
                                && let Some(before) = text.get(..at)
                                && let Some(matched) = text.get(at..at + q.len())
                            {
                                let mut style = Text::new(size, INK);
                                if size > 13. {
                                    style = style.bold()
                                }
                                let left = x + 4. + f.text_width(before, style);
                                f.fill(
                                    Rect::new(
                                        left - 1.,
                                        yy + dy + 1.,
                                        f.text_width(matched, style) + 2.,
                                        size + 3.,
                                    ),
                                    0xffe6a8,
                                    3.,
                                );
                            }
                        }
                    }
                    label(
                        f,
                        x + 4.,
                        yy + if detail.is_empty() { 15. } else { 5. },
                        &title,
                        14.,
                        color,
                        true,
                    );
                    label(f, x + 4., yy + 27., &detail, 12., MUTED, false)
                })
            }
            Ok(())
        });
    }
}
