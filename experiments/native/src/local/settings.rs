// Preferences are per workspace, separate from note history and backups.
// A control has one rectangle for paint, pointer input and accessibility.
use super::style::*;
use super::*;
use serde::{Deserialize, Serialize};
use std::fs;
use witchui::accesskit as ax;

#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug, PartialEq, Eq, Hash)]
#[serde(default)]
pub(crate) struct Preferences {
    pub color: usize,
    pub cover: usize,
    pub size: usize,
    pub width: usize,
    pub start_collapsed: bool,
    pub hide_count: bool,
    pub hide_keys: bool,
    pub minimal_header: bool,
    pub reduce_motion: bool,
    pub auto_updates: bool,
}
#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub accent: u32,
    pub tint: u32,
    pub from: u32,
    pub to: u32,
    pub sidebar: u32,
}
const COLORS: [Palette; 4] = [
    Palette {
        accent: 0x367c26,
        tint: 0xe3f3d4,
        from: 0x6ca718,
        to: 0x269b37,
        sidebar: 0xf5f7f3,
    },
    Palette {
        accent: 0x275eb1,
        tint: 0xe0edff,
        from: 0x418de0,
        to: 0x3660c8,
        sidebar: 0xf3f6fb,
    },
    Palette {
        accent: 0x7246b6,
        tint: 0xede5ff,
        from: 0x9766e3,
        to: 0x754bc3,
        sidebar: 0xf6f4fb,
    },
    Palette {
        accent: 0xb73967,
        tint: 0xfbe2ee,
        from: 0xe06b8e,
        to: 0xc33a74,
        sidebar: 0xfbf5f7,
    },
];
impl Preferences {
    pub(super) fn load(db: &Storage) -> Self {
        let mut p: Self = fs::read(db.dir.join("preferences.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        if p.color >= COLORS.len() {
            p.color = 0;
        }
        if p.cover >= 3 {
            p.cover = 0;
        }
        if p.width >= 3 {
            p.width = 0;
        }
        if p.size >= 3 {
            p.size = 0;
        }
        p
    }
    fn save(self, db: &Storage) -> io::Result<()> {
        let tmp = db.dir.join("preferences.json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(&self)?)?;
        fs::rename(tmp, db.dir.join("preferences.json"))
    }
    pub(super) fn palette(self) -> Palette {
        COLORS[self.color]
    }
    pub(crate) fn accent(self) -> u32 {
        COLORS[self.color].accent
    }
    pub(crate) fn max_width(self) -> f32 {
        [716., 580., 1000.][self.width]
    }
    pub(crate) fn body(self) -> (f32, f32) {
        [(16., 24.), (14., 22.), (18., 28.)][self.size]
    }
    pub(super) fn default_cover(self) -> &'static str {
        ["", "scene-6", "scene-0"][self.cover]
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Section(usize),
    Start,
    Count,
    Keys,
    Reduce,
    Color(usize),
    Cover(usize),
    Size(usize),
    Width(usize),
    Minimal,
    Backups,
    #[cfg(feature = "mdsync")]
    AutoUpdates,
    #[cfg(feature = "mdsync")]
    CheckUpdates,
    #[cfg(feature = "mdsync")]
    Releases,
    Reset,
    Close,
}
#[derive(Clone, Copy)]
struct Button {
    rect: Rect,
    action: Action,
    label: &'static str,
    selected: bool,
}
#[derive(Default)]
pub(super) struct Settings {
    pub(super) tab: usize,
    hover: Option<usize>,
    focus: Option<usize>,
    failed: bool,
}
const TABS: &[&str] = &[
    "通用",
    "个性化",
    "编辑器",
    "数据与备份",
    "快捷键",
    #[cfg(feature = "mdsync")]
    "关于与更新",
];
const ID: u64 = 50000;
fn bounds(v: Viewport) -> Rect {
    Rect::new(
        ((v.width - 744.) / 2.).floor(),
        ((v.height - 456.) / 2.).floor(),
        744.,
        456.,
    )
}
fn controls(b: Rect, tab: usize, p: Preferences) -> Vec<Button> {
    use self::Action::*;
    let mut buttons = Vec::with_capacity(20);
    let mut add = |x, y, w, h, action, label, selected| {
        buttons.push(Button {
            rect: Rect::new(b.x + x, b.y + y, w, h),
            action,
            label,
            selected,
        })
    };
    for (i, &name) in TABS.iter().enumerate() {
        add(
            16.,
            78. + i as f32 * 44.,
            154.,
            38.,
            Section(i),
            name,
            tab == i,
        );
    }
    match tab {
        0 => {
            for (i, (a, l, v)) in [
                (Start, "启动时收起侧栏", p.start_collapsed),
                (Count, "显示底部块计数", !p.hide_count),
                (Keys, "显示侧栏快捷键", !p.hide_keys),
                (Reduce, "减少动态效果", p.reduce_motion),
            ]
            .into_iter()
            .enumerate()
            {
                add(208., 91. + i as f32 * 70., 508., 64., a, l, v);
            }
        }
        1 => {
            for (i, l) in ["青叶", "晴空", "藤紫", "樱花"].into_iter().enumerate() {
                add(
                    212. + i as f32 * 128.,
                    123.,
                    117.,
                    42.,
                    Color(i),
                    l,
                    p.color == i,
                );
            }
            for (i, l) in ["无封面", "巫师猫", "远山"].into_iter().enumerate() {
                add(
                    212. + i as f32 * 171.,
                    222.,
                    160.,
                    95.,
                    Cover(i),
                    l,
                    p.cover == i,
                );
            }
        }
        2 => {
            for (i, l) in ["紧凑 · 14", "标准 · 16", "舒展 · 18"]
                .into_iter()
                .enumerate()
            {
                let n = [1, 0, 2][i];
                add(
                    212. + i as f32 * 171.,
                    123.,
                    160.,
                    38.,
                    Size(n),
                    l,
                    p.size == n,
                );
            }
            for (i, l) in ["窄栏", "标准", "宽栏"].into_iter().enumerate() {
                let n = [1, 0, 2][i];
                add(
                    212. + i as f32 * 171.,
                    211.,
                    160.,
                    38.,
                    Width(n),
                    l,
                    p.width == n,
                );
            }
            add(208., 270., 508., 68., Minimal, "简洁页头", p.minimal_header);
        }
        #[cfg(feature = "mdsync")]
        5 => {
            add(212., 184., 238., 43., CheckUpdates, "检查更新", false);
            add(464., 184., 248., 43., Releases, "GitHub 发布说明", false);
            add(
                208.,
                248.,
                508.,
                68.,
                AutoUpdates,
                "启动时自动检查更新",
                p.auto_updates,
            );
        }
        3 => add(212., 247., 502., 56., Backups, "打开备份与恢复", false),
        _ => (),
    }
    add(16., 393., 154., 38., Reset, "恢复默认设置", false);
    add(627., 393., 87., 38., Close, "完成", false);
    buttons
}

impl Workspace {
    pub(super) fn open_settings(&mut self) {
        self.editor.editor.finish();
        self.editor.editor.dismiss_query();
        self.end_title(false);
        self.interaction.cancel();
        self.menu = None;
        self.header.picker = None;
        self.dragging = None;
        self.pressed = None;
        self.body_drag = false;
        self.hover = Hit::None;
        self.settings = Some(Settings::default());
    }
    fn choose_setting(&mut self, action: Action) {
        use self::Action::*;
        let mut prefs = self.prefs;
        let Some(page) = self.settings.as_mut() else {
            return;
        };
        match action {
            Section(tab) => {
                page.tab = tab;
                page.hover = None;
                page.focus = Some(tab);
                return;
            }
            Start => prefs.start_collapsed = !prefs.start_collapsed,
            Count => prefs.hide_count = !prefs.hide_count,
            Keys => prefs.hide_keys = !prefs.hide_keys,
            Reduce => prefs.reduce_motion = !prefs.reduce_motion,
            Minimal => prefs.minimal_header = !prefs.minimal_header,
            Color(i) => prefs.color = i,
            Cover(i) => prefs.cover = i,
            Size(i) => prefs.size = i,
            Width(i) => prefs.width = i,
            #[cfg(feature = "mdsync")]
            AutoUpdates => prefs.auto_updates = !prefs.auto_updates,
            #[cfg(feature = "mdsync")]
            CheckUpdates => {
                if let Some(id) = self.window {
                    self.updates.start(id, self.db.home.clone(), false);
                    self.revision += 1;
                }
                return;
            }
            #[cfg(feature = "mdsync")]
            Releases => {
                if updates::releases().is_err() {
                    self.settings = None;
                    self.notice("无法打开 GitHub 发布页")
                }
                return;
            }
            Backups => {
                self.settings = None;
                self.open_panel(Mode::Backups);
                return;
            }
            Close => {
                self.settings = None;
                return;
            }
            Reset => prefs = Preferences::default(),
        }
        if prefs == self.prefs {
            page.failed = false;
            return;
        }
        page.failed = prefs.save(&self.db).is_err();
        if page.failed {
            return;
        }
        if prefs.width != self.prefs.width || prefs.size != self.prefs.size {
            self.editor.editor.d.list_rows = None;
            self.editor.editor.d.follow = true;
        }
        self.prefs = prefs;
        self.editor.editor.prefs = prefs;
        self.revision += 1;
    }
    pub(super) fn settings_event(&mut self, event: Event<'_>) -> Option<Update> {
        #[cfg(target_os = "macos")]
        let comma = 43;
        #[cfg(target_os = "windows")]
        let comma = 188;
        if self.settings.is_none() {
            if self.panel.is_none()
                && matches!(event,Event::Key{key:Key::Other(c),pressed:true,modifiers:m} if c==comma&&(m.command||m.control))
            {
                self.open_settings();
                return Some(Update::Redraw);
            }
            return None;
        }
        if matches!(event, Event::Focus(_) | Event::Closing | Event::Resize(_)) {
            return None;
        }
        let b = self.motion.sheet(bounds(self.view));
        let page = self.settings.as_mut()?;
        let items = controls(b, page.tab, self.prefs);
        let action = match event {
            Event::Pointer {
                phase: Pointer::Down,
                at,
                ..
            } if !b.contains(at) => Some(Action::Close),
            Event::Pointer { phase, at, .. } => {
                let hovered = if phase == Pointer::Leave {
                    None
                } else {
                    items.iter().position(|c| c.rect.contains(at))
                };
                if phase == Pointer::Down {
                    hovered.map(|i| items[i].action)
                } else if hovered != page.hover {
                    page.hover = hovered;
                    None
                } else {
                    return Some(Update::Idle);
                }
            }
            Event::Key {
                key: Key::Escape,
                pressed: true,
                ..
            } => Some(Action::Close),
            Event::Key {
                key: Key::Enter | Key::Space,
                pressed: true,
                ..
            } => page.focus.map(|i| items[i].action),
            Event::Key {
                key: key @ (Key::Tab | Key::Down | Key::Up | Key::Left | Key::Right),
                pressed: true,
                modifiers,
                ..
            } => {
                let back =
                    matches!(key, Key::Left | Key::Up) || (key == Key::Tab && modifiers.shift);
                let len = items.len();
                page.focus = Some(match (back, page.focus) {
                    (true, Some(i)) => (i + len - 1) % len,
                    (true, None) => len - 1,
                    (false, Some(i)) => (i + 1) % len,
                    _ => 0,
                });
                None
            }
            _ => return Some(Update::Idle),
        };
        if let Some(a) = action {
            self.choose_setting(a);
        }
        Some(Update::Redraw)
    }

    pub(super) fn settings_access(&self, v: Viewport) -> Option<ax::TreeUpdate> {
        let page = self.settings.as_ref()?;
        let mut tree = accessibility::root(v, "设置");
        for (i, c) in controls(self.motion.sheet(bounds(v)), page.tab, self.prefs)
            .iter()
            .enumerate()
        {
            let id = ax::NodeId(ID + i as u64);
            let mut node = ax::Node::new(ax::Role::Button);
            let label = c.label;
            #[cfg(feature = "mdsync")]
            let label = if matches!(c.action, Action::CheckUpdates) {
                self.updates.label()
            } else {
                label
            };
            node.set_label(label);
            node.add_action(ax::Action::Click);
            let toggle = match c.action {
                Action::Close | Action::Reset | Action::Backups => false,
                #[cfg(feature = "mdsync")]
                Action::CheckUpdates | Action::Releases => false,
                _ => true,
            };
            if toggle {
                node.set_toggled(if c.selected {
                    ax::Toggled::True
                } else {
                    ax::Toggled::False
                });
            }
            node.set_bounds(accessibility::bounds(c.rect, v.scale));
            tree.nodes[0].1.push_child(id);
            if page.focus == Some(i) {
                tree.focus = id;
            }
            tree.nodes.push((id, node));
        }
        Some(tree)
    }
    pub(super) fn settings_perform(&mut self, r: &ax::ActionRequest) -> Update {
        if let Some(page) = &self.settings
            && r.target_tree == ax::TreeId::ROOT
            && r.action == ax::Action::Click
            && let Some(i) = r.target_node.0.checked_sub(ID)
            && let Some(c) =
                controls(self.motion.sheet(bounds(self.view)), page.tab, self.prefs).get(i as usize)
        {
            self.choose_setting(c.action);
            return Update::Redraw;
        }
        Update::Idle
    }
}

fn centered(f: &mut Frame<'_>, r: Rect, label: &str, color: u32, bold: bool) {
    let t = Text {
        size: LABEL,
        color,
        bold,
    };
    let x = r.x + ((r.w - f.text_width(label, t)) * 0.5).round();
    f.label(
        Point {
            x,
            y: r.y + ((r.h - 20.) * 0.5).round(),
        },
        r.w,
        label,
        t,
    )
}
impl Workspace {
    pub(super) fn draw_settings(&self, f: &mut Frame<'_>) {
        let Some(page) = &self.settings else { return };
        let b = self.motion.sheet(bounds(self.view));
        let palette = self.prefs.palette();
        let a = palette.accent;
        let x = b.x + 212.;
        let y = b.y;
        f.overlay(
            Rect::new(0., 0., self.view.width, self.view.height),
            0x18231d,
            self.motion.darken(0.23),
        );
        // Position-only changes can reuse the card's existing backing.
        let version = sidebar::stamp((
            0x53u8,
            #[cfg(feature = "mdsync")]
            if page.tab == 5 {
                Some(self.updates.text())
            } else {
                None
            },
            page.tab,
            page.hover,
            page.focus,
            page.failed,
            self.prefs,
            self.motion.value(Track::Tab, page.tab as f32).to_bits(),
            [0, 1, 2, 3, 4].map(|i| self.motion.value(Track::Switch(i), -1.).to_bits()),
        ));
        let _ = f.plane(b, version, |f| {
            card(f, b);
            f.fill(
                Rect::new(b.x + 7., y + 7., 172., 442.),
                palette.sidebar,
                12.,
            );
            icon(f, Glyph::Settings, b.x + 38., y + 38., a);
            text(f, b.x + 58., y + 23., "设置", 21., INK, true);
            text(f, x, y + 22., TABS[page.tab], 22., INK, true);
            text(
                f,
                x,
                y + 55.,
                [
                    "管理这个工作空间的启动与显示方式。",
                    "选择喜欢的配色和新页面的默认封面。",
                    "调整正文的阅读与书写体验。",
                    "笔记和图片保存在本机。",
                    "常用操作一览。",
                    "从 GitHub Releases 获取此设备的稳定版本。",
                ][page.tab],
                13.,
                MUTED,
                false,
            );
            f.fill(Rect::new(x, y + 85., 502., 1.), EDGE, 0.);
            match page.tab {
                #[cfg(feature = "mdsync")]
                5 => {
                    text(
                        f,
                        x,
                        y + 105.,
                        concat!("WitchNotion   v", env!("CARGO_PKG_VERSION")),
                        18.,
                        INK,
                        true,
                    );
                    text(f, x, y + 141., &self.updates.text(), 14., a, false);
                    text(
                        f,
                        x,
                        y + 337.,
                        "下载后请先备份，退出应用再安装。笔记保存在独立目录。",
                        13.,
                        MUTED,
                        false,
                    );
                }
                1 => {
                    text(f, x, y + 96., "主题色", LABEL, INK, true);
                    text(f, x, y + 190., "新页面封面", LABEL, INK, true);
                    text(
                        f,
                        x,
                        y + 331.,
                        "已有页面和复制的页面会保留原来的封面。",
                        13.,
                        MUTED,
                        false,
                    );
                }
                2 => {
                    text(f, x, y + 96., "正文字号与行距", LABEL, INK, true);
                    text(f, x, y + 183., "页面宽度", LABEL, INK, true);
                    let (size, _) = self.prefs.body();
                    text(
                        f,
                        x,
                        y + 342.,
                        "春风吹过，纸页轻轻翻动。  Aa  123",
                        size,
                        BODY,
                        false,
                    );
                }
                3 => {
                    text(f, x, y + 106., "本地工作空间", 15., INK, true);
                    text(
                        f,
                        x,
                        y + 136.,
                        &sidebar::trim(f, &self.db.dir.to_string_lossy(), 495., 13.),
                        13.,
                        MUTED,
                        false,
                    );
                    text(f, x, y + 179., "自动保存已开启", LABEL, INK, true);
                    text(
                        f,
                        x,
                        y + 205.,
                        "每天首次重开时自动备份，保留最近 7 份。",
                        13.,
                        MUTED,
                        false,
                    );
                    text(
                        f,
                        x,
                        y + 321.,
                        if cfg!(feature = "mdsync") {
                            "完整备份包含个性化设置。恢复时会保留原工作空间。"
                        } else {
                            "个性化设置保存在本机，不随笔记备份一起恢复。"
                        },
                        13.,
                        MUTED,
                        false,
                    );
                }
                4 => {
                    for (i, (name, mac, win)) in [
                        ("新建页面", "⌘ N", "Ctrl N"),
                        ("新建子页面", "⇧ ⌘ N", "Ctrl Shift N"),
                        ("全局搜索", "⌘ P", "Ctrl P"),
                        ("页内查找", "⌘ F", "Ctrl F"),
                        ("插入图片", "⇧ ⌘ I", "Ctrl Shift I"),
                        ("插入内容块", "/", "/"),
                        ("保存", "⌘ S", "Ctrl S"),
                        ("打开设置", "⌘ ,", "Ctrl ,"),
                    ]
                    .iter()
                    .enumerate()
                    {
                        let cy = y + 109. + i as f32 * 34.;
                        text(f, x, cy - 10., name, LABEL, BODY, false);
                        keycap(
                            f,
                            x + 502.,
                            cy,
                            if cfg!(target_os = "macos") { mac } else { win },
                            false,
                        );
                    }
                }
                _ => (),
            }
            let tab = self.motion.value(Track::Tab, page.tab as f32);
            f.fill(
                Rect::new(b.x + 16., b.y + 78. + (44. * tab).round(), 154., 38.),
                palette.tint,
                11.,
            );
            for (i, c) in controls(b, page.tab, self.prefs).into_iter().enumerate() {
                use self::Action::*;
                let r = c.rect;
                let cy = r.y + r.h * 0.5;
                let hot = page.hover == Some(i);
                let color = if c.selected { a } else { BODY };
                if page.focus == Some(i) && !matches!(c.action, Section(_)) {
                    bordered(
                        f,
                        Rect::new(r.x - 3., r.y - 3., r.w + 6., r.h + 6.),
                        14.,
                        a,
                        SURFACE,
                    );
                }
                match c.action {
                    Section(n) => {
                        if hot && !c.selected {
                            f.fill(r, HOT, 11.)
                        }
                        icon(
                            f,
                            [
                                Glyph::Settings,
                                Glyph::Brush,
                                Glyph::Pen,
                                Glyph::Archive,
                                Glyph::Keyboard,
                            ][n],
                            r.x + 20.,
                            cy,
                            color,
                        );
                        text(f, r.x + 40., cy - 10., c.label, LABEL, color, c.selected);
                        if page.focus == Some(i) {
                            f.fill(Rect::new(r.x, cy - 7., 3., 14.), a, 1.5);
                        }
                    }
                    Reset => {
                        if hot {
                            f.fill(r, HOT, 11.)
                        }
                        icon(f, Glyph::Undo, r.x + 20., cy, MUTED);
                        text(f, r.x + 40., cy - 10., c.label, 13., MUTED, false);
                    }
                    Close => {
                        capsule(f, r, hot, palette);
                        centered(f, r, c.label, SURFACE, true);
                    }
                    Start | Count | Keys | Reduce | Minimal => {
                        if hot {
                            f.fill(r, palette.sidebar, 10.)
                        }
                        text(f, r.x + 6., r.y + 10., c.label, LABEL, INK, true);
                        text(
                            f,
                            r.x + 6.,
                            r.y + 36.,
                            match c.action {
                                Start => "下次打开时，为正文留出更多空间。",
                                Count => "在状态栏显示当前块和总块数。",
                                Keys => "在新建页面、插入图片旁显示按键提示。",
                                Reduce => "关闭过渡动画。系统开启减少动态效果时也会自动减弱。",
                                _ => "将鼠标移到页头时再显示图标与封面操作。",
                            },
                            13.,
                            MUTED,
                            false,
                        );
                        let slot = match c.action {
                            Start => 0,
                            Count => 1,
                            Keys => 2,
                            Reduce => 3,
                            _ => 4,
                        };
                        let t = self
                            .motion
                            .value(Track::Switch(slot), f32::from(c.selected));
                        f.fill(
                            Rect::new(r.x + r.w - 49., cy - 11., 40., 22.),
                            witchui::motion::color(0xb2bab5, a, t),
                            11.,
                        );
                        f.fill(
                            Rect::new(r.x + r.w - 47. + (18. * t).round(), cy - 9., 18., 18.),
                            SURFACE,
                            9.,
                        );
                    }
                    Color(n) => {
                        let t = COLORS[n];
                        bordered(
                            f,
                            r,
                            12.,
                            if c.selected { a } else { EDGE },
                            if c.selected || hot { t.tint } else { SURFACE },
                        );
                        f.fill(Rect::new(r.x + 11., cy - 10., 20., 20.), t.to, 10.);
                        text(f, r.x + 40., cy - 10., c.label, LABEL, BODY, c.selected);
                        if c.selected {
                            icon(f, Glyph::Check, r.x + 97., cy, a);
                        }
                    }
                    Cover(n) => {
                        bordered(
                            f,
                            r,
                            12.,
                            if c.selected { a } else { EDGE },
                            if hot || c.selected {
                                palette.tint
                            } else {
                                SURFACE
                            },
                        );
                        let thumb = Rect::new(r.x + 8., r.y + 8., r.w - 16., 52.);
                        if n == 0 {
                            f.fill(thumb, SOFT, 6.);
                            icon(f, Glyph::Close, r.x + r.w / 2., thumb.y + 26., MUTED);
                        } else {
                            page::scene(f, thumb, if n == 1 { 6 } else { 0 }, 50);
                        }
                        centered(
                            f,
                            Rect::new(r.x, r.y + 61., r.w, 32.),
                            c.label,
                            color,
                            c.selected,
                        );
                        if c.selected {
                            icon(f, Glyph::Check, r.x + 136., r.y + 77., a);
                        }
                    }
                    Width(_) | Size(_) => {
                        bordered(
                            f,
                            r,
                            11.,
                            if c.selected { a } else { EDGE },
                            if hot || c.selected {
                                palette.tint
                            } else {
                                SURFACE
                            },
                        );
                        centered(f, r, c.label, color, c.selected);
                    }
                    #[cfg(feature = "mdsync")]
                    CheckUpdates | Releases => {
                        let primary = matches!(c.action, CheckUpdates);
                        if primary {
                            capsule(f, r, hot, palette);
                        } else {
                            f.fill(r, if hot { palette.tint } else { palette.sidebar }, 12.);
                        }
                        centered(
                            f,
                            r,
                            if primary {
                                self.updates.label()
                            } else {
                                c.label
                            },
                            if primary { SURFACE } else { a },
                            true,
                        );
                    }
                    #[cfg(feature = "mdsync")]
                    AutoUpdates => {
                        if hot {
                            f.fill(r, palette.sidebar, 10.)
                        }
                        text(f, r.x + 6., r.y + 10., c.label, LABEL, INK, true);
                        text(
                            f,
                            r.x + 6.,
                            r.y + 36.,
                            "每天最多检查一次，仅在确认后下载。不上传笔记。",
                            13.,
                            MUTED,
                            false,
                        );
                        f.fill(
                            Rect::new(r.x + r.w - 49., cy - 11., 40., 22.),
                            if c.selected { a } else { 0xb2bab5 },
                            11.,
                        );
                        f.fill(
                            Rect::new(
                                r.x + r.w - if c.selected { 29. } else { 47. },
                                cy - 9.,
                                18.,
                                18.,
                            ),
                            SURFACE,
                            9.,
                        );
                    }
                    Backups => {
                        f.fill(r, if hot { palette.tint } else { palette.sidebar }, 12.);
                        icon(f, Glyph::Archive, r.x + 22., cy, a);
                        text(f, r.x + 46., cy - 10., c.label, LABEL, a, true);
                        icon(f, Glyph::Chevron, r.x + r.w - 22., cy, a);
                    }
                }
            }
            f.fill(Rect::new(x, y + 377., 502., 1.), EDGE, 0.);
            if page.failed {
                text(
                    f,
                    x,
                    y + 403.,
                    "设置保存失败，请检查目录权限。",
                    13.,
                    DANGER,
                    false,
                );
            } else {
                text(f, x, y + 403., "更改自动保存到本机", 12., MUTED, false);
            }
            Ok(())
        });
    }
}
