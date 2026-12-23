use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};
use witchui::accesskit as ax;
use witchui::motion::color as blend;

pub const SIDE: f32 = 244.;
const START: f32 = 143.;
const ROW: f32 = 35.;
use super::style::{
    BG, BODY as DARK, DANGER, EDGE, Glyph, HOT, ICON, INK, LABEL, MUTED, PAD, ROW_RADIUS, SOFT,
    SURFACE, icon, keycap,
};
const HEADER_TEXT_X: f32 = 57.;
const SEARCH: Rect = Rect::new(SIDE - 51., 10., 40., 40.);
const NEW: Rect = Rect::new(16., 61., SIDE - 32., 40.);
#[derive(PartialEq, Eq, Clone, Copy, Hash)]
pub(super) enum Action {
    Rename,
    Child,
    Copy,
    Up,
    Down,
    Out,
    Delete,
    Restore,
    Fold,
}
const ACTIONS: [(Action, &str); 7] = [
    (Action::Rename, "重命名"),
    (Action::Child, "新建子页面"),
    (Action::Copy, "复制页面"),
    (Action::Up, "向上移动"),
    (Action::Down, "向下移动"),
    (Action::Out, "移出一级"),
    (Action::Delete, "移到回收站"),
];
#[derive(PartialEq, Eq, Clone, Copy, Hash)]
pub(super) enum Hit {
    None,
    Panel,
    New,
    #[cfg(feature = "markdown")]
    Markdown(bool),
    Settings,
    Search,
    Image,
    Backup,
    Trash,
    Row(Id),
    More(Id),
    Action(Id, Action),
    Toggle,
    Title,
    Save,
    Back,
    Nav(usize),
    Menu,
}
#[derive(PartialEq, Eq, Clone, Copy, Hash)]
pub(super) struct DropAt {
    parent: Id,
    before: Option<Id>,
    target: Id,
    edge: i8,
}
pub(super) fn stamp(v: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish().max(1)
}
#[allow(
    clippy::too_many_arguments,
    reason = "positional drawing helper for the native toolbar"
)]
fn label(f: &mut Frame<'_>, x: f32, y: f32, w: f32, s: &str, size: f32, color: u32, bold: bool) {
    let style = Text::new(size, color);
    f.label(
        Point { x, y },
        w,
        s,
        if bold { style.bold() } else { style },
    )
}
fn line(f: &mut Frame<'_>, x: f32, y: f32, a: f32, b: f32, c: u32) {
    f.line(Point { x, y }, Point { x: a, y: b }, 1.45, c)
}
fn draw_header(
    f: &mut Frame<'_>,
    hover: Hit,
    prefs: settings::Preferences,
    motion: &transitions::Motion,
) {
    let palette = prefs.palette();
    style::brand(f, palette.accent);
    let word = Text::new(17., INK).bold();
    f.label(
        Point {
            x: HEADER_TEXT_X,
            y: 18.,
        },
        70.,
        "Witch",
        word,
    );
    let x = HEADER_TEXT_X + f.text_width("Witch", word).round();
    f.label(
        Point { x, y: 18. },
        76.,
        "Notion",
        Text::new(17., palette.accent).bold(),
    );
    let search = motion.hot(Hit::Search, hover);
    f.fill(
        Rect::new(SEARCH.x + 4., SEARCH.y + 4., 32., 32.),
        blend(HOT, palette.tint, search),
        16.,
    );
    icon(
        f,
        Glyph::Search,
        SEARCH.x + 20.,
        SEARCH.y + 20.,
        blend(DARK, palette.accent, search),
    );
    let hot = motion.hot(Hit::New, hover);
    let press = motion.value(Track::Press, 0.);
    let dy = (press * 2. - hot).round();
    let dx = (press * 3.).round();
    let button = Rect::new(NEW.x + dx, NEW.y + dy, NEW.w - 2. * dx, NEW.h);
    style::capsule(
        f,
        button,
        false,
        settings::Palette {
            from: blend(palette.from, palette.to, hot),
            to: blend(palette.to, palette.accent, hot),
            ..palette
        },
    );
    let cy = button.y + button.h * 0.5;
    icon(f, Glyph::Plus, NEW.x + 21., cy, SURFACE);
    label(
        f,
        HEADER_TEXT_X,
        cy - 10.,
        100.,
        "新建页面",
        LABEL,
        SURFACE,
        true,
    );
    if prefs.hide_keys {
        return;
    }
    let key = if cfg!(target_os = "macos") {
        "⌘ N"
    } else {
        "Ctrl N"
    };
    let t = Text::new(12., SURFACE);
    let width = f.text_width(key, t).ceil();
    let x = NEW.x + NEW.w - width - 18.;
    f.fill(
        Rect::new(x - 6., cy - 11., width + 12., 22.),
        palette.accent,
        11.,
    );
    f.label(Point { x, y: cy - 9. }, width + 2., key, t);
}
pub(super) fn trim(f: &Frame<'_>, s: &str, w: f32, size: f32) -> String {
    let style = Text::new(size, DARK).bold();
    if f.text_width(s, style) <= w {
        return s.into();
    }
    let mut out = String::new();
    for c in s.chars().take(80) {
        out.push(c);
        if f.text_width(&out, style) > w - size {
            out.pop();
            break;
        }
    }
    out.push('…');
    out
}
impl Workspace {
    pub(super) fn gutter(&self) -> f32 {
        self.motion
            .value(Track::Rail, if self.collapsed { 1. } else { SIDE })
            .round()
    }
    fn settings_rect(&self) -> Rect {
        Rect::new(SIDE - 94., self.view.height - 49., 82., 36.)
    }
    fn trash_rect(&self) -> Rect {
        Rect::new(12., self.view.height - 49., SIDE - 108., 36.)
    }
    fn long(&self) -> bool {
        self.editor.editor.d.blocks.len() >= 1000
    }
    fn right(&self) -> f32 {
        self.view.width - if self.long() { 332. } else { 148. }
    }
    #[cfg(feature = "markdown")]
    fn md_rect(&self, export: bool) -> Rect {
        Rect::new(
            self.right() - if export { 88. } else { 176. },
            10.,
            82.,
            30.,
        )
    }
    pub(super) fn crumb_rect(&self) -> Rect {
        Rect::new(
            self.gutter() + 48.,
            8.,
            (self.right()
                - self.gutter()
                - 60.
                - if cfg!(feature = "markdown") { 176. } else { 0. })
            .max(32.),
            34.,
        )
    }
    fn save_rect(&self) -> Rect {
        Rect::new(self.view.width - 220., self.view.height - 35., 220., 35.)
    }
    fn list_height(&self) -> f32 {
        (self.view.height - START - 137.).max(0.)
    }
    pub(super) fn clamp_scroll(&mut self) {
        self.scroll = self.scroll.clamp(
            0.,
            (self.rows.len() as f32 * ROW - self.list_height()).max(0.),
        );
    }
    pub(super) fn ensure_visible(&mut self) {
        if let Some(i) = self.rows.iter().position(|v| v.0 == self.tree.active) {
            let y = i as f32 * ROW;
            self.scroll = self.scroll.min(y).max(y + ROW - self.list_height());
            self.clamp_scroll();
        }
    }
    pub(super) fn row_y(&self, i: usize) -> f32 {
        START + i as f32 * ROW - self.scroll
    }
    pub(super) fn row_at(&self, p: Point) -> Option<(usize, Id, usize, bool)> {
        if self.collapsed || p.x >= SIDE || p.y < START || p.y >= START + self.list_height() {
            return None;
        }
        let i = ((p.y - START + self.scroll) / ROW) as usize;
        self.rows.get(i).map(|&(id, d, has)| (i, id, d, has))
    }
    fn row_x(depth: usize) -> f32 {
        16. + depth.min(5) as f32 * 14.
    }
    pub(super) fn unchanged_hover(&self, p: Point) -> bool {
        self.hover != Hit::None && self.hover == self.hit(p)
    }
    fn hit(&self, p: Point) -> Hit {
        if let Some((id, r)) = self.menu.map(|(id, r)| (id, self.motion.menu(r)))
            && r.contains(p)
        {
            let i = ((p.y - r.y - 6.) / 30.).floor();
            if i >= 0. && (i as usize) < ACTIONS.len() {
                return Hit::Action(id, ACTIONS[i as usize].0);
            }
            return Hit::Menu;
        }
        if p.x < self.gutter() && self.collapsed && self.gutter() > 1. {
            return Hit::Panel;
        }
        if p.x < self.gutter() && !self.collapsed {
            let p = Point {
                x: p.x + SIDE - self.gutter(),
                y: p.y,
            };
            if SEARCH.contains(p) {
                return Hit::Search;
            }
            if p.y >= self.view.height - 130. && p.y < self.view.height - 59. {
                return if p.y < self.view.height - 95. {
                    Hit::Image
                } else {
                    Hit::Backup
                };
            }
            if NEW.contains(p) {
                return Hit::New;
            }
            if self.settings_rect().contains(p) {
                return Hit::Settings;
            }
            if self.trash_rect().contains(p) {
                return Hit::Trash;
            }
            if let Some((_, id, d, has)) = self.row_at(p) {
                if self.trash {
                    return Hit::Action(id, Action::Restore);
                }
                if p.x > SIDE - 40. {
                    return Hit::More(id);
                }
                if p.x > SIDE - 64. {
                    return Hit::Action(id, Action::Child);
                }
                if has && p.x < Self::row_x(d) + 20. {
                    return Hit::Action(id, Action::Fold);
                }
                return Hit::Row(id);
            }
            return Hit::Panel;
        }
        if p.y < 50. {
            if p.x < self.gutter() + 47. {
                return Hit::Toggle;
            }
            #[cfg(feature = "markdown")]
            for export in [false, true] {
                if self.md_rect(export).contains(p) {
                    return Hit::Markdown(export);
                }
            }
            if self.crumb_rect().contains(p) {
                return if self.editor.editor.parents.is_empty() {
                    Hit::Title
                } else {
                    Hit::Back
                };
            }
            if self.long() {
                for (i, (x, w, _)) in crate::ui::nav(self.view.width).into_iter().enumerate() {
                    if p.x >= x && p.x < x + w {
                        return Hit::Nav(i);
                    }
                }
            } else {
                let x = p.x - self.right();
                if x >= 0. {
                    return if x < 48. {
                        Hit::Nav(0)
                    } else if x < 96. {
                        Hit::Nav(1)
                    } else {
                        Hit::More(self.tree.active)
                    };
                }
            }
            return Hit::Panel;
        }
        if self.save_rect().contains(p) {
            return Hit::Save;
        }
        Hit::None
    }
    fn destination(&self, id: Id, p: Point) -> Option<DropAt> {
        if p.x < 0. || p.x >= SIDE || p.y < START || p.y > START + self.list_height() {
            return None;
        }
        let Some((i, target, _, _)) = self.row_at(p) else {
            return Some(DropAt {
                parent: 0,
                before: None,
                target: 0,
                edge: 1,
            });
        };
        if self.tree.under(target, id) {
            return None;
        }
        let y = p.y - self.row_y(i);
        let parent = self.tree.page(target).parent;
        Some(if y < 8. {
            DropAt {
                parent,
                before: Some(target),
                target,
                edge: -1,
            }
        } else if y > ROW - 8. {
            let next = self
                .tree
                .pages
                .iter()
                .skip_while(|a| a.id != target)
                .skip(1)
                .find(|a| a.parent == parent && !a.deleted);
            DropAt {
                parent,
                before: next.map(|p| p.id),
                target,
                edge: 1,
            }
        } else {
            DropAt {
                parent: target,
                before: None,
                target,
                edge: 0,
            }
        })
    }
    fn nav(&mut self, i: usize) {
        let e = &mut self.editor.editor;
        match i {
            0 | 1 => e.key(10 + i as i32, false),
            2..=5 => crate::wn_jump(e, [1, 1000, 5000, usize::MAX][i - 2]),
            _ => (),
        }
    }
    fn trash_view(&mut self) {
        self.trash = !self.trash;
        self.scroll = 0.;
        self.refresh();
        if !self.trash {
            self.ensure_visible()
        }
    }
    pub(super) fn pointer(&mut self, event: Event<'_>, phase: Pointer, p: Point) -> bool {
        let hit = self.hit(p);
        self.hover = hit;
        if matches!(phase, Pointer::Cancel | Pointer::Leave) {
            self.hover = Hit::None;
            if phase == Pointer::Cancel {
                self.pressed = None;
                self.dragging = None;
                self.body_drag = false
            }
            return false;
        }
        if self.body_drag && matches!(phase, Pointer::Drag | Pointer::Up) {
            if phase == Pointer::Up {
                self.body_drag = false
            }
            return false;
        }
        if let Some((id, from)) = self.pressed {
            if phase == Pointer::Drag {
                if (p.x - from.x).abs() + (p.y - from.y).abs() > 5. {
                    self.dragging = self.destination(id, p)
                }
                return true;
            }
            if phase == Pointer::Up {
                self.pressed = None;
                if let Some(drop) = self.dragging.take() {
                    if self.tree.move_to(id, drop.parent, drop.before) {
                        self.refresh();
                        self.remember();
                    }
                } else if hit == Hit::Row(id) {
                    self.activate(id);
                }
                return true;
            }
        }
        if phase == Pointer::Down
            && self.menu.take().is_some()
            && !matches!(hit, Hit::Action(_, _) | Hit::More(_))
        {
            return true;
        }
        let r = self.title_rect();
        if self.rename.is_some() {
            if phase == Pointer::Down && !r.contains(p) {
                self.end_title(false)
            } else if matches!(phase, Pointer::Down | Pointer::Up | Pointer::Drag) {
                let edit = self.rename.as_mut().unwrap().2.handle(event, r);
                self.on_title(edit);
                return true;
            }
        }
        if phase != Pointer::Down {
            return hit != Hit::None;
        }
        if !matches!(hit, Hit::None) {
            self.editor.editor.finish();
            self.editor.editor.menu = false;
            self.editor.editor.editing_url = None;
        }
        match hit {
            Hit::Search => self.open_panel(Mode::Global),
            Hit::Image => self.pick(),
            #[cfg(feature = "markdown")]
            Hit::Markdown(export) => self.begin_markdown(export),
            Hit::Settings => self.open_settings(),
            Hit::Backup => self.open_panel(Mode::Backups),
            Hit::New => self.add(0, None),
            Hit::Trash => self.trash_view(),
            Hit::Row(id) => self.pressed = Some((id, p)),
            Hit::More(id) => {
                let h = 12. + ACTIONS.len() as f32 * 30.;
                self.menu = Some((
                    id,
                    Rect::new(
                        (p.x - 12.).min(self.view.width - 190.),
                        (p.y + 8.).min(self.view.height - h - 10.),
                        178.,
                        h,
                    ),
                ))
            }
            Hit::Action(id, a) => self.action(id, a),
            Hit::Toggle => {
                self.collapsed = !self.collapsed;
                self.editor.editor.gutter = self.gutter();
                self.revision += 1;
            }
            Hit::Title => self.rename(self.tree.active),
            Hit::Back => self.editor.editor.leave_cell(),
            Hit::Nav(i) => self.nav(i),
            Hit::Save => {
                self.flush();
                #[cfg(feature = "mdsync")]
                {
                    if let Some(result) = self.sync_ui.result.take() {
                        self.notice(result);
                        return true;
                    }
                    self.sync_ui.open = true;
                    self.check_sync();
                }
            }
            Hit::None => {
                self.body_drag = true;
                return false;
            }
            _ => (),
        }
        true
    }
    fn draw_sidebar(&self, f: &mut Frame<'_>) {
        draw_header(f, self.hover, self.prefs, &self.motion);
        label(
            f,
            20.,
            119.,
            132.,
            if self.trash {
                "回收站"
            } else {
                "我的页面"
            },
            12.,
            MUTED,
            true,
        );
        if self.trash && self.rows.is_empty() {
            label(f, 20., 165., 190., "暂无已删除的页面", 13., MUTED, false)
        }
        f.clipped(Rect::new(2., START, SIDE - 4., self.list_height()), |f| {
            let moving = self.motion.selection();
            if let Some(pos) = moving {
                let y = START + (pos * ROW - self.scroll).round();
                f.fill(
                    Rect::new(12., y + 1., SIDE - 24., ROW - 2.),
                    self.prefs.palette().tint,
                    ROW_RADIUS,
                );
            }
            for (i, &(id, depth, has)) in self
                .rows
                .iter()
                .enumerate()
                .skip((self.scroll / ROW) as usize)
            {
                let y = self.row_y(i);
                if y >= START + self.list_height() {
                    break;
                }
                let x = Self::row_x(depth);
                let p = self.tree.page(id);
                let selected = id == self.tree.active;
                let hot = matches!(self.hover,Hit::Row(a)|Hit::More(a)|Hit::Action(a,_) if a==id)
                    || self.menu.is_some_and(|m| m.0 == id);
                let chosen = self.dragging.is_some_and(|d| d.target == id && d.edge == 0);
                let color = if selected { self.prefs.accent() } else { DARK };
                let strength = if self.menu.is_some_and(|m| m.0 == id) {
                    1.
                } else {
                    self.motion.hot(Hit::Row(id), self.hover)
                };
                if chosen || (moving.is_none() && (strength > 0. || selected)) {
                    f.fill(
                        Rect::new(12., y + 1., SIDE - 24., ROW - 2.),
                        if chosen {
                            0xcde9b3
                        } else if selected {
                            self.prefs.palette().tint
                        } else {
                            blend(self.prefs.palette().sidebar, HOT, strength)
                        },
                        ROW_RADIUS,
                    );
                }
                if has {
                    if p.folded {
                        line(f, x + 6., y + 14., x + 10., y + 18., MUTED);
                        line(f, x + 10., y + 18., x + 6., y + 22., MUTED);
                    } else {
                        line(f, x + 4., y + 16., x + 8., y + 20., MUTED);
                        line(f, x + 8., y + 20., x + 12., y + 16., MUTED);
                    }
                }
                if p.icon.is_empty() {
                    icon(
                        f,
                        Glyph::Page,
                        x + 27.,
                        y + 17.5,
                        if selected { self.prefs.accent() } else { ICON },
                    );
                } else {
                    label(f, x + 17., y + 6., 24., &p.icon, 17., color, false)
                }
                let buttons = hot || selected || self.trash;
                let width = SIDE - x - if buttons { 109. } else { 64. };
                label(
                    f,
                    x + 41.,
                    y + 8.,
                    width + 4.,
                    &trim(f, p.title(), width, 14.),
                    14.,
                    color,
                    selected,
                );
                if self.trash {
                    label(
                        f,
                        SIDE - 56.,
                        y + 9.,
                        43.,
                        "恢复",
                        13.,
                        self.prefs.accent(),
                        true,
                    )
                } else if buttons {
                    for (a, kind) in [
                        (SIDE - 52., Hit::Action(id, Action::Child)),
                        (SIDE - 27., Hit::More(id)),
                    ] {
                        if self.hover == kind {
                            f.fill(Rect::new(a - 11., y + 6., 22., 23.), 0xffffff, 5.)
                        }
                    }
                    icon(f, Glyph::Plus, SIDE - 52., y + 17.5, color);
                    icon(f, Glyph::Menu, SIDE - 27., y + 17.5, color);
                }
                if let Some(d) = self.dragging
                    && d.target == id
                    && d.edge != 0
                {
                    f.fill(
                        Rect::new(
                            x + 2.,
                            if d.edge < 0 { y } else { y + ROW - 2. },
                            SIDE - x - 16.,
                            2.,
                        ),
                        self.prefs.accent(),
                        1.,
                    )
                }
            }
            if self.dragging.is_some_and(|d| d.target == 0) {
                f.fill(
                    Rect::new(16., self.row_y(self.rows.len()), SIDE - 32., 2.),
                    self.prefs.accent(),
                    1.,
                );
            }
        });
        let total = self.rows.len() as f32 * ROW;
        let area = self.list_height();
        if total > area {
            let thumb = (area * area / total).max(18.);
            f.fill(
                Rect::new(
                    SIDE - 6.,
                    START + self.scroll * (area - thumb) / (total - area),
                    3.,
                    thumb,
                ),
                0xa0af9e,
                1.5,
            );
        }
    }
    fn draw_trash(&self, f: &mut Frame<'_>) {
        let h = self.view.height;
        f.fill(Rect::new(PAD, h - 136., SIDE - 2. * PAD, 1.), EDGE, 0.);
        for (offset, kind, glyph, name) in [
            (130., Hit::Image, Glyph::Image, "插入图片"),
            (95., Hit::Backup, Glyph::Archive, "备份与恢复"),
            (
                49.,
                Hit::Trash,
                if self.trash {
                    Glyph::Back
                } else {
                    Glyph::Trash
                },
                if self.trash {
                    "返回页面"
                } else {
                    "回收站"
                },
            ),
        ] {
            let yy = h - offset;
            let hot = self.motion.hot(kind, self.hover);
            let active = kind == Hit::Trash && self.trash;
            if hot > 0. || active {
                f.fill(
                    if kind == Hit::Trash {
                        self.trash_rect()
                    } else {
                        Rect::new(12., yy + 1., SIDE - 24., 33.)
                    },
                    if active {
                        self.prefs.palette().tint
                    } else {
                        blend(self.prefs.palette().sidebar, HOT, hot)
                    },
                    ROW_RADIUS,
                );
            }
            icon(
                f,
                glyph,
                35.,
                yy + 17.5,
                if active { self.prefs.accent() } else { ICON },
            );
            label(
                f,
                HEADER_TEXT_X,
                yy + 8.,
                109.,
                name,
                LABEL,
                if active { self.prefs.accent() } else { DARK },
                false,
            );
            if kind == Hit::Image && !self.prefs.hide_keys {
                keycap(
                    f,
                    SIDE - 28.,
                    yy + 18.,
                    if cfg!(target_os = "macos") {
                        "⇧ ⌘ I"
                    } else {
                        "Ctrl ⇧ I"
                    },
                    hot > 0.5,
                );
            }
        }
        f.fill(Rect::new(PAD, h - 55., SIDE - 2. * PAD, 1.), EDGE, 0.);
        let count = self.tree.pages.iter().filter(|p| p.deleted).count();
        if count > 0 && !self.trash {
            label(f, 107., h - 40., 35., &count.to_string(), 12., MUTED, false);
        }
        let r = self.settings_rect();
        let hot = self.motion.hot(Hit::Settings, self.hover);
        if hot > 0. {
            f.fill(r, blend(self.prefs.palette().sidebar, HOT, hot), ROW_RADIUS);
        }
        icon(f, Glyph::Settings, r.x + 18., r.y + 18., ICON);
        #[cfg(feature = "mdsync")]
        if self.updates.badge() {
            f.fill(
                Rect::new(r.x + 24., r.y + 6., 7., 7.),
                self.prefs.accent(),
                3.5,
            );
        }
        label(f, r.x + 36., r.y + 8., 44., "设置", LABEL, DARK, false);
    }
    fn draw_top(&self, f: &mut Frame<'_>) {
        let w = self.view.width;
        let x = self.gutter() + 16.;
        f.fill(
            Rect::new(self.gutter(), 0., w - self.gutter(), 49.),
            0xffffff,
            0.,
        );
        let hot = self.motion.hot(Hit::Toggle, self.hover);
        if hot > 0. {
            f.fill(
                Rect::new(x - 8., 8., 34., 34.),
                blend(0xffffff, HOT, hot),
                ROW_RADIUS,
            )
        }
        icon(f, Glyph::Sidebar, x + 8., 25., ICON);
        f.fill(Rect::new(x + 29., 17., 1., 16.), EDGE, 0.);
        let r = self.crumb_rect();
        {
            if self.hover == Hit::Title || self.hover == Hit::Back {
                f.fill(Rect::new(r.x + 4., r.y, r.w - 4., r.h), BG, ROW_RADIUS)
            }
            let mut name = String::new();
            if let Some(parent) = self.editor.editor.parents.last() {
                name = format!("‹  返回    /    {}", parent.label);
            } else {
                let mut path = Vec::new();
                let mut id = self.tree.active;
                while id != 0 {
                    let p = self.tree.page(id);
                    path.push(p.title());
                    id = p.parent
                }
                for title in path.iter().rev() {
                    if !name.is_empty() {
                        name.push_str("    /    ")
                    }
                    name.push_str(title)
                }
                if f.text_width(&name, Text::new(14., DARK)) > r.w - 20. {
                    name = format!("…   /   {}", path[0]);
                }
            }
            label(
                f,
                r.x + 13.,
                15.,
                r.w - 14.,
                &trim(f, &name, r.w - 20., 14.),
                14.,
                DARK,
                false,
            );
        }
        #[cfg(feature = "markdown")]
        for export in [false, true] {
            let b = self.md_rect(export);
            let hot = self.motion.hot(Hit::Markdown(export), self.hover);
            let palette = self.prefs.palette();
            f.fill(b, blend(palette.sidebar, palette.tint, hot), 12.);
            let title = if export {
                "导出副本"
            } else if cfg!(feature = "mdsync") {
                "导入 MD"
            } else {
                "打开 MD"
            };
            let t = Text::new(13., palette.accent);
            f.label(
                Point {
                    x: b.x + ((b.w - f.text_width(title, t)) * 0.5).round(),
                    y: 15.,
                },
                b.w,
                title,
                t,
            );
        }
        let nav = crate::ui::nav(w);
        for (i, (a, ww, title)) in
            nav.iter()
                .copied()
                .enumerate()
                .take(if self.long() { 6 } else { 2 })
        {
            let a = if self.long() {
                a
            } else {
                self.right() + 48. * i as f32
            };
            let hot = self.motion.hot(Hit::Nav(i), self.hover);
            if i < 2 {
                if hot > 0. {
                    f.fill(
                        Rect::new(a + (ww - 32.) / 2., 9., 32., 32.),
                        blend(0xffffff, HOT, hot),
                        ROW_RADIUS,
                    );
                }
                icon(
                    f,
                    if i == 0 { Glyph::Undo } else { Glyph::Redo },
                    a + ww * 0.5,
                    25.,
                    blend(ICON, self.prefs.accent(), hot),
                );
            } else {
                if i == 2 {
                    f.fill(Rect::new(a - 10., 17., 1., 16.), EDGE, 0.);
                }
                let color = blend(MUTED, self.prefs.accent(), hot);
                f.fill(
                    Rect::new(a + 2., 11., ww - 4., 28.),
                    blend(BG, self.prefs.palette().tint, hot),
                    7.,
                );
                let t = Text::new(12., color);
                f.label(
                    Point {
                        x: (a + (ww - f.text_width(title, t)) * 0.5).round(),
                        y: 16.,
                    },
                    ww,
                    title,
                    t,
                )
            }
        }
        if !self.long() {
            if self.hover == Hit::More(self.tree.active) {
                f.fill(Rect::new(w - 45., 8., 34., 34.), HOT, ROW_RADIUS)
            }
            icon(f, Glyph::Menu, w - 28., 25., ICON)
        }
    }
    pub(super) fn draw_workspace(&self, f: &mut Frame<'_>) {
        let h = self.view.height;
        let w = self.view.width;
        let g = self.gutter();
        let rev = self.revision;
        if g > 1. {
            let key = stamp((
                1,
                g.to_bits(),
                self.motion.hover_key(self.hover),
                self.motion.value(Track::Press, 0.).to_bits(),
                self.motion.selection().map(f32::to_bits),
                rev,
                self.hover,
                self.scroll.to_bits(),
                self.dragging,
                self.menu.map(|m| m.0),
            ));
            f.fill(Rect::new(0., 0., g, h), self.prefs.palette().sidebar, 0.);

            let end = (START + (self.rows.len().max(1) as f32) * ROW + 4.).min(h - 137.);
            let slide = witchui::graphics::Transform::translate(g - SIDE, 0.);
            let _ = f.plane(Rect::new(0., 0., g - 1., end), key, |f| {
                if g == SIDE {
                    self.draw_sidebar(f);
                    Ok(())
                } else {
                    f.transformed(slide, |f| self.draw_sidebar(f))
                }
            });
            let _ = f.plane(
                Rect::new(0., h - 137., g - 1., 137.),
                stamp((
                    6,
                    rev,
                    self.hover,
                    self.motion.hover_key(self.hover),
                    g.to_bits(),
                )),
                |f| {
                    if g == SIDE {
                        self.draw_trash(f);
                        Ok(())
                    } else {
                        f.transformed(slide, |f| self.draw_trash(f))
                    }
                },
            );
        }
        let key = stamp((
            2,
            rev,
            self.hover,
            g.to_bits(),
            self.motion.hover_key(self.hover),
            self.long(),
            self.editor.editor.parents.last().map(|p| &p.label),
        ));
        let _ = f.plane(Rect::new(g, 0., w - g, 49.), key, |f| {
            self.draw_top(f);
            Ok(())
        });
        f.fill(Rect::new(g, 49., w - g, 1.), EDGE, 0.);
        let d = &self.editor.editor.d;
        f.fill(Rect::new(g, h - 35., w - g, 35.), SOFT, 0.);
        let _ = f.plane(
            Rect::new(g + 18., h - 32., 230., 30.),
            stamp((9, d.pos.b, d.blocks.len(), self.prefs.hide_count)),
            |f| {
                if self.prefs.hide_count {
                    return Ok(());
                }
                label(
                    f,
                    g + 20.,
                    h - 26.,
                    225.,
                    &format!("第 {} 块   /   共 {} 块", d.pos.b + 1, d.blocks.len()),
                    12.,
                    MUTED,
                    false,
                );
                Ok(())
            },
        );
        let error = self.db.error.as_deref();
        let pending = self.db.pending();
        #[cfg(feature = "mdsync")]
        let status = self.sync_label();
        #[cfg(not(feature = "mdsync"))]
        let status = (
            if cfg!(feature = "markdown") {
                "本机副本已保存"
            } else {
                "已保存到本机"
            },
            false,
        );
        let _ = f.plane(
            self.save_rect(),
            stamp((3, error, pending, self.prefs.color, status)),
            |f| {
                let (message, color) = if error.is_some() {
                    ("保存失败 · 点击重试", DANGER)
                } else if pending {
                    ("等待保存", 0x9b7429)
                } else {
                    (status.0, if status.1 { DANGER } else { MUTED })
                };
                let x = w - f.text_width(message, Text::new(12., color)) - 22.;
                if !pending && error.is_none() && !status.1 {
                    icon(f, Glyph::Check, x - 14., h - 17., self.prefs.accent());
                } else {
                    f.fill(Rect::new(x - 13., h - 20., 6., 6.), color, 3.)
                }
                label(f, x, h - 26., w - x, message, 12., color, false);
                Ok(())
            },
        );
        if let Some(error) = error {
            let r = Rect::new(g + 10., h - 79., w - g - 20., 40.);
            let _ = f.plane(r, stamp((4, error)), |f| {
                f.fill(r, 0xffeeea, 6.);
                label(
                    f,
                    r.x + 10.,
                    r.y + 10.,
                    r.w - 20.,
                    &trim(
                        f,
                        &format!("未保存，草稿已保留。请点击右下角重试。{error}"),
                        r.w - 30.,
                        13.,
                    ),
                    13.,
                    0x983c31,
                    false,
                );
                Ok(())
            });
        }
        if let Some((id, r)) = self.menu {
            let r = self.motion.menu(r);
            let _ = f.plane(r, stamp((5, id, self.hover, rev)), |f| {
                style::card(f, r);
                for (i, &(action, title)) in ACTIONS.iter().enumerate() {
                    let y = r.y + 6. + 30. * i as f32;
                    if self.hover == Hit::Action(id, action) {
                        f.fill(
                            Rect::new(r.x + 6., y, r.w - 12., 30.),
                            if action == Action::Delete {
                                style::ALERT
                            } else {
                                BG
                            },
                            7.,
                        )
                    }
                    let color = if action == Action::Delete {
                        DANGER
                    } else if action == Action::Out && self.tree.page(id).parent == 0 {
                        0xa7b0a7
                    } else {
                        DARK
                    };
                    let x = r.x + 21.;
                    let mid = y + 15.;
                    let glyph = match action {
                        Action::Child => Glyph::Plus,
                        Action::Copy => Glyph::Copy,
                        Action::Up => Glyph::Up,
                        Action::Down => Glyph::Down,
                        Action::Delete => Glyph::Trash,
                        Action::Rename => Glyph::Pen,
                        _ => Glyph::Back,
                    };
                    icon(f, glyph, x, mid, if color == DARK { ICON } else { color });
                    label(f, r.x + 42., y + 5., 126., title, 14., color, false);
                }
                Ok(())
            });
        }
    }
    pub(super) fn access_tree(&self, v: Viewport) -> Option<ax::TreeUpdate> {
        let mut tree = self.editor.accessibility(v)?;
        if !self.long() {
            tree.nodes.retain(|(id, _)| !(12..=15).contains(&id.0));
            let children = tree.nodes[0]
                .1
                .children()
                .iter()
                .copied()
                .filter(|id| !(12..=15).contains(&id.0))
                .collect::<Vec<_>>();
            tree.nodes[0].1.set_children(children);
            for (i, (id, node)) in tree
                .nodes
                .iter_mut()
                .filter(|(id, _)| matches!(id.0, 10 | 11))
                .enumerate()
            {
                let _ = id;
                node.set_bounds(accessibility::bounds(
                    Rect::new(self.right() + 48. * i as f32, 8., 46., 34.),
                    v.scale,
                ))
            }
        }
        let mut add = |id: u64, name: &str, r: Rect| {
            let mut n = ax::Node::new(ax::Role::Button);
            n.set_label(name);
            n.add_action(ax::Action::Click);
            n.set_bounds(accessibility::bounds(r, v.scale));
            tree.nodes[0].1.push_child(ax::NodeId(id));
            tree.nodes.push((ax::NodeId(id), n))
        };
        #[cfg(feature = "markdown")]
        {
            add(29, "打开 Markdown 副本", self.md_rect(false));
            add(30, "导出 Markdown 副本", self.md_rect(true));
        }
        add(21, "切换侧边栏", Rect::new(self.gutter(), 0., 46., 50.));
        if !self.collapsed {
            add(28, "设置", self.settings_rect());
            add(27, "全局搜索", SEARCH);
            add(22, "新建页面", NEW);
            add(
                23,
                if self.trash {
                    "返回页面"
                } else {
                    "回收站"
                },
                self.trash_rect(),
            );
            for (i, &(id, _, _)) in self.rows.iter().enumerate() {
                let y = self.row_y(i);
                if y >= START && y < START + self.list_height() {
                    let name = self.tree.page(id).title();
                    add(
                        1 << 60 | id as u64,
                        &if self.trash {
                            format!("恢复 {name}")
                        } else {
                            name.into()
                        },
                        Rect::new(10., y, SIDE - 20., ROW),
                    )
                }
            }
        }
        if let Some((_, _, input)) = &self.rename {
            let mut field = ax::Node::new(ax::Role::TextInput);
            field.set_label("页面标题");
            let b = accessibility::bounds(self.title_rect(), v.scale);
            field.set_bounds(b);
            let run = accessibility::text_run(&mut field, ax::NodeId(26), input.text_state(), b);
            tree.focus = ax::NodeId(25);
            tree.nodes[0].1.push_child(tree.focus);
            tree.nodes.push((tree.focus, field));
            tree.nodes.push((ax::NodeId(26), run));
        } else {
            add(
                24,
                self.tree.page(self.tree.active).title(),
                self.title_rect(),
            )
        }
        Some(tree)
    }
    pub(super) fn access_action(&mut self, r: &ax::ActionRequest) -> Option<Update> {
        if r.action != ax::Action::Click || r.target_tree != ax::TreeId::ROOT {
            return None;
        }
        match r.target_node.0 {
            21 => {
                self.collapsed = !self.collapsed;
                self.editor.editor.gutter = self.gutter();
                self.revision += 1;
            }
            22 => self.add(0, None),
            23 => self.trash_view(),
            24 => self.rename(self.tree.active),
            27 => self.open_panel(Mode::Global),
            28 => self.open_settings(),
            #[cfg(feature = "markdown")]
            n @ (29 | 30) => self.begin_markdown(n == 30),
            n if n >= 1 << 60 => {
                let id = (n ^ (1 << 60)) as Id;
                if self.rows.iter().any(|a| a.0 == id) {
                    if self.trash {
                        self.action(id, Action::Restore)
                    } else {
                        self.activate(id);
                    }
                }
            }
            _ => return None,
        }
        Some(Update::Redraw)
    }
}
