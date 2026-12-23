#[cfg(target_os = "macos")]
pub(crate) mod tiles;
// Single-window, local-first workspace. Only the UI thread owns editable blocks.
mod blocks;
pub(crate) mod edit;
mod floating;
#[cfg(feature = "markdown")]
mod md;
mod page;
mod panel;
pub(crate) mod settings;
mod sidebar;
mod style;
use panel::{Mode, Panel};
pub(crate) mod media;
mod storage;
#[cfg(feature = "mdsync")]
mod sync_ui;
mod transitions;
mod tree;
#[cfg(feature = "mdsync")]
mod updates;
use transitions::Track;
#[cfg(wn_type_lab)]
mod type_lab;
use super::{
    Wn,
    host::Editor,
    model::{Cell, Doc},
    store::Blocks,
};
use sidebar::{Action, DropAt, Hit, SIDE};
use std::{cell::RefCell, io, path::PathBuf};
pub(crate) use storage::Delta;
use storage::{Storage, blank};
use tree::{Id, Tree};
use witchui::{
    widgets::{Edit, Input, Theme},
    *,
};

fn directory() -> io::Result<PathBuf> {
    if let Some(path) = std::env::var_os("WITCHNOTION_HOME").filter(|p| !p.is_empty()) {
        return Ok(path.into());
    }
    #[cfg(target_os = "macos")]
    let (key, tail) = (
        "HOME",
        if cfg!(feature = "mdsync") {
            if std::env::var_os("WN_MOTION_PREVIEW").is_some() {
                "Library/Application Support/WitchNotion Motion"
            } else {
                "Library/Application Support/WitchNotion Vault"
            }
        } else if cfg!(feature = "markdown") {
            "Library/Application Support/WitchNotion Markdown"
        } else if cfg!(wn_render_lab) {
            "Library/Application Support/WitchNotion Render Lab"
        } else if cfg!(wn_type_lab) {
            "Library/Application Support/WitchNotion Typography"
        } else {
            "Library/Application Support/WitchNotion"
        },
    );
    #[cfg(target_os = "windows")]
    let (key, tail) = (
        "LOCALAPPDATA",
        if cfg!(feature = "mdsync") {
            "WitchNotion Vault"
        } else if cfg!(feature = "markdown") {
            "WitchNotion Markdown"
        } else {
            "WitchNotion"
        },
    );
    Ok(
        PathBuf::from(std::env::var_os(key).ok_or_else(|| io::Error::other("未找到用户数据目录"))?)
            .join(tail),
    )
}

pub fn run_local() -> io::Result<()> {
    #[cfg(feature = "markdown")]
    if md::cli()? {
        return Ok(());
    }
    let (db, tree, blocks) = match directory().and_then(|path| Storage::open(&path)) {
        Ok(data) => data,
        Err(error) => {
            eprintln!("{error}");
            return run(
                Window::new("WitchNotion", 580., 180.),
                OpenError(error.to_string()),
            );
        }
    };
    let mut app = Workspace::new(db, tree, blocks);
    loop {
        let slot = RefCell::new(Some(&mut app));
        run_windows(
            Window::new(
                if cfg!(feature = "mdsync") {
                    "WitchNotion · Markdown 与完整备份"
                } else if cfg!(feature = "markdown") {
                    "WitchNotion · Markdown 副本"
                } else if cfg!(wn_render_lab) {
                    "WitchNotion · 中文渲染实验"
                } else if cfg!(wn_type_lab) {
                    "WitchNotion · 中文排版实验"
                } else {
                    "WitchNotion"
                },
                1190.,
                785.,
            )
            .minimum(880., 540.),
            Limits {
                windows: 1,
                ..Limits::default()
            },
            |id| {
                let state = slot.borrow_mut().take().unwrap();
                state.window = Some(id);
                state.db.wake(Box::new(id.notifier()));
                #[cfg(feature = "mdsync")]
                state.start_sync(Box::new(id.notifier()));
                #[cfg(feature = "mdsync")]
                if state.prefs.auto_updates {
                    state.updates.start(id, state.db.home.clone(), true)
                }
                state
            },
        )?;
        // OS close callbacks are notifications, not cancellable requests.
        // Retain the model and reopen with a visible retry action on failure.
        if app.flush() {
            return Ok(());
        }
    }
}

impl Wn {
    fn changes(&mut self) -> Option<Delta> {
        if self.parents.is_empty() {
            return self
                .d
                .blocks
                .take_dirty()
                .map(|i| self.d.blocks.snapshot(i));
        }
        let mut changed = self.d.blocks.take_dirty().is_some();
        let outer = self.parents[0].doc.blocks.take_dirty();
        for p in &mut self.parents[1..] {
            changed |= p.doc.blocks.take_dirty().is_some();
        }
        if !changed {
            return outer.map(|i| self.parents[0].doc.blocks.snapshot(i));
        }
        // Preserve the nested editing session while committing its parent cell.
        let mut children = self.d.blocks.copy(0..self.d.blocks.len());
        for (i, p) in self.parents.iter().enumerate().rev() {
            let pos = p.doc.pos;
            let mut b = p.doc.blocks[pos.b].clone();
            if children != p.original {
                b.cells[pos.c] = Cell::from_blocks(children)
            }
            if i == 0 {
                let mut delta = outer.map(|n| p.doc.blocks.snapshot(n)).unwrap_or_default();
                delta.put(pos.b, &b);
                return Some(delta);
            }
            children = p.doc.blocks.copy(0..p.doc.blocks.len());
            children[pos.b] = b;
        }
        None
    }
}

struct Workspace {
    motion: transitions::Motion,
    #[cfg(feature = "mdsync")]
    sync_ui: sync_ui::SyncUi,
    #[cfg(feature = "mdsync")]
    updates: updates::Updates,
    #[cfg(feature = "markdown")]
    md_task: Option<md::Task>,
    interaction: blocks::Interaction,
    header: page::Header,
    window: Option<WindowId>,
    panel: Option<Panel>,
    prefs: settings::Preferences,
    settings: Option<settings::Settings>,
    drops_ready: bool,
    editor: Editor,
    tree: Tree,
    db: Storage,
    rows: Vec<(Id, usize, bool)>,
    view: Viewport,
    scroll: f32,
    trash: bool,
    collapsed: bool,
    rename: Option<(Id, String, Input)>,
    menu: Option<(Id, Rect)>,
    hover: Hit,
    pressed: Option<(Id, Point)>,
    dragging: Option<DropAt>,
    body_drag: bool,
    revision: u64,
}
impl Workspace {
    fn new(db: Storage, tree: Tree, blocks: Blocks) -> Self {
        let rows = tree.visible(false);
        let mut editor = Self::restore(&tree, tree.active, blocks);
        editor.editor.media.db = Some(db.dir.join("workspace.sqlite3"));
        let prefs = settings::Preferences::load(&db);
        editor.editor.gutter = if prefs.start_collapsed { 1. } else { SIDE };
        editor.editor.prefs = prefs;
        let mut app = Self {
            motion: Default::default(),
            #[cfg(feature = "mdsync")]
            sync_ui: Default::default(),
            #[cfg(feature = "mdsync")]
            updates: Default::default(),
            interaction: Default::default(),
            header: Default::default(),
            window: None,
            panel: None,
            #[cfg(feature = "markdown")]
            md_task: None,
            drops_ready: false,
            editor,
            tree,
            db,
            rows,
            view: Viewport {
                width: 1190.,
                height: 785.,
                scale: 1.,
            },
            scroll: 0.,
            trash: false,
            collapsed: prefs.start_collapsed,
            prefs,
            settings: None,
            rename: None,
            menu: None,
            hover: Hit::None,
            pressed: None,
            dragging: None,
            body_drag: false,
            revision: 1,
        };
        app.ensure_visible();
        app
    }
    fn restore(tree: &Tree, id: Id, blocks: Blocks) -> Editor {
        let mut doc = Doc::from_blocks(blocks);
        doc.inset = tree.page(id).inset();
        let (b, c, u, scroll) = tree.page(id).position;
        if b < doc.blocks.len() && !doc.heights.hidden(b) && c < doc.blocks[b].count() {
            let u = doc.blocks[b].cells[c].snap(u);
            doc.pos = crate::model::Pos { b, c, u, anchor: u };
            doc.scroll = scroll.max(0.);
        }
        Editor::with_doc(doc)
    }
    fn checkpoint(&mut self) -> bool {
        let e = &self.editor.editor;
        let d = e.parents.first().map_or(&e.d, |p| &p.doc);
        let page = self.tree.edit(self.tree.active);
        let pos = (d.pos.b, d.pos.c, d.pos.u, d.scroll);
        if page.position != pos {
            page.position = pos;
            return true;
        }
        false
    }
    fn collect(&mut self) {
        if let Some(delta) = self.editor.editor.changes() {
            #[cfg(feature = "mdsync")]
            {
                self.sync_ui.waiting = true;
            }
            if let Some(peer) = self.editor.editor.d.peer.take() {
                self.db.queue_docs(
                    None,
                    [(self.tree.active, delta), peer].into_iter().collect(),
                );
            } else {
                self.db.queue(None, Some((self.tree.active, delta)));
            }
        }
    }
    fn flush(&mut self) -> bool {
        self.collect();
        self.db.sync(None).is_ok()
    }
    fn remember(&mut self) {
        self.db.queue(Some(&self.tree), None);
        self.revision += 1;
    }
    fn refresh(&mut self) {
        self.rows = self.tree.visible(self.trash);
        self.clamp_scroll();
        self.revision += 1;
    }
    fn install(&mut self, id: Id, blocks: Blocks, new: bool) {
        self.interaction.cancel();
        self.header = Default::default();
        self.checkpoint();
        let mut editor = Self::restore(&self.tree, id, blocks);
        editor.focused = self.editor.focused;
        editor.editor.media.db = Some(self.db.dir.join("workspace.sqlite3"));
        editor.editor.gutter = self.gutter();
        editor.editor.prefs = self.prefs;
        self.editor = editor;
        self.tree.active = id;
        self.tree.reveal(id);
        self.trash = false;
        #[cfg(feature = "mdsync")]
        self.db.pulse.title(0);
        self.rename = None;
        self.menu = None;
        self.body_drag = false;
        self.refresh();
        self.ensure_visible();
        let doc = new.then(|| (id, self.editor.editor.d.blocks.snapshot(usize::MAX)));
        self.db.queue(Some(&self.tree), doc);
    }
    fn activate(&mut self, id: Id) -> bool {
        self.editor.editor.finish();
        if self.tree.hidden(id) {
            return false;
        }
        if id == self.tree.active {
            return true;
        }
        self.collect();
        if let Ok(Some(blocks)) = self.db.sync(Some(id)) {
            self.install(id, blocks, false);
            return true;
        }
        false
    }
    fn add(&mut self, parent: Id, copy: Option<Id>) {
        self.editor.editor.finish();
        self.collect();
        let Ok(source) = self.db.sync(copy) else {
            return;
        };
        let title = copy
            .map(|id| format!("{} 副本", self.tree.page(id).title()))
            .unwrap_or_default();
        let id = self.tree.add(parent, title);
        if let Some(original) = copy {
            let p = self.tree.page(original).clone();
            let dst = self.tree.edit(id);
            dst.icon = p.icon;
            dst.cover = p.cover;
            dst.crop = p.crop;
        } else {
            self.tree.edit(id).cover = self.prefs.default_cover().into();
        }
        self.install(id, source.unwrap_or_else(blank), true);
        self.rename(id);
    }
    fn rename(&mut self, id: Id) {
        if !self.activate(id) {
            return;
        }
        self.editor.editor.d.scroll = 0.;
        self.editor.editor.d.follow = false;
        self.editor.editor.boxes = None;
        self.editor.editor.menu = false;
        let old = self.tree.page(id).name.clone();
        let mut input = Input::default();
        input.set(&old);
        input.select_all();
        #[cfg(feature = "mdsync")]
        self.db.pulse.title(id);
        self.rename = Some((id, old, input));
        self.editor.editor.title_focus = true;
        self.editor.focused = false;
        self.revision += 1;
    }
    fn on_title(&mut self, edit: Edit) {
        if edit == Edit::Submit {
            self.end_title(false);
            self.editor.editor.d.jump(0);
            return;
        }
        if edit == Edit::Changed
            && let Some((id, _, text)) = &self.rename
        {
            self.tree.edit(*id).name = text.value().to_owned();
            self.remember();
        }
        self.revision += 1;
    }
    fn end_title(&mut self, cancel: bool) {
        if let Some((id, old, input)) = self.rename.take() {
            if cancel {
                self.tree.edit(id).name = old;
                self.remember()
            } else if let state = input.text_state()
                && state.marked.is_some()
            {
                self.tree.edit(id).name = state.value.chars().filter(|c| !c.is_control()).collect();
                self.remember()
            }
            #[cfg(feature = "mdsync")]
            self.db.pulse.title(0);
            self.editor.editor.title_focus = false;
            self.editor.focused = true;
            self.revision += 1;
        }
    }
    fn remove(&mut self, id: Id) {
        self.editor.editor.finish();
        self.collect();
        if self.tree.under(self.tree.active, id) {
            let parent = self.tree.page(id).parent;
            let fallback = if parent != 0 {
                Some(parent)
            } else {
                self.tree
                    .pages
                    .iter()
                    .find(|p| p.id != id && p.parent == 0 && !p.deleted)
                    .map(|p| p.id)
            };
            let Ok(next) = self.db.sync(fallback) else {
                return;
            };
            self.tree.edit(id).deleted = true;
            let to = fallback.unwrap_or_else(|| self.tree.add(0, String::new()));
            self.install(to, next.unwrap_or_else(blank), fallback.is_none());
        } else {
            self.tree.edit(id).deleted = true;
            self.refresh();
            self.remember();
        }
    }
    fn action(&mut self, id: Id, a: Action) {
        self.menu = None;
        let parent = self.tree.page(id).parent;
        match a {
            Action::Rename => self.rename(id),
            Action::Child => self.add(id, None),
            Action::Copy => self.add(parent, Some(id)),
            Action::Delete => self.remove(id),
            Action::Restore => {
                self.collect();
                if let Ok(Some(data)) = self.db.sync(Some(id)) {
                    self.tree.restore(id);
                    self.install(id, data, false);
                }
            }
            _ => {
                match a {
                    Action::Up => self.tree.step(id, -1),
                    Action::Down => self.tree.step(id, 1),
                    Action::Out if parent != 0 => {
                        self.tree.move_to(id, self.tree.page(parent).parent, None);
                    }
                    Action::Fold => self.tree.edit(id).folded ^= true,
                    _ => return,
                }
                self.refresh();
                self.remember()
            }
        }
    }
    fn pick(&mut self) {
        self.end_title(false);
        if !self.window.is_some_and(|w| w.pick_image()) {
            self.notice("无法打开图片选择器")
        }
    }
    fn dispatch_editor(&mut self) {
        if let Some(msg) = self.editor.editor.media.notice.take() {
            self.notice(msg);
            return;
        }
        if self.editor.editor.menu && self.editor.editor.mention {
            self.open_panel(Mode::Link);
        }
        if let Some(action) = self.editor.editor.pending_link.take() {
            if action == "inline-color" {
                self.inline_palette();
            } else if let Some((page, key)) = crate::rich::block_link(&action) {
                if self.tree.pages.iter().any(|p| p.id == page) && self.activate(page) {
                    let e = &mut self.editor.editor;
                    while !e.parents.is_empty() {
                        e.leave_cell()
                    }
                    if let Some(i) = e.d.blocks.find_link(key) {
                        crate::wn_jump(e, i + 1)
                    } else {
                        self.notice("原块已移动或删除")
                    }
                } else {
                    self.notice("无法打开原页面")
                }
            } else if action == "pick-image" {
                self.pick()
            } else if action == "page-link" {
                self.open_panel(Mode::Link)
            } else if let Some(id) = action
                .strip_prefix("page:")
                .and_then(|s| s.parse::<Id>().ok())
            {
                if !self.tree.pages.iter().any(|p| p.id == id) || self.tree.hidden(id) {
                    self.notice("引用的页面已删除或不在当前工作空间")
                } else if self.activate(id) {
                    self.ensure_visible()
                }
            } else if crate::rich::safe_url(&action) {
                #[cfg(target_os = "macos")]
                let _ = std::process::Command::new("open").arg(&action).spawn();
                #[cfg(target_os = "windows")]
                let _ = std::process::Command::new("explorer.exe")
                    .arg(&action)
                    .spawn();
            }
        }
    }
    fn handle(&mut self, event: Event<'_>) -> Update {
        if let Event::Resize(v) = event {
            self.view = v;
            self.clamp_scroll();
            if self.menu.is_some() {
                self.menu = None
            }
        }
        if matches!(event, Event::Closing | Event::Focus(false)) {
            // Native close can precede unmarkText. Persist the displayed composition
            // before taking the caret checkpoint and waiting for the save barrier.
            self.editor.editor.finish();
            self.editor.editor.dismiss_query();
            self.collect();
            self.end_title(false);
            self.menu = None;
            self.pressed = None;
            self.dragging = None;
            self.body_drag = false;
            if self.checkpoint() {
                self.remember();
            }
            if self.db.pending() || matches!(event, Event::Closing) {
                self.flush();
            }
        }
        if self.panel.is_some()
            && !matches!(event, Event::Resize(_) | Event::Closing | Event::Focus(_))
        {
            return self.panel_event(event);
        }
        if self.floating_event(event) || self.page_event(event) {
            return Update::Redraw;
        }
        if self.block_event(event) {
            return Update::Redraw;
        }
        if let Event::OpenFile(path) = event {
            if let Err(e) = self.editor.editor.attach_file(path) {
                self.notice(e.to_string())
            }
            return Update::Redraw;
        }
        if let Event::Key {
            key,
            pressed: true,
            modifiers: m,
        } = event
        {
            if key == Key::Escape && (self.menu.is_some() || self.rename.is_some()) {
                self.end_title(true);
                self.menu = None;
                return Update::Redraw;
            }
            if let Key::Other(code) = key
                && (m.command || m.control)
            {
                #[cfg(target_os = "macos")]
                let shortcuts = [45, 1];
                #[cfg(target_os = "windows")]
                let shortcuts = [78, 83];
                #[cfg(target_os = "macos")]
                let keys = [35, 3, 8, 7, 9, 34];
                #[cfg(target_os = "windows")]
                let keys = [80, 70, 67, 88, 86, 73];
                if code == keys[0] || code == keys[1] {
                    self.open_panel(if code == keys[0] {
                        Mode::Global
                    } else {
                        Mode::Find
                    });
                    return Update::Redraw;
                }
                if code == keys[5] && m.shift {
                    self.pick();
                    return Update::Redraw;
                }
                if self.rename.is_none()
                    && let Some(i) = keys[2..5].iter().position(|k| *k == code)
                {
                    media::clipboard(&mut self.editor.editor, b"CXV"[i] as i32);
                    return Update::Redraw;
                }
                if code == shortcuts[0] {
                    self.end_title(false);
                    self.add(if m.shift { self.tree.active } else { 0 }, None);
                    return Update::Redraw;
                }
                if code == shortcuts[1] {
                    self.flush();
                    #[cfg(feature = "mdsync")]
                    {
                        if m.shift {
                            self.sync_ui.open = true;
                        }
                        self.check_sync();
                    }
                    return Update::Redraw;
                }
            }
            self.menu = None;
        }
        if let Event::Scroll { at, delta, .. } = event
            && at.x < self.gutter()
        {
            self.scroll += delta.y;
            self.clamp_scroll();
            self.menu = None;
            return Update::Redraw;
        }
        if let Event::Pointer {
            phase: Pointer::Move,
            at,
            ..
        } = event
            && self.unchanged_hover(at)
        {
            return Update::Idle;
        }
        if let Event::Pointer { phase, at, .. } = event
            && self.pointer(event, phase, at)
        {
            return Update::Redraw;
        }
        if let Some((_, _, input)) = &mut self.rename
            && matches!(
                event,
                Event::Text(_) | Event::Compose(_) | Event::Key { .. }
            )
        {
            let edit = input.handle(event, Rect::default());
            self.on_title(edit);
            return Update::Redraw;
        }
        self.editor.event(event)
    }
    fn route_ime(&mut self, edit: Ime<'_>) -> Update {
        #[cfg(feature = "mdsync")]
        if self.sync_ui.open {
            return Update::Idle;
        }
        #[cfg(feature = "markdown")]
        if self.md_task.is_some() {
            return Update::Idle;
        }
        if self.settings.is_some() {
            return Update::Idle;
        }
        if self.choosing() {
            return Update::Idle;
        }
        if self.interaction.menu() {
            self.interaction.filter_menu(edit);
            return Update::Redraw;
        }
        if self.panel.is_some() {
            self.panel_ime(edit);
            return Update::Redraw;
        }
        if let Some((_, _, input)) = &mut self.rename {
            let change = input.ime(edit);
            self.on_title(change);
            Update::Redraw
        } else {
            let response = self.editor.ime(edit);
            self.dispatch_editor();
            self.collect();
            response
        }
    }
    fn route_event(&mut self, event: Event<'_>) -> Update {
        #[cfg(feature = "mdsync")]
        {
            if let Some(update) = self.sync_event(event) {
                return update;
            }
            if matches!(event, Event::Focus(true)) {
                self.check_sync();
            }
        }
        #[cfg(feature = "markdown")]
        {
            if self.md_task.is_some() {
                if let Event::Resize(v) = event {
                    self.view = v;
                }
                return Update::Redraw;
            }
            #[cfg(target_os = "macos")]
            let (open, export) = (31, 14);
            #[cfg(target_os = "windows")]
            let (open, export) = (79, 69);
            if self.settings.is_none()
                && self.panel.is_none()
                && !self.choosing()
                && let Event::Key {
                    key: Key::Other(c),
                    modifiers: m,
                    pressed: true,
                } = event
                && (m.command || m.control)
                && ((c == open && !m.shift) || (c == export && m.shift))
            {
                self.begin_markdown(c == export);
                return Update::Redraw;
            }
        }
        if let Some(update) = self.settings_event(event) {
            return update;
        }
        #[cfg(wn_type_lab)]
        if option_env!("WN_DISTRIBUTION").is_none()
            && type_lab::event(self.view, self.gutter(), event)
        {
            return Update::Redraw;
        }
        let result = self.handle(event);
        self.dispatch_editor();
        self.collect();
        result
    }
    fn route_perform(&mut self, r: accesskit::ActionRequest) -> Update {
        #[cfg(feature = "markdown")]
        if self.md_task.is_some() {
            return Update::Idle;
        }
        if self.settings.is_some() {
            return self.settings_perform(&r);
        }
        if let Some(result) = self.access_action(&r) {
            return result;
        }
        let result = self.editor.perform(r);
        self.collect();
        result
    }
}
impl App for &mut Workspace {
    fn wants_frame(&self) -> bool {
        self.interaction.scrolling() || self.motion.running()
    }
    fn advance(&mut self, dt: std::time::Duration, reduced: bool) -> Update {
        let moving = self.motion.running();
        if moving {
            self.motion.advance(dt, reduced || self.prefs.reduce_motion);
            self.present_motion();
        }
        if self.interaction.scrolling() {
            self.edge_frame(dt)
        } else if moving {
            Update::Redraw
        } else {
            Update::Idle
        }
    }
    fn retained_planes(&self) -> bool {
        true
    }
    fn trim(&mut self) {
        self.editor.editor.media.trim();
        self.header = Default::default();
        self.editor.trim()
    }
    fn text_state(&self) -> Option<TextState<'_>> {
        #[cfg(feature = "mdsync")]
        if self.sync_ui.open {
            return None;
        }
        #[cfg(feature = "markdown")]
        if self.md_task.is_some() {
            return None;
        }
        if self.settings.is_some() {
            return None;
        }
        if self.interaction.menu() {
            return Some(self.interaction.query.text_state());
        }
        if let Some(p) = &self.panel {
            return p.editing().then(|| p.input.text_state());
        }
        if let Some((_, _, input)) = &self.rename {
            Some(input.text_state())
        } else {
            self.editor.text_state()
        }
    }
    fn ime(&mut self, edit: Ime<'_>) -> Update {
        let before = self.motion_state();
        let update = self.route_ime(edit);
        self.transition(before, None, update)
    }
    fn event(&mut self, event: Event<'_>) -> Update {
        let before = self.motion_state();
        let update = self.route_event(event);
        self.transition(before, Some(event), update)
    }
    fn prepare(&mut self, f: &Frame<'_>) {
        self.view = f.viewport();
        self.interaction.prepare_menu(f, self.motion.popup());
        self.db.poll();
        #[cfg(feature = "markdown")]
        self.poll_md();
        #[cfg(feature = "mdsync")]
        self.poll_sync();
        #[cfg(feature = "mdsync")]
        if self.updates.poll() {
            self.revision += 1;
        }
        if !self.drops_ready {
            media::enable_drop();
            self.drops_ready = true;
        }
        media::take_drop(&mut self.editor.editor);
        if let Some(p) = &mut self.panel {
            p.prepare(f);
        }

        self.prepare_page(f);
        self.editor.prepare(f);
        let active = self.tree.active;
        self.dispatch_editor();
        if active != self.tree.active {
            self.editor.prepare(f)
        }
        self.collect();
    }
    fn draw(&mut self, f: &mut Frame<'_>) {
        self.editor.draw(f);
        self.draw_page(f);
        self.draw_workspace(f);
        #[cfg(wn_type_lab)]
        if option_env!("WN_DISTRIBUTION").is_none() {
            type_lab::paint(
                f,
                self.prefs.palette(),
                self.gutter(),
                self.body().0,
                84. + self.editor.editor.d.inset - self.editor.editor.d.scroll,
            );
        }
        self.paint_controls(f);
        self.draw_floating(f);
        self.draw_picker(f);
        self.motion.paint_exit(f, self.sheet_kind() == 0);
        self.paint_panel(f);
        self.draw_settings(f);
        #[cfg(feature = "markdown")]
        self.md_status(f);
        #[cfg(feature = "mdsync")]
        self.sync_panel(f);
    }
    fn supports_accessibility(&self) -> bool {
        true
    }
    fn accessibility(&self, v: Viewport) -> Option<accesskit::TreeUpdate> {
        self.settings_access(v).or_else(|| self.access_tree(v))
    }
    fn perform(&mut self, r: accesskit::ActionRequest) -> Update {
        let before = self.motion_state();
        let update = self.route_perform(r);
        self.transition(before, None, update)
    }
}

#[cfg(test)]
mod tests;

struct OpenError(String);
impl App for OpenError {
    fn event(&mut self, e: Event<'_>) -> Update {
        if matches!(
            e,
            Event::Key {
                key: Key::Escape,
                ..
            }
        ) {
            Update::Close
        } else {
            Update::Redraw
        }
    }
    fn draw(&mut self, f: &mut Frame<'_>) {
        f.fill(f.dirty(), 0xffffff, 0.);
        f.label(
            Point { x: 24., y: 20. },
            530.,
            "无法打开本地工作空间",
            Text::new(20., style::INK).bold(),
        );
        f.label(
            Point { x: 24., y: 63. },
            530.,
            &self.0,
            Text::new(14., style::DANGER),
        );
        f.label(
            Point { x: 24., y: 120. },
            530.,
            "请检查是否已打开其他窗口以及数据目录是否可写，再重新打开应用。",
            Text::new(14., style::MUTED),
        );
    }
}
