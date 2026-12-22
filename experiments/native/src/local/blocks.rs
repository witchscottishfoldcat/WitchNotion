// Pointer gestures live in one mutually exclusive state. Coordinates are logical
// window points, shared with the block layout and its hit tests.
use super::*;
use crate::model::Kind;
use std::ops::Range;
use witchui::widgets::copy_text;

#[derive(Clone, Copy, Default)]
enum State {
    #[default]
    Rest,
    Pressed {
        at: Point,
    },
    Moving,
    Item {
        from: Point,
        drag: bool,
    },
    Selecting {
        anchor: usize,
    },
    Menu(Menu),
}
#[derive(Clone, Copy)]
struct Menu {
    bounds: Rect,
    kind: List,
    index: usize,
}
#[derive(Clone, Copy, PartialEq)]
enum List {
    Item,
    Actions,
    Turn,
    Color,
}
#[derive(Clone, Copy)]
enum Target {
    Insert(usize, u8, Rect),
    Column(usize, bool, Rect),
    Page(Id, Rect),
}
#[derive(Default)]
pub(super) struct Interaction {
    state: State,
    pub(super) query: Input,
    mouse: Option<Point>,
    speed: f32,
    text_drag: bool,
}
const WIDTH: f32 = 226.;
const STEP: f32 = 32.;
use super::style::{DANGER, EDGE, Glyph, ICON, INK, MUTED, icon, text};
const ITEMS: &[&str] = &[
    "下方插入同级项",
    "复制当前项",
    "向上移动",
    "向下移动",
    "增加缩进",
    "减少缩进",
    "删除当前项",
    "整组操作",
];
const ACTIONS: &[&str] = &[
    "转换为",
    "颜色",
    "在下方插入",
    "创建副本",
    "复制块链接",
    "移动到页面",
    "向上移动",
    "向下移动",
    "删除",
];
const TYPES: &[(Kind, &str)] = &[
    (Kind::P, "正文"),
    (Kind::H1, "标题 1"),
    (Kind::H2, "标题 2"),
    (Kind::Heading(3), "标题 3"),
    (Kind::Tasks, "待办清单"),
    (Kind::Bullets, "项目列表"),
    (Kind::Numbers, "有序列表"),
    (Kind::Quote, "引用"),
    (Kind::Code, "代码块"),
    (Kind::Fold, "折叠列表"),
];
const COLORS: &[(u32, &str)] = &[
    (0, "默认文字"),
    (0x677285, "灰色"),
    (0x0b57d0, "蓝色"),
    (0x188050, "绿色"),
    (0xa25c05, "橙色"),
    (0xb3261e, "红色"),
    (0x7239b5, "紫色"),
];
impl List {
    fn len(self) -> usize {
        match self {
            List::Item => ITEMS.len(),
            List::Actions => ACTIONS.len(),
            List::Color => COLORS.len(),
            List::Turn => TYPES.len(),
        }
    }
}
impl Menu {
    fn locate(p: Point, v: Viewport, kind: List) -> Self {
        let h = kind.len() as f32 * STEP + 50.;
        let bounds = Rect::new(
            p.x.clamp(6., v.width - WIDTH - 8.),
            (p.y + 10.).clamp(53., v.height - h - 38.),
            WIDTH,
            h,
        );
        Self {
            bounds,
            kind,
            index: 0,
        }
    }
    fn hit(self, p: Point) -> Option<usize> {
        let n = ((p.y - self.bounds.y - 39.) / STEP).floor();
        (self.bounds.contains(p) && n >= 0. && n < self.kind.len() as f32).then_some(n as usize)
    }
}
impl Interaction {
    pub fn cancel(&mut self) {
        self.query = Input::default();
        self.state = State::Rest;
        self.speed = 0.;
        self.text_drag = false;
        self.mouse = None;
    }
    #[cfg(feature = "mdsync")]
    pub(super) fn idle(&self) -> bool {
        matches!(self.state, State::Rest)
    }
    pub fn scrolling(&self) -> bool {
        self.speed != 0.
    }
    fn matches(&self, kind: List) -> Vec<usize> {
        let q = self.query.value().trim().to_lowercase();
        (0..kind.len())
            .filter(|&i| {
                if q.is_empty() {
                    return true;
                }
                let name = match kind {
                    List::Item => ITEMS[i],
                    List::Actions => ACTIONS[i],
                    List::Turn => TYPES[i].1,
                    List::Color => COLORS[i].1,
                };
                let alias = match kind {
                    List::Item => [
                        "add",
                        "duplicate",
                        "up",
                        "down",
                        "indent",
                        "outdent",
                        "delete",
                        "group",
                    ][i],
                    List::Actions => [
                        "turn",
                        "color",
                        "add",
                        "duplicate 复制",
                        "link",
                        "move",
                        "up",
                        "down",
                        "delete",
                    ][i],
                    List::Turn => [
                        "text", "h1", "h2", "h3", "todo", "bullet", "number", "quote", "code",
                        "toggle",
                    ][i],
                    List::Color => [
                        "default", "gray", "blue", "green", "orange", "red", "purple",
                    ][i],
                };
                name.contains(&q) || alias.contains(&q)
            })
            .collect()
    }
    fn query_rect(m: Menu) -> Rect {
        Rect::new(m.bounds.x + 6., m.bounds.y + 3., m.bounds.w - 12., 30.)
    }
    pub fn prepare_menu(&mut self, f: &Frame<'_>, offset: f32) {
        if let State::Menu(mut m) = self.state {
            m.bounds.y += offset;
            self.query
                .prepare(f, Self::query_rect(m), true, style::theme())
        }
    }
    pub fn filter_menu(&mut self, edit: Ime<'_>) {
        self.query.ime(edit);
        self.refilter()
    }
    fn refilter(&mut self) {
        if let State::Menu(mut m) = self.state {
            m.index = 0;
            m.bounds.h = self.matches(m.kind).len().max(1) as f32 * STEP + 50.;
            self.state = State::Menu(m);
        }
    }
    pub fn menu(&self) -> bool {
        matches!(self.state, State::Menu(_))
    }
}
impl Workspace {
    pub(super) fn body(&self) -> (f32, f32) {
        let col = (self.view.width - self.gutter() - 112.).clamp(200., self.prefs.max_width());
        let left = ((self.view.width + self.gutter() - col) / 2.).round();
        (left, left + col)
    }
    fn block_rect(&self, i: usize) -> Rect {
        let d = &self.editor.editor.d;
        let (base, right) = self.body();
        let left = base + (d.blocks.level(i) as f32 * 24.).min((right - base - 195.).max(0.));
        Rect::new(
            left,
            84. + d.inset + d.heights.y(i) - d.scroll,
            right - left,
            d.heights.y(i + 1) - d.heights.y(i),
        )
    }
    fn hit_block(&self, p: Point) -> Option<(usize, Rect)> {
        let d = &self.editor.editor.d;
        if p.y < 50.
            || p.y >= self.view.height - 35.
            || p.x < self.gutter()
            || p.x >= self.view.width - 13.
        {
            return None;
        }
        let i = d.heights.at(p.y + d.scroll - d.inset - 84.);
        if i >= d.blocks.len() {
            return None;
        }
        let r = self.block_rect(i);
        (p.y >= r.y && p.y < r.y + r.h).then_some((i, r))
    }
    fn selected(&self) -> Range<usize> {
        self.editor.editor.group()
    }
    fn list_line(&self, p: Point) -> Option<(usize, usize, Rect)> {
        let (i, _) = self.hit_block(p)?;
        let e = &self.editor.editor;
        let b = &e.d.blocks[i];
        if !b.list()
            || (b.cells.len() < 2 && !matches!(self.interaction.state, State::Item { .. }))
            || e.boxes.is_some()
        {
            return None;
        }
        let l = e
            .flow
            .lines
            .iter()
            .find(|l| l.block == i && p.y >= l.area.y && p.y < l.area.y + l.area.h + 6.)?;
        if l.cell >= b.count() {
            return None;
        }
        let gutter = b.marker_width(l.cell);
        Some((
            i,
            l.cell,
            Rect::new(l.area.x - gutter, l.area.y, l.area.w + gutter, l.area.h),
        ))
    }
    fn item_target(&self, p: Point) -> Option<(usize, usize, u8, Rect)> {
        let (i, c, r) = self.list_line(p)?;
        let d = &self.editor.editor.d;
        let b = &d.blocks[i];
        if d.pos.b == i && (d.pos.c..b.item_end(d.pos.c)).contains(&c) {
            return None;
        }
        let ratio = (p.y - r.y) / r.h;
        let nested = (0.3..0.8).contains(&ratio) && p.x > r.x + 40. && b.cells[c].depth < 8;
        let slot = if nested {
            c + 1
        } else if ratio < 0.5 {
            c
        } else {
            b.item_end(c)
        };
        let y = self
            .editor
            .editor
            .flow
            .lines
            .iter()
            .find(|l| l.block == i && l.cell == slot)
            .map_or_else(
                || self.block_rect(i).y + self.block_rect(i).h - 12.,
                |l| l.area.y - 3.,
            );
        let x = r.x + if nested { 22. } else { 0. };
        Some((
            i,
            slot,
            b.cells[c].depth + u8::from(nested),
            Rect::new(x, y, r.x + r.w - x, 3.),
        ))
    }
    fn target(&self, p: Point) -> Option<Target> {
        let e = &self.editor.editor;
        let src = self.selected();
        if p.x < self.gutter() {
            if self.trash || !e.parents.is_empty() || p.x < 0. {
                return None;
            }
            let (i, id, _, _) = self.row_at(p)?;
            return (id != self.tree.active)
                .then(|| Target::Page(id, Rect::new(10., self.row_y(i), SIDE - 20., 33.)));
        }
        let d = &e.d;
        let (base, right) = self.body();
        let Some((i, r)) = self.hit_block(p) else {
            if p.x < self.gutter()
                || p.x >= self.view.width
                || p.y < 44.
                || p.y > self.view.height - 28.
            {
                return None;
            }
            let y = 84. + d.inset - d.scroll;
            if p.y < y {
                return Some(Target::Insert(
                    0,
                    0,
                    Rect::new(base, y - 2., right - base, 3.),
                ));
            }
            let bottom = y + d.heights.y(d.blocks.len());
            return (p.y >= bottom).then(|| {
                Target::Insert(
                    d.blocks.len(),
                    0,
                    Rect::new(base, bottom - 2., right - base, 3.),
                )
            });
        };
        if src.contains(&i) {
            return None;
        }
        let ratio = (p.y - r.y) / r.h;
        if (0.22..0.78).contains(&ratio)
            && ((r.x - 2. ..r.x + 18.).contains(&p.x)
                || (right - 18. ..=right + 12.).contains(&p.x))
            && d.blocks.subtree_end(i) == i + 1
            && !matches!(d.blocks[i].kind,Kind::Columns(n) if n>=5)
        {
            let left = p.x < r.x + 18.;
            return Some(Target::Column(
                i,
                left,
                Rect::new(if left { r.x - 6. } else { right + 3. }, r.y, 3., r.h),
            ));
        }
        let depth = d.blocks.level(i);
        let nest = (0.32..0.75).contains(&ratio)
            && (r.x + 38. ..r.x + 172.).contains(&p.x)
            && depth < 255
            && !(d.blocks[i].kind == Kind::Fold && !d.blocks[i].open);
        let after = ratio >= 0.5 || nest;
        let slot = if nest {
            i + 1
        } else if after {
            d.blocks.subtree_end(i)
        } else {
            i
        };
        let level = if nest { depth + 1 } else { depth };
        let x = r.x + if nest { 24. } else { 0. };
        Some(Target::Insert(
            slot,
            level,
            Rect::new(
                x,
                82. + d.inset + d.heights.y(slot) - d.scroll,
                right - x,
                3.,
            ),
        ))
    }
    pub(super) fn send_group(&mut self, id: Id) {
        if id == self.tree.active || self.tree.hidden(id) || !self.editor.editor.parents.is_empty()
        {
            return;
        }
        self.collect();
        let Ok(Some(mut dest)) = self.db.sync(Some(id)) else {
            return;
        };
        let src = self.selected();
        let e = &mut self.editor.editor;
        let Some(blocks) = e.d.relevel(src.clone(), 0) else {
            return;
        };
        let old = dest.snapshot(usize::MAX);
        let blank = dest.len() == 1 && dest[0].kind == Kind::P && dest[0].cells[0].s.is_empty();
        if blank {
            dest.splice(0, 1, &blocks)
        } else {
            dest.splice(dest.len(), 0, &blocks)
        }
        let new = dest.snapshot(usize::MAX);
        e.boxes = None;
        e.d.delete_group(src, Some((id, old, new)));
        self.collect();
    }
    fn drop_blocks(&mut self, p: Point) {
        let r = self.selected();
        let target = self.target(p);
        let e = &mut self.editor.editor;
        match target {
            Some(Target::Insert(slot, level, _)) => {
                if e.d.move_group(r.clone(), slot, level) {
                    let i = e.d.pos.b;
                    e.mark(i, i + r.len() - 1);
                }
            }
            Some(Target::Column(i, left, _)) => {
                if e.d.column_drop(r, i, left) {
                    e.boxes = None
                }
            }
            Some(Target::Page(id, _)) => self.send_group(id),
            None => (),
        }
    }
    fn plus(&mut self, i: usize) {
        let e = &mut self.editor.editor;
        e.boxes = None;
        e.d.insert_after(e.d.blocks.subtree_end(i), e.d.blocks.level(i));
        e.show_menu('/');
    }
    pub(super) fn inline_turn(&mut self) {
        let info = self.editor.editor.info;
        self.interaction.state = State::Menu(Menu::locate(
            Point {
                x: info.x.max(self.gutter() + 6.),
                y: info.y + info.h,
            },
            self.view,
            List::Turn,
        ));
    }
    pub(super) fn inline_palette(&mut self) {
        let info = self.editor.editor.info;
        self.interaction.state = State::Menu(Menu::locate(
            Point {
                x: info.x.max(self.gutter() + 5.),
                y: info.y + info.h,
            },
            self.view,
            List::Color,
        ));
    }
    fn perform_item(&mut self, m: Menu) {
        let r = self.selected();
        self.interaction.cancel();
        let e = &mut self.editor.editor;
        let d = &mut e.d;
        match m.kind {
            List::Item => {
                if m.index == 7 {
                    let i = d.pos.b;
                    e.mark(i, i);
                    self.interaction.state = State::Menu(Menu::locate(
                        Point {
                            x: m.bounds.x,
                            y: m.bounds.y - 10.,
                        },
                        self.view,
                        List::Actions,
                    ));
                } else {
                    d.item_action(m.index)
                }
            }
            List::Turn => {
                let target = if e.boxes.is_some() {
                    r
                } else {
                    let (a, b) = d.bounds();
                    a.b..b.b + 1
                };
                if d.convert(target, TYPES[m.index].0) {
                    e.boxes = None
                } else {
                    self.notice("图片、表格、分栏和公式请保留原类型，以免丢失内容。")
                }
            }
            List::Color => {
                d.color_rows(r, COLORS[m.index].0, e.boxes.is_some());
            }
            List::Actions => match m.index {
                0 | 1 => {
                    self.interaction.state = State::Menu(Menu::locate(
                        Point {
                            x: m.bounds.x,
                            y: m.bounds.y - 10.,
                        },
                        self.view,
                        if m.index == 0 {
                            List::Turn
                        } else {
                            List::Color
                        },
                    ))
                }
                2 => self.plus(r.end - 1),
                3 => {
                    d.duplicate(r.clone());
                    e.mark(r.end, r.end + r.len() - 1)
                }
                4 => {
                    if !e.parents.is_empty() {
                        self.notice("请先返回页面，再复制块链接。");
                        return;
                    }
                    let uid = d.link_id(r.start);
                    if !copy_text(&format!("witchnotion://{}/{uid}", self.tree.active)) {
                        self.notice("未能写入剪贴板")
                    }
                }
                5 => {
                    if !e.parents.is_empty() {
                        self.notice("请先返回页面，再跨页移动。");
                        return;
                    }
                    self.open_panel(Mode::Move)
                }
                6 | 7 => self.nudge(m.index == 7),
                _ => {
                    e.boxes = None;
                    d.delete_group(r, None)
                }
            },
        }
    }
    fn nudge(&mut self, down: bool) {
        let r = self.selected();
        let e = &mut self.editor.editor;
        if e.boxes.is_none() && e.d.move_item(down) {
            return;
        }
        let level = e.d.blocks.level(r.start);
        let slot = if down {
            if r.end >= e.d.blocks.len() || e.d.blocks.level(r.end) != level {
                return;
            }
            e.d.blocks.subtree_end(r.end)
        } else {
            if r.start == 0 {
                return;
            }
            let mut i = r.start - 1;
            while i > 0 && e.d.blocks.level(i) > level {
                i -= 1
            }
            if e.d.blocks.level(i) != level {
                return;
            }
            i
        };
        if e.d.move_group(r.clone(), slot, level) {
            let start = e.d.pos.b;
            e.mark(start, start + r.len() - 1)
        }
    }
    fn menu_event(&mut self, event: Event<'_>, mut m: Menu) -> bool {
        let matches = self.interaction.matches(m.kind);
        let mut shown = m;
        shown.bounds = self.motion.menu(m.bounds);
        let count = matches.len().max(1);
        match event {
            Event::Text(_)
            | Event::Compose(_)
            | Event::Key {
                key: Key::Backspace | Key::Delete,
                pressed: true,
                ..
            } => {
                self.interaction
                    .query
                    .handle(event, Interaction::query_rect(m));
                self.interaction.refilter();
            }
            Event::Pointer {
                phase: Pointer::Down,
                at,
                ..
            } => {
                if let Some(i) = shown.hit(at).and_then(|slot| matches.get(slot)) {
                    m.index = *i;
                    self.perform_item(m)
                } else if shown.bounds.contains(at) && m.kind != List::Actions {
                    self.interaction.query = Input::default();
                    m.kind = List::Actions;
                    m.index = 0;
                    m.bounds.h = 50. + STEP * ACTIONS.len() as f32;
                    self.interaction.state = State::Menu(m);
                } else if !shown.bounds.contains(at) {
                    self.interaction.cancel()
                }
            }
            Event::Pointer {
                phase: Pointer::Move,
                at,
                ..
            } => {
                if let Some(i) = shown.hit(at) {
                    m.index = i;
                    self.interaction.state = State::Menu(m)
                }
            }
            Event::Key {
                pressed: true, key, ..
            } => {
                match key {
                    Key::Escape => {
                        self.interaction.cancel();
                        return true;
                    }
                    Key::Up => m.index = (m.index + count - 1) % count,
                    Key::Down => m.index = (m.index + 1) % count,
                    Key::Left if m.kind != List::Actions => {
                        self.interaction.query = Input::default();
                        m.kind = List::Actions;
                        m.bounds.h = 50. + STEP * m.kind.len() as f32;
                        m.index = 0;
                    }
                    Key::Enter | Key::Right => {
                        let Some(&selected) = matches.get(m.index) else {
                            return true;
                        };
                        m.index = selected;
                        if key == Key::Enter || m.kind == List::Actions && m.index < 2 {
                            self.perform_item(m)
                        }
                        return true;
                    }
                    _ => (),
                }
                self.interaction.state = State::Menu(m)
            }
            Event::Scroll { .. } => self.interaction.cancel(),
            Event::Resize(_) | Event::Focus(_) | Event::Closing => {
                self.interaction.cancel();
                return false;
            }
            _ => (),
        }
        true
    }
    fn track_edge(&mut self, at: Point) {
        let d = &self.editor.editor.d;
        let max = (d.heights.y(d.blocks.len()) + d.inset + 149. - self.view.height).max(0.);
        self.interaction.speed = if at.x < self.gutter() {
            0.
        } else if at.y < 88. && d.scroll > 0. {
            -((88. - at.y) * 13.).min(760.)
        } else if at.y > self.view.height - 74. && d.scroll < max {
            ((at.y + 74. - self.view.height) * 13.).min(760.)
        } else {
            0.
        };
    }
    fn extend_margin(&mut self, a: usize, p: Point) {
        let d = &self.editor.editor.d;
        let i = d
            .heights
            .at((p.y + d.scroll - d.inset - 84.).max(0.))
            .min(d.blocks.len() - 1);
        self.editor.editor.mark(a, i)
    }
    pub(super) fn edge_frame(&mut self, dt: std::time::Duration) -> Update {
        let Some(at) = self.interaction.mouse else {
            return Update::Idle;
        };
        crate::wn_scroll(
            &mut self.editor.editor,
            self.interaction.speed * dt.as_secs_f32().min(0.05),
        );
        let p = Point {
            x: at.x,
            y: at.y.clamp(51., self.view.height - 36.),
        };
        if let State::Selecting { anchor } = self.interaction.state {
            self.extend_margin(anchor, p)
        }
        if self.interaction.text_drag {
            self.editor.event(Event::Pointer {
                phase: Pointer::Drag,
                at: p,
                modifiers: Modifiers::default(),
            });
        }
        self.track_edge(at);
        Update::Redraw
    }
    pub(super) fn block_event(&mut self, event: Event<'_>) -> bool {
        if matches!(
            event,
            Event::Focus(false)
                | Event::Closing
                | Event::Pointer {
                    phase: Pointer::Cancel,
                    ..
                }
        ) {
            self.interaction.cancel();
            return false;
        }
        if let State::Menu(menu) = self.interaction.state {
            if let Event::Key {
                pressed: true,
                key,
                modifiers,
                ..
            } = event
                && (modifiers.command
                    || modifiers.control
                    || key == Key::Delete && self.interaction.query.value().is_empty())
            {
                self.interaction.cancel();
                return false;
            }
            return self.menu_event(event, menu);
        }
        if matches!(event, Event::Resize(_)) {
            self.interaction.cancel();
            return false;
        }
        if matches!(event, Event::Scroll { .. }) && !matches!(self.interaction.state, State::Rest) {
            return true;
        }
        if let Event::Key {
            pressed: true,
            key,
            modifiers: m,
        } = event
        {
            if key == Key::Escape && !matches!(self.interaction.state, State::Rest) {
                self.interaction.cancel();
                return true;
            }
            if self.rename.is_none()
                && self.menu.is_none()
                && (m.control || m.command)
                && m.shift
                && matches!(key, Key::Up | Key::Down)
            {
                self.nudge(key == Key::Down);
                return true;
            }
            if self.rename.is_none()
                && self.editor.editor.boxes.is_some()
                && key == Key::Other(if cfg!(target_os = "macos") { 50 } else { 192 })
                && (m.command || m.control)
            {
                let r = self.block_rect(self.selected().start);
                self.interaction.state = State::Menu(Menu::locate(
                    Point { x: r.x, y: r.y },
                    self.view,
                    List::Actions,
                ));
                return true;
            }
            return !matches!(self.interaction.state, State::Rest);
        }
        let Event::Pointer {
            phase,
            at,
            modifiers,
        } = event
        else {
            return false;
        };
        self.interaction.mouse = if phase == Pointer::Leave {
            None
        } else {
            Some(at)
        };
        if phase == Pointer::Leave {
            self.interaction.speed = 0.;
            return false;
        }
        if phase == Pointer::Up {
            self.interaction.speed = 0.;
            self.interaction.text_drag = false
        }
        match self.interaction.state {
            State::Item { from, drag } => {
                if phase == Pointer::Drag && (drag || (at.x - from.x).hypot(at.y - from.y) > 4.) {
                    self.interaction.state = State::Item { from, drag: true };
                    self.track_edge(at)
                }
                if phase == Pointer::Up {
                    if drag {
                        if let Some((target, slot, level, _)) = self.item_target(at) {
                            self.editor.editor.d.transfer_item(target, slot, level)
                        }
                        self.interaction.cancel()
                    } else {
                        self.interaction.state =
                            State::Menu(Menu::locate(from, self.view, List::Item))
                    }
                }
                return true;
            }
            State::Pressed { at: from } => {
                if phase == Pointer::Up {
                    self.interaction.state = State::Menu(Menu::locate(
                        Point {
                            x: from.x - 8.,
                            y: from.y,
                        },
                        self.view,
                        List::Actions,
                    ))
                } else if phase == Pointer::Drag && (at.x - from.x).hypot(at.y - from.y) > 4. {
                    self.interaction.state = State::Moving;
                    self.track_edge(at);
                } else if phase == Pointer::Down {
                    self.interaction.cancel()
                }

                return true;
            }
            State::Moving => {
                if phase == Pointer::Drag {
                    self.track_edge(at)
                }
                if phase == Pointer::Up {
                    self.drop_blocks(at);
                    self.interaction.cancel()
                }
                return true;
            }
            State::Selecting { anchor } => {
                if phase == Pointer::Drag {
                    self.extend_margin(anchor, at);
                    self.track_edge(at)
                }
                if phase == Pointer::Up {
                    self.interaction.cancel()
                }
                return true;
            }
            _ => (),
        }
        if phase == Pointer::Drag
            && self.body_drag
            && self.editor.editor.selecting
            && self.editor.editor.boxes.is_none()
        {
            self.interaction.text_drag = true;
            self.track_edge(at)
        }
        if phase != Pointer::Down
            || self.menu.is_some()
            || self.editor.editor.menu
            || self.editor.editor.editing_url.is_some()
        {
            return false;
        }
        let Some((i, r)) = self.hit_block(at) else {
            return false;
        };
        if self
            .editor
            .editor
            .bubble(self.view.width, self.view.height)
            .is_some_and(|(x, y)| Rect::new(x, y, 238., 36.).contains(at))
        {
            return false;
        }
        if !modifiers.shift
            && let Some((b, c, line)) = self.list_line(at)
            && at.x >= line.x - 51.
            && at.x < line.x - 3.
            && at.y < line.y + 26.
        {
            self.end_title(false);
            let e = &mut self.editor.editor;
            e.finish();
            e.d.end_run();
            e.d.pos = crate::model::Pos {
                b,
                c,
                ..Default::default()
            };
            e.d.origin = None;
            if at.x < line.x - 27. {
                e.d.item_action(0)
            } else {
                self.interaction.state = State::Item {
                    from: at,
                    drag: false,
                }
            }
            return true;
        }
        if at.x >= r.x - 3. && at.x <= r.x + r.w + 6. {
            let e = &mut self.editor.editor;
            if !self.prefs.reduce_motion
                && !modifiers.command
                && !modifiers.control
                && let Some(line) = e.flow.lines.iter().find(|l| {
                    l.block == i && at.y >= l.area.y && at.y < l.area.y + 26. && at.x < l.area.x
                })
                && let Some(block) = e.d.blocks.get(i)
                && let Some(cell) = block.cells.get(line.cell)
                && cell.role.unwrap_or(block.kind) == Kind::Tasks
                && (0.0..26.).contains(&(at.x - line.area.x + block.marker_width(line.cell)))
            {
                e.flow.task = Some((i, line.cell, 0.));
                self.motion.toggle_task();
            }
            return false;
        }
        self.end_title(false);
        let e = &mut self.editor.editor;
        e.finish();
        e.d.end_run();
        if at.x >= r.x - 50. && at.x < r.x - 27. && at.y < r.y + 32. {
            self.plus(i);
            return true;
        }
        let is_handle = at.x >= r.x - 27. && at.x < r.x - 3. && at.y < r.y + 32.;
        let a = if modifiers.shift {
            e.boxes.unwrap_or(e.d.pos.b)
        } else {
            i
        };
        if !is_handle || e.boxes.is_none() || !e.group().contains(&i) || modifiers.shift {
            e.mark(a, i)
        }
        self.interaction.state = if is_handle {
            State::Pressed { at }
        } else {
            State::Selecting { anchor: a }
        };
        true
    }
}
impl Workspace {
    pub(super) fn paint_controls(&self, f: &mut Frame<'_>) {
        if self.rename.is_some() || self.panel.is_some() || self.menu.is_some() {
            return;
        }
        let e = &self.editor.editor;
        if e.menu || e.editing_url.is_some() {
            return;
        }
        if let State::Menu(mut m) = self.interaction.state {
            m.bounds = self.motion.menu(m.bounds);
            let b = m.bounds;
            let r = Rect::new(b.x - 5., b.y - 5., b.w + 10., b.h + 12.);
            let _ = f.plane(r, 0, |f| {
                style::card(f, b);
                let range = self.selected();
                let header = match m.kind {
                    List::Item => "列表项   ·   包含下级项目".into(),
                    List::Turn => "‹    转换为".to_string(),
                    List::Color => "‹    文字颜色".to_string(),
                    List::Actions => format!("{} 个块   ·   键入搜索操作", range.len()),
                };
                let filter = &self.interaction.query;
                if filter.text_state().value.is_empty() {
                    text(f, b.x + 16., b.y + 11., &header, 12., MUTED, true);
                    f.caret(Rect::new(b.x + 16., b.y + 10., 1., 17.));
                } else {
                    filter.paint_content(f, Interaction::query_rect(m), "", true, style::theme());
                }
                f.fill(Rect::new(b.x + 10., b.y + 34., b.w - 20., 1.), EDGE, 0.);
                let matches = self.interaction.matches(m.kind);
                if matches.is_empty() {
                    text(
                        f,
                        b.x + 16.,
                        b.y + 45.,
                        "未找到匹配的操作",
                        13.,
                        MUTED,
                        false,
                    )
                }
                for (slot, &i) in matches.iter().enumerate() {
                    let y = b.y + 39. + slot as f32 * STEP;
                    let (name, color) = match m.kind {
                        List::Item => (ITEMS[i], if i == 6 { DANGER } else { INK }),
                        List::Actions => (ACTIONS[i], if i == 8 { DANGER } else { INK }),
                        List::Turn => (TYPES[i].1, INK),
                        List::Color => (COLORS[i].1, if i == 0 { INK } else { COLORS[i].0 }),
                    };
                    if m.index == slot {
                        f.fill(
                            Rect::new(b.x + 6., y, b.w - 12., 31.),
                            if color == DANGER {
                                style::ALERT
                            } else {
                                self.prefs.palette().tint
                            },
                            7.,
                        )
                    }
                    let active = m.index == slot;
                    let tint = if color == DANGER {
                        DANGER
                    } else if active {
                        self.prefs.accent()
                    } else {
                        ICON
                    };
                    match m.kind {
                        List::Color => f.fill(Rect::new(b.x + 18., y + 10., 12., 12.), color, 6.),
                        List::Turn => floating::glyph(
                            f,
                            b.x + 16.,
                            y + 7.,
                            crate::icons::index(TYPES[i].0),
                            active,
                            self.prefs.color,
                        ),
                        List::Item | List::Actions => {
                            use Glyph::*;
                            let g = if m.kind == List::Item {
                                [Plus, Copy, Up, Down, Right, Left, Trash, Menu][i]
                            } else {
                                [Type, Color, Plus, Copy, Link, External, Up, Down, Trash][i]
                            };
                            icon(f, g, b.x + 24., y + 15.5, tint);
                        }
                    }
                    text(f, b.x + 46., y + 6., name, 14., color, false);
                    if m.kind == List::Actions {
                        let hint = match i {
                            0 | 1 | 5 => "›",
                            3 if cfg!(target_os = "macos") => "⌘ D",
                            3 => "Ctrl D",
                            8 => "Del",
                            _ => "",
                        };
                        if hint == "›" {
                            icon(f, Glyph::Chevron, b.x + b.w - 21., y + 16., MUTED);
                        } else if !hint.is_empty() {
                            style::keycap(f, b.x + b.w - 15., y + 16., hint, active);
                        }
                    }
                }
                Ok(())
            });
            return;
        }
        let Some(p) = self.interaction.mouse else {
            return;
        };
        if matches!(self.interaction.state, State::Item { drag: true, .. }) {
            if let Some((_, _, _, r)) = self.item_target(p) {
                f.fill(r, self.prefs.accent(), 1.)
            }
            let r = Rect::new(
                (p.x + 14.).clamp(4., self.view.width - 210.),
                p.y.clamp(52., self.view.height - 80.),
                200.,
                36.,
            );
            let _ = f.plane(r, 0, |f| {
                f.fill(r, INK, style::ROW_RADIUS);
                text(
                    f,
                    r.x + 12.,
                    r.y + 7.,
                    &format!(
                        "移动   {}",
                        e.d.cell().s.chars().take(14).collect::<String>()
                    ),
                    14.,
                    0xffffff,
                    true,
                );
                Ok(())
            });
            return;
        }
        if matches!(self.interaction.state, State::Moving) {
            let mut hint = "移动块";
            if let Some(t) = self.target(p) {
                match t {
                    Target::Insert(_, depth, r) => {
                        hint = if depth > 0 {
                            "移动到子级"
                        } else {
                            "移动到此处"
                        };
                        if r.y >= 49. && r.y <= self.view.height - 35. {
                            f.fill(r, self.prefs.accent(), 1.5);
                            f.fill(
                                Rect::new(r.x - 2., r.y - 2., 7., 7.),
                                self.prefs.accent(),
                                3.5,
                            )
                        }
                    }
                    Target::Column(_, _, r) => {
                        hint = "放入分栏";
                        let y = r.y.max(50.);
                        f.fill(
                            Rect::new(r.x, y, r.w, (r.y + r.h).min(self.view.height - 35.) - y),
                            self.prefs.accent(),
                            1.5,
                        );
                    }
                    Target::Page(_, r) => {
                        hint = "移动到页面";
                        f.overlay(r, self.prefs.accent(), 0.20)
                    }
                }
            }
            let b = Rect::new(
                (p.x + 15.).clamp(5., self.view.width - 230.),
                (p.y + 18.).clamp(52., self.view.height - 100.),
                219.,
                56.,
            );
            let range = self.selected();
            let _ = f.plane(b, 0, |f| {
                f.fill(b, INK, style::BUTTON_RADIUS);
                text(
                    f,
                    b.x + 12.,
                    b.y + 7.,
                    &format!("{hint}   ·   {} 个块", range.len()),
                    13.,
                    0xffffff,
                    true,
                );
                let sample = e.d.blocks[range.start].cells[0]
                    .s
                    .chars()
                    .take(24)
                    .collect::<String>();
                text(
                    f,
                    b.x + 12.,
                    b.y + 29.,
                    if sample.is_empty() {
                        "内容块"
                    } else {
                        &sample
                    },
                    12.,
                    self.prefs.palette().tint,
                    false,
                );
                Ok(())
            });
            return;
        }
        if self.body_drag
            || matches!(self.interaction.state, State::Selecting { .. })
            || e.bubble(self.view.width, self.view.height).is_some()
        {
            return;
        }
        let Some((_, r)) = self.hit_block(p) else {
            return;
        };
        let r = self.list_line(p).map_or(r, |l| l.2);
        if p.x < r.x - 60. || p.x > r.x + r.w + 8. {
            return;
        }
        let b = Rect::new(r.x - 51., r.y.clamp(50., self.view.height - 60.), 48., 24.);
        let _ = f.plane(b, 0, |f| {
            let hot = p.y >= b.y && p.y < b.y + 24.;
            for i in 0..2 {
                let x = b.x + i as f32 * 24.;
                let over = hot && p.x >= x && p.x < x + 24.;
                let c = if over { self.prefs.accent() } else { ICON };
                if over {
                    f.fill(Rect::new(x, b.y, 23., 24.), self.prefs.palette().tint, 6.)
                }
                if i == 0 {
                    icon(f, Glyph::Plus, x + 12., b.y + 12., c);
                } else {
                    for offset in [8., 14.] {
                        for y in [5., 11., 17.] {
                            f.fill(Rect::new(x + offset, b.y + y, 3., 3.), c, 1.5)
                        }
                    }
                }
            }
            Ok(())
        });
    }
}
