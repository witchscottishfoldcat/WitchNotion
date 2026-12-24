// One layout per popover, shared by hit testing, wheel and keyboard navigation.
use super::style::{BG, EDGE, Glyph, INK, MUTED as GRAY, card, icon, text};
use super::*;
use crate::model::Kind::{self, *};
const ROW: f32 = 46.;
const CAP: usize = 6;
const FLAGS: [u32; 6] = [1, 2, 32, 16, 4, 8];

fn detail(k: Kind, name: &str) -> (&'static str, &'static str) {
    if name == "引用页面" {
        return ("链接", "链接到工作空间中的页面");
    }
    match k {
        P => ("基础", "从一段普通文字开始"),
        H1 => ("基础", "大标题，划分主要章节"),
        H2 => ("基础", "中标题，组织段落"),
        Heading(_) => ("基础", "小标题，标注内容层次"),
        Tasks => ("列表", "可以勾选的任务"),
        Bullets => ("列表", "用项目符号整理要点"),
        Numbers => ("列表", "按顺序排列步骤"),
        Fold => ("列表", "展开或隐藏下级内容"),
        Quote => ("基础", "强调一段引文"),
        Code => ("高级", "支持多语言语法高亮"),
        Picture => ("媒体", "从本机选择图片"),
        Table => ("布局", "创建可以编辑的简单表格"),
        Rule => ("布局", "用横线分隔上下内容"),
        Columns(_) => ("布局", "在同一行并排放置内容"),
        Math => ("高级", "输入数学公式"),
    }
}
pub(super) fn glyph(f: &mut Frame<'_>, x: f32, y: f32, index: usize, selected: bool, color: usize) {
    let a = crate::icons::themed(index, selected, color);
    // The icon atlas is static and the drawing callback is synchronous.
    unsafe {
        f.surface().invoke(&mut witchui_core::raw::Draw {
            op: 3,
            text: a.bgra.as_ptr(),
            len: a.width as usize,
            flags: a.height,
            x,
            y,
            w: 17.,
            h: 17.,
            ..Default::default()
        })
    }
}
impl Workspace {
    fn slash_rect(&self, n: usize) -> Rect {
        let e = &self.editor.editor;
        let info = e.info;
        let h = 77. + ROW * n.clamp(1, CAP) as f32;
        let below = info.y + info.h + 7.;
        let y = if below + h <= self.view.height - 40. {
            below
        } else if info.y - h > 60. {
            info.y - h - 7.
        } else {
            below
        };
        let mut x = info.x;
        if y + h > self.view.height - 40. && x < self.view.width - 370. {
            x += 32.
        }
        Rect::new(
            x.clamp(self.gutter() + 8., self.view.width - 324.),
            (y + self.motion.popup()).clamp(54., self.view.height - 39. - h),
            314.,
            h,
        )
    }
    fn tool_rect(&self) -> Option<Rect> {
        let e = &self.editor.editor;
        let (_, mut y) = e.bubble(self.view.width, self.view.height)?;
        let info = e.info;
        if info.y + info.h < 50. || info.y > self.view.height - 35. {
            return None;
        }
        let (a, b) = e.d.bounds();
        let start = e
            .flow
            .lines
            .iter()
            .find(|l| l.block == a.b && l.cell == a.c);
        let end = e
            .flow
            .lines
            .iter()
            .find(|l| l.block == b.b && l.cell == b.c);
        if let (Some(start), Some(end)) = (start, end) {
            let below = end.area.y + end.area.h + 6.;
            let fits = below + 42. < self.view.height - 35.;
            if fits && (b.b + 1 == e.d.blocks.len() || start.area.y < 102.) {
                y = below
            } else if start.area.y >= 102. {
                y = start.area.y - 49.
            } else if fits {
                y = below
            }
        }
        Some(Rect::new(
            (info.x - 125.).clamp(self.gutter() + 6., self.view.width - 347.),
            (y + self.motion.popup()).clamp(52., self.view.height - 82.),
            338.,
            42.,
        ))
    }
    pub(super) fn floating_event(&mut self, event: Event<'_>) -> bool {
        if self.interaction.menu()
            || self.choosing()
            || self.rename.is_some()
            || self.menu.is_some()
        {
            return false;
        }
        let e = &self.editor.editor;
        if e.menu {
            let n = e.options().len();
            let b = self.slash_rect(n);
            let start = e.flow.start(e.choice, n);
            let e = &mut self.editor.editor;
            match event {
                Event::Scroll { delta, at, .. } if b.contains(at) => {
                    let next = start
                        .saturating_add_signed(delta.y.signum() as isize)
                        .min(n.saturating_sub(CAP));
                    e.flow.start = next;
                    e.choice = e
                        .choice
                        .clamp(next, (next + CAP - 1).min(n.saturating_sub(1)));
                    return true;
                }
                Event::Pointer { phase, at, .. } => {
                    if b.contains(at) {
                        let idx = ((at.y - b.y - 41.) / ROW).floor();
                        if idx >= 0. && (idx as usize) < CAP && start + (idx as usize) < n {
                            let index = start + idx as usize;
                            if phase == Pointer::Move {
                                e.choice = index;
                                e.flow.start = start
                            }
                            if phase == Pointer::Down {
                                e.choose(index)
                            }
                        }
                        return true;
                    }
                    if phase == Pointer::Down {
                        e.dismiss_query()
                    }
                }
                _ => (),
            }
            return false;
        }
        if let Event::Pointer { phase, at, .. } = event
            && !self.body_drag
            && let Some(b) = self.tool_rect()
            && b.contains(at)
        {
            self.header.mouse = Some(at);
            if phase == Pointer::Down {
                let slot = ((at.x - b.x - 6.) / 36.).floor() as usize;
                let e = &mut self.editor.editor;
                e.d.end_run();
                match slot {
                    0 => self.inline_turn(),
                    1..=6 => e.d.format(FLAGS[slot - 1]),
                    7 => self.inline_palette(),
                    _ => e.key(27, false),
                }
            }
            return true;
        }
        false
    }
    pub(super) fn draw_floating(&self, f: &mut Frame<'_>) {
        if self.interaction.menu()
            || self.choosing()
            || self.rename.is_some()
            || self.panel.is_some()
            || self.menu.is_some()
        {
            return;
        }
        let e = &self.editor.editor;
        if e.menu {
            let items = e.options();
            let n = items.len();
            let b = self.slash_rect(n);
            let start = e.flow.start(e.choice, n);
            let _ = f.plane(b, 0, |f| {
                card(f, b);
                let title = if e.language {
                    "选择代码语言"
                } else {
                    "插入内容块"
                };
                let filter = if e.query.is_empty() {
                    title.into()
                } else {
                    format!("搜索   /{}", e.query)
                };
                f.clipped(Rect::new(b.x + 12., b.y + 6., 231., 27.), |f| {
                    text(f, b.x + 16., b.y + 11., &filter, 13., INK, true)
                });
                text(
                    f,
                    b.x + 251.,
                    b.y + 11.,
                    &format!("{} / {n}", (e.choice + 1).min(n)),
                    12.,
                    GRAY,
                    false,
                );
                f.fill(Rect::new(b.x + 12., b.y + 37., b.w - 24., 1.), EDGE, 0.);
                for (row, &(kind, name)) in items.iter().skip(start).take(CAP).enumerate() {
                    let y = b.y + 41. + row as f32 * ROW;
                    let active = row + start == e.choice;
                    let (category, desc) = if e.language {
                        ("语言", "设置当前代码块的语言")
                    } else {
                        detail(kind, name)
                    };
                    if active {
                        f.fill(
                            Rect::new(b.x + 6., y, b.w - 14., 44.),
                            self.prefs.palette().tint,
                            8.,
                        )
                    }
                    f.fill(Rect::new(b.x + 14., y + 6., 32., 32.), EDGE, 7.);
                    f.fill(Rect::new(b.x + 15., y + 7., 30., 30.), 0xffffff, 6.);
                    glyph(
                        f,
                        b.x + 22.,
                        y + 14.,
                        if name == "引用页面" {
                            25
                        } else {
                            crate::icons::index(kind)
                        },
                        active,
                        self.prefs.color,
                    );
                    text(
                        f,
                        b.x + 58.,
                        y + 2.,
                        name,
                        14.,
                        if active { self.prefs.accent() } else { INK },
                        true,
                    );
                    text(f, b.x + 58., y + 23., desc, 12., GRAY, false);
                    text(f, b.x + 257., y + 13., category, 11., GRAY, false);
                }
                if n == 0 {
                    text(
                        f,
                        b.x + 16.,
                        b.y + 51.,
                        "未找到匹配项，回车按原文插入",
                        13.,
                        GRAY,
                        false,
                    )
                }
                if n > CAP {
                    let len = ROW * CAP as f32;
                    f.fill(
                        Rect::new(
                            b.x + b.w - 6.,
                            b.y + 41. + len * start as f32 / n as f32,
                            3.,
                            len * CAP as f32 / n as f32,
                        ),
                        0xb1bfae,
                        1.5,
                    )
                }
                let y = b.y + b.h - 19.;
                f.fill(Rect::new(b.x + 14., y - 16., b.w - 28., 1.), EDGE, 0.);
                for (right, key, name) in [
                    (48., "↑ ↓", "选择"),
                    (143., "↵", "插入"),
                    (249., "Esc", "退出"),
                ] {
                    style::keycap(f, b.x + right, y, key, false);
                    text(f, b.x + right + 7., y - 9., name, 12., GRAY, false);
                }
                Ok(())
            });
        } else if let Some(b) = self.tool_rect() {
            let _ = f.plane(b, 0, |f| {
                card(f, b);
                let flags = e.d.selection_flags();
                for i in 0..9 {
                    let x = b.x + 6. + i as f32 * 36.;
                    let hot = self
                        .header
                        .mouse
                        .is_some_and(|p| Rect::new(x, b.y + 3., 36., 36.).contains(p));
                    let active = (1..=6).contains(&i) && flags & FLAGS[i - 1] != 0;
                    if hot || active {
                        f.fill(
                            Rect::new(x + 1., b.y + 5., 33., 32.),
                            if active {
                                self.prefs.palette().tint
                            } else {
                                BG
                            },
                            6.,
                        )
                    }
                    match i {
                        0 => icon(f, Glyph::Type, x + 18., b.y + 21., INK),
                        1..=5 => glyph(f, x + 9., b.y + 13., i - 1, active, self.prefs.color),
                        6 => {
                            f.fill(Rect::new(x + 8., b.y + 12., 19., 19.), 0xffe7a8, 4.);
                            text(f, x + 12., b.y + 11., "H", 13., INK, true)
                        }
                        7 => icon(f, Glyph::Color, x + 18., b.y + 21., INK),
                        _ => icon(f, Glyph::Link, x + 18., b.y + 21., INK),
                    }
                }
                Ok(())
            });
        }
    }
}
