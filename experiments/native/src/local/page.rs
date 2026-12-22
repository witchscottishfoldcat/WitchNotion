// Page decoration is independent of the document undo stack and block indices.
use super::style::{Glyph, INK, MUTED, TITLE, icon, text};
use super::*;
use crate::model::{Asset, byte};
use sidebar::stamp;
use std::rc::Rc;
use unicode_segmentation::UnicodeSegmentation;
use witchui::graphics::{Color, FillRule, Paint, Path, PathBuilder, Stop};
const SKY: f32 = 152.;
const ICONS: &[&str] = &[
    "📘", "📓", "📝", "📌", "📂", "📚", "📅", "🗂️", "🏠", "💡", "🚀", "🎯", "🧩", "🛠️", "💻", "🎨",
    "☕", "🌿", "🌙", "☀️", "🌊", "🌱", "🌻", "🏔️", "🧭", "🪐", "🍀", "🌈", "🔥", "💎", "⭐", "🔖",
];
// Sky, horizon, sun, distant ridge, near ridge, foreground.
const PALETTES: [[u32; 6]; 6] = [
    [0x789bdd, 0xffddc4, 0xfff1c2, 0x9da8d8, 0x667fc3, 0x284e92],
    [0x9adad6, 0xffeac1, 0xfffcde, 0x74b6ac, 0x3b8f87, 0x16555c],
    [0xf59685, 0xffe1ab, 0xfff2be, 0xe59370, 0xb25b58, 0x713f56],
    [0x252b67, 0xbc90c9, 0xffecdc, 0x6965a7, 0x45437d, 0x1e234c],
    [0xddc8ff, 0xfbe5f0, 0xffffff, 0xbaa4de, 0x9277c7, 0x56468b],
    [0x8fbee6, 0xe2f8ff, 0xffffff, 0x94b8ca, 0x568ba9, 0x235371],
];
#[derive(Default)]
pub(super) struct Header {
    pub(super) picker: Option<bool>,
    pub(super) mouse: Option<Point>,
    upload: Option<Id>,
    drag: Option<(f32, u8)>,
    anchor: Option<usize>,
    hit: Option<(f32, bool)>,
    offset: f32,
    photo: Option<Rc<Asset>>,
}
// The two colour fields and dot motifs are drawn once into the cached cover.
// Use the same scene for its thumbnail. Never decode the original artwork on scroll.
fn witchcat(f: &mut Frame<'_>, r: Rect, crop: u8) {
    let shift = (crop as f32 - 50.) / 100.;
    let p = |x: f32, y: f32| Point {
        x: r.x + x * r.w,
        y: r.y + y * r.h,
    };
    f.clipped(r, |f| {
        let colors = [
            Stop::new(0., Color::rgb(0xf7fce6)),
            Stop::new(1., Color::rgb(0xe2f9ee)),
        ];
        let _ = f.fill_path(
            &Path::rectangle(r),
            Paint::Linear {
                start: p(0., 0.),
                end: p(1., 0.),
                stops: &colors,
            },
            FillRule::NonZero,
        );
        for (x, y, w, h, c1, c2) in [
            (-0.13, 0.30, 0.52, 1.65, 0xb6e659, 0x6dce8b),
            (0.65, -1.15, 0.50, 1.96, 0x70d599, 0xbfe854),
        ] {
            let stops = [Stop::new(0., Color::rgb(c1)), Stop::new(1., Color::rgb(c2))];
            let at = p(x, y + shift * 0.35);
            let _ = f.fill_path(
                &Path::ellipse(Rect::new(at.x, at.y, r.w * w, r.h * h)),
                Paint::Linear {
                    start: p(x, 0.),
                    end: p(x + w, 1.),
                    stops: &stops,
                },
                FillRule::NonZero,
            );
        }
        let step = r.h * 0.115;
        let mut dots = PathBuilder::new();
        for (x, y) in [(0.24, 0.08), (0.68, 0.60)] {
            let at = p(x, y);
            for col in 0..6 {
                for row in 0..4 {
                    let pt = Point {
                        x: at.x + step * col as f32,
                        y: at.y + step * row as f32,
                    };
                    let d = r.h * 0.009;
                    dots.move_to(Point {
                        x: pt.x + d,
                        y: pt.y,
                    })
                    .arc(pt, d, d, 0., std::f32::consts::TAU)
                    .close();
                }
            }
        }
        let _ = f.fill_path(&dots.finish(), 0xc1df99u32, FillRule::NonZero);
        for (x, y, s, color) in [
            (0.13, 0.62, 0.09, 0xffffff),
            (0.37, 0.66, 0.05, 0xf6c348),
            (0.62, 0.25, 0.055, 0x85c54b),
            (0.88, 0.32, 0.085, 0xffffff),
        ] {
            let pt = p(x, y);
            let q = |dx: f32, dy: f32| Point {
                x: pt.x + r.h * s * dx,
                y: pt.y + r.h * s * dy,
            };
            let mut star = PathBuilder::new();
            star.move_to(q(0., -1.))
                .quad_to(q(0.15, -0.15), q(1., 0.))
                .quad_to(q(0.15, 0.15), q(0., 1.))
                .quad_to(q(-0.15, 0.15), q(-1., 0.))
                .quad_to(q(-0.15, -0.15), q(0., -1.))
                .close();
            let _ = f.fill_path(&star.finish(), Color::rgb(color), FillRule::NonZero);
        }
        let h = r.h * 0.96;
        style::cover_art(
            f,
            Rect::new(
                r.x + r.w * 0.5 - h * 0.75,
                r.y + r.h * 0.02 + shift * r.h * 0.1,
                h * 1.5,
                h,
            ),
        );
    });
}
pub(super) fn scene(f: &mut Frame<'_>, r: Rect, style: usize, crop: u8) {
    if style == 6 {
        return witchcat(f, r, crop);
    }
    let pal = PALETTES[style % PALETTES.len()];
    let stops = [
        Stop::new(0., Color::rgb(pal[0])),
        Stop::new(0.8, Color::rgb(pal[1])),
    ];
    let start = Point { x: r.x, y: r.y };
    let _ = f.fill_path(
        &Path::rectangle(r),
        Paint::Linear {
            start,
            end: Point {
                x: r.x,
                y: r.y + r.h,
            },
            stops: &stops,
        },
        FillRule::NonZero,
    );
    let dx = if style.is_multiple_of(2) { 0.74 } else { 0.26 };
    let shift = (50. - crop as f32) * 0.003;
    let sun = Point {
        x: r.x + r.w * dx,
        y: r.y + r.h * (0.4 + shift),
    };
    let radius = r.h * 0.19;
    f.fill(
        Rect::new(sun.x - radius, sun.y - radius, radius * 2., radius * 2.),
        pal[2],
        radius,
    );
    for layer in 0..3 {
        let mut path = PathBuilder::new();
        let scale = |x: f32, y: f32| Point {
            x: r.x + x * r.w,
            y: r.y + r.h * y,
        };
        path.move_to(scale(0., 1.));
        for k in 0..=84 {
            let x = k as f32 / 84.;
            let phase = layer as f32 * 2.6 + style as f32 * 1.8;
            let y = 0.51
                + 0.175 * layer as f32
                + shift
                + 0.11 * (x * 8. + phase).sin()
                + 0.052 * (x * 19. + phase * 2.).sin()
                + 0.015 * (x * 90. + phase).cos();
            path.line_to(scale(x, y));
        }
        path.line_to(scale(1., 1.)).close();
        let _ = f.fill_path(
            &path.finish(),
            Color::rgb(pal[3 + layer]),
            FillRule::NonZero,
        );
    }
    if r.w > 300. {
        for (x, y) in [(0.43, 0.24), (0.46, 0.29), (0.48, 0.20)] {
            let a = r.x + r.w * x;
            let b = r.y + r.h * (y + shift);
            f.line(
                Point { x: a - 5., y: b },
                Point { x: a, y: b + 3. },
                1.4,
                pal[5],
            );
            f.line(
                Point { x: a, y: b + 3. },
                Point {
                    x: a + 6.,
                    y: b - 1.,
                },
                1.4,
                pal[5],
            );
        }
    }
}
fn photo(f: &mut Frame<'_>, r: Rect, a: &Asset, crop: u8) {
    let scale = (r.w / a.width as f32).max(r.h / a.height as f32);
    let w = a.width as f32 * scale;
    let h = a.height as f32 * scale;
    f.clipped(r, |f| unsafe {
        // Immutable premultiplied BGRA stays pinned for the synchronous draw.
        f.surface().invoke(&mut witchui_core::raw::Draw {
            op: 3,
            x: r.x + (r.w - w) / 2.,
            y: r.y + (r.h - h) * crop as f32 / 100.,
            w,
            h,
            text: a.bgra.as_ptr(),
            len: a.width as usize,
            flags: a.height,
            ..Default::default()
        })
    });
}
fn decoration_buttons(r: Rect, has: bool) -> [Rect; 2] {
    let x = r.x + if has { 80. } else { 0. };
    [
        Rect::new(x, r.y - 32., 96., 30.),
        Rect::new(x + 98., r.y - 32., 96., 30.),
    ]
}
impl Workspace {
    pub(super) fn title_rect(&self) -> Rect {
        let (x, end) = self.body();
        let d = &self.editor.editor.d;
        Rect::new(x, 84. + d.inset - d.scroll.round() - 68., end - x, 51.)
    }
    fn banner(&self) -> Rect {
        Rect::new(
            self.gutter(),
            50. - self.editor.editor.d.scroll.round(),
            self.view.width - self.gutter(),
            SKY,
        )
    }
    fn picker_rect(&self, icons: bool) -> Rect {
        let r = self.title_rect();
        Rect::new(
            r.x.min(self.view.width - 416.),
            (r.y - 4. + self.motion.popup()).clamp(54., self.view.height - 355.),
            400.,
            if icons { 264. } else { 306. },
        )
    }
    fn decorate(&mut self, icon: bool, key: String) {
        let p = self.tree.edit(self.tree.active);
        if icon {
            p.icon = key
        } else {
            p.cover = key;
            p.crop = 50;
            self.header.photo = None
        }
        self.editor.editor.d.inset = p.inset();
        self.editor.editor.d.scroll = 0.;
        self.header.picker = None;
        self.remember()
    }
    fn pick_at(&mut self, icons: bool, at: Point) {
        let b = self.picker_rect(icons);
        let x = at.x - b.x;
        let y = at.y - b.y;
        self.header.picker = None;
        if !b.contains(at) {
            return;
        }
        if y < 44. {
            if x > 314. {
                self.decorate(icons, String::new())
            }
            return;
        }
        if icons {
            let i = ((y - 46.) / 48.).floor() as isize * 8 + ((x - 8.) / 48.).floor() as isize;
            if (8. ..392.).contains(&x)
                && (46. ..238.).contains(&y)
                && let Some(icon) = ICONS.get(i as usize)
            {
                self.decorate(true, icon.to_string())
            }
        } else if (246. ..291.).contains(&y) && (14. ..192.).contains(&x) {
            self.decorate(false, "scene-6".into());
        } else if (246. ..291.).contains(&y) && (200. ..386.).contains(&x) {
            if self.window.is_some_and(|w| w.pick_image()) {
                self.header.upload = Some(self.tree.active)
            }
        } else if (14. ..386.).contains(&x) {
            let i = ((y - 46.) / 66.).floor() as isize * 2 + ((x - 14.) / 186.).floor() as isize;
            if (0..6).contains(&i) {
                self.decorate(false, format!("scene-{i}"))
            }
        }
    }
    pub(super) fn import_cover(&mut self, path: &str) -> io::Result<()> {
        use std::io::Read;
        let file = std::fs::File::open(path)?;
        if !file.metadata()?.is_file() {
            return Err(io::Error::other("请选择本地图片"));
        }
        let mut bytes = Vec::new();
        file.take(32 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
        let id = self.editor.editor.media.store(&bytes)?;
        self.decorate(false, id);
        Ok(())
    }
    pub(super) fn page_event(&mut self, event: Event<'_>) -> bool {
        if let Event::OpenFile(path) = event
            && self.header.upload.take() == Some(self.tree.active)
        {
            if let Err(err) = self.import_cover(path) {
                self.notice(err.to_string())
            }
            return true;
        }
        if matches!(
            event,
            Event::Focus(false)
                | Event::Closing
                | Event::Pointer {
                    phase: Pointer::Cancel,
                    ..
                }
        ) {
            if self.header.drag.take().is_some() {
                self.remember()
            }
            self.header.anchor = None;
            self.header.picker = None;
            return false;
        }
        if let Event::Pointer { at, phase, .. } = event {
            self.header.mouse = if phase == Pointer::Leave {
                None
            } else {
                Some(at)
            };
            if phase == Pointer::Down {
                self.header.upload = None
            }
        }
        if let Some(icons) = self.header.picker {
            match event {
                Event::Pointer {
                    phase: Pointer::Down,
                    at,
                    ..
                } => self.pick_at(icons, at),
                Event::Key {
                    pressed: true,
                    key: Key::Escape,
                    ..
                } => self.header.picker = None,
                Event::Resize(_) | Event::Focus(_) => return false,
                _ => (),
            }
            return true;
        }
        if !self.editor.editor.parents.is_empty()
            || self.interaction.menu()
            || self.menu.is_some()
            || self.body_drag
            || self.pressed.is_some()
        {
            return false;
        }
        let Event::Pointer { phase, at, .. } = event else {
            return false;
        };
        if let Some((y, start)) = self.header.drag {
            if phase == Pointer::Drag {
                self.tree.edit(self.tree.active).crop =
                    (start as f32 + (y - at.y) * 0.65).clamp(0., 100.) as u8;
            }
            if phase == Pointer::Up {
                self.header.drag = None;
                self.remember()
            }
            return true;
        }
        let r = self.title_rect();
        if self.rename.is_some() && phase == Pointer::Drag && self.header.anchor.is_some() {
            self.header.hit = Some((at.x, true));
            return true;
        }
        if phase == Pointer::Up {
            self.header.anchor = None
        }
        if at.y < 50. || at.x < self.gutter() || at.x >= self.view.width - 14. || at.y >= r.y + 60.
        {
            return false;
        }
        if phase != Pointer::Down {
            return matches!(phase, Pointer::Move);
        }
        if r.contains(at) {
            if self.rename.is_none() {
                self.editor.editor.finish();
                self.rename(self.tree.active);
                self.header.offset = 0.;
            }
            self.header.hit = Some((at.x, false));
            return true;
        }
        self.end_title(false);
        let p = self.tree.page(self.tree.active);
        let icon = Rect::new(r.x - 3., r.y - 77., 76., 76.);
        let [add, cover] = decoration_buttons(r, !p.icon.is_empty());
        if (!p.icon.is_empty() && icon.contains(at)) || add.contains(at) {
            self.header.picker = Some(true)
        } else if cover.contains(at) {
            self.header.picker = Some(false)
        } else if !p.cover.is_empty() && self.banner().contains(at) {
            self.header.drag = Some((at.y, p.crop))
        }
        true
    }
    pub(super) fn choosing(&self) -> bool {
        self.header.picker.is_some()
    }
    pub(super) fn prepare_page(&mut self, f: &Frame<'_>) {
        let page = self.tree.page(self.tree.active);
        if self.editor.editor.parents.is_empty() {
            self.editor.editor.d.inset = page.inset();
            if self.banner().y + SKY <= 50. && self.header.photo.take().is_some() {
                self.editor.editor.media.trim()
            }
            if !page.cover.is_empty()
                && !page.cover.starts_with("scene-")
                && self.banner().y + SKY > 50.
                && self.header.photo.is_none()
            {
                self.header.photo = self.editor.editor.media.get(&page.cover)
            }
        }
        let r = self.title_rect();
        if let Some((_, _, input)) = &mut self.rename {
            let style = Text::new(TITLE, INK).bold();
            if let Some((x, extend)) = self.header.hit.take() {
                let u = f.text_hit(input.value(), style, x - r.x + self.header.offset);
                let n = input.value()[..byte(input.value(), u as u32)]
                    .graphemes(true)
                    .count();
                if !extend {
                    self.header.anchor = Some(n)
                }
                input.select_chars(self.header.anchor.unwrap_or(n), n);
            }
            let state = input.text_state();
            let pos = byte(&state.value, state.selected.end as u32);
            let caret = f.text_width(&state.value[..pos], style);
            let max = (f.text_width(&state.value, style) - r.w + 5.).max(0.);
            self.header.offset = self
                .header
                .offset
                .clamp((caret - r.w + 4.).max(0.).min(max), caret.min(max));
        }
    }
    pub(super) fn draw_page(&self, f: &mut Frame<'_>) {
        let e = &self.editor.editor;
        if !e.parents.is_empty() {
            return;
        }
        let p = self.tree.page(self.tree.active);
        let cover = self.banner();
        if !p.cover.is_empty() && cover.y + SKY > 50. {
            let top = cover.y.max(50.);
            let crop = Rect::new(cover.x, top, cover.w, cover.y + SKY - top);
            let _ = f.row_plane(cover, crop, stamp((81, &p.cover, p.crop)), |f| {
                if let Some(img) = &self.header.photo {
                    photo(f, cover, img, p.crop)
                } else if let Some(index) =
                    p.cover.strip_prefix("scene-").and_then(|s| s.parse().ok())
                {
                    scene(f, cover, index, p.crop)
                }
                Ok(())
            });
        }
        let r = self.title_rect();
        if r.y + r.h < 50. {
            return;
        }
        let has = !p.icon.is_empty();
        let top = (r.y - if has { 80. } else { 36. }).max(50.);
        let band = Rect::new(r.x - 6., top, r.w + 12., r.y + r.h - top);
        let hot = self
            .header
            .mouse
            .is_some_and(|q| q.x > self.gutter() && q.y >= 50. && q.y < r.y + 65.);
        let buttons = decoration_buttons(r, has);
        let hovered = self
            .header
            .mouse
            .and_then(|q| buttons.iter().position(|b| b.contains(q)));
        let key = if self.rename.is_some() {
            0
        } else {
            stamp((
                82,
                &p.name,
                &p.icon,
                &p.cover,
                hot,
                hovered,
                self.prefs.minimal_header,
                self.prefs.color,
                r.y.to_bits(),
            ))
        };
        let _ = f.plane(band, key, |f| {
            if has {
                text(f, r.x, r.y - 78., &p.icon, 56., INK, false)
            }
            if hot || (!self.prefs.minimal_header && (!has || p.cover.is_empty())) {
                for (i, b) in buttons.into_iter().enumerate() {
                    let active = hovered == Some(i);
                    if active {
                        f.fill(b, style::BG, style::ROW_RADIUS);
                    }
                    let color = if active { self.prefs.accent() } else { MUTED };
                    let (g, caption) = if i == 0 {
                        (Glyph::Smile, if has { "更换图标" } else { "添加图标" })
                    } else {
                        (
                            Glyph::Image,
                            if p.cover.is_empty() {
                                "添加封面"
                            } else {
                                "更换封面"
                            },
                        )
                    };
                    icon(f, g, b.x + 12., b.y + 15., color);
                    text(f, b.x + 27., b.y + 5., caption, 13., color, false);
                }
                if hot && !p.cover.is_empty() && r.w > 400. {
                    text(
                        f,
                        buttons[1].x + 112.,
                        r.y - 26.,
                        "拖动封面调整位置",
                        12.,
                        MUTED,
                        false,
                    )
                }
            }
            let style = Text::new(TITLE, INK).bold();
            if let Some((_, _, input)) = &self.rename {
                let st = input.text_state();
                let x = r.x - self.header.offset;
                let at = |i: usize| x + f.text_width(&st.value[..byte(&st.value, i as u32)], style);
                let a = at(st.selected.start);
                let b = at(st.selected.end);
                let mark = st.marked.map(|m| (at(m.start), at(m.end)));
                f.clipped(r, |f| {
                    if b > a {
                        f.fill(
                            Rect::new(a, r.y + 3., b - a, 43.),
                            self.prefs.palette().tint,
                            2.,
                        )
                    }
                    if st.value.is_empty() {
                        text(f, r.x, r.y, "无标题", TITLE, 0x9da89b, true)
                    } else {
                        text(f, x, r.y, &st.value, TITLE, INK, true)
                    }
                    if let Some((m, n)) = mark {
                        f.fill(Rect::new(m, r.y + 43., n - m, 2.), self.prefs.accent(), 0.)
                    }
                    let caret = Rect::new(b, r.y + 5., 2., 38.);
                    f.fill(caret, self.prefs.accent(), 0.);
                    f.caret(caret)
                })
            } else {
                let title = sidebar::trim(f, p.title(), r.w - 4., 34.);
                text(
                    f,
                    r.x,
                    r.y,
                    &title,
                    TITLE,
                    if p.name.trim().is_empty() {
                        0x9da89b
                    } else {
                        INK
                    },
                    true,
                )
            }
            Ok(())
        });
    }
    pub(super) fn draw_picker(&self, f: &mut Frame<'_>) {
        let Some(icons) = self.header.picker else {
            return;
        };
        let r = self.picker_rect(icons);
        let _ = f.plane(r, 0, |f| {
            style::card(f, r);
            f.fill(
                Rect::new(r.x + 16., r.y + 40., r.w - 32., 1.),
                style::EDGE,
                0.,
            );
            text(
                f,
                r.x + 18.,
                r.y + 12.,
                if icons {
                    "页面图标"
                } else {
                    "封面图库"
                },
                15.,
                INK,
                true,
            );
            text(f, r.x + 331., r.y + 13., "移除", 13., style::DANGER, false);
            if icons {
                for (i, icon) in ICONS.iter().enumerate() {
                    let x = r.x + 8. + (i % 8) as f32 * 48.;
                    let y = r.y + 46. + (i / 8) as f32 * 48.;
                    if self
                        .header
                        .mouse
                        .is_some_and(|p| Rect::new(x, y, 48., 48.).contains(p))
                    {
                        f.fill(Rect::new(x, y, 46., 46.), self.prefs.palette().tint, 9.)
                    }
                    text(f, x + 6., y + 4., icon, 28., INK, false)
                }
            } else {
                for i in 0..6 {
                    let tile = Rect::new(
                        r.x + 14. + 186. * (i % 2) as f32,
                        r.y + 46. + 66. * (i / 2) as f32,
                        178.,
                        58.,
                    );
                    scene(f, tile, i, 50);
                }
                scene(f, Rect::new(r.x + 14., r.y + 246., 178., 45.), 6, 50);
                let upload = Rect::new(r.x + 200., r.y + 246., 178., 45.);
                style::bordered(f, upload, style::BUTTON_RADIUS, style::EDGE, style::SOFT);
                icon(f, Glyph::Image, r.x + 229., r.y + 268., self.prefs.accent());
                text(
                    f,
                    r.x + 246.,
                    r.y + 258.,
                    "从电脑选择图片",
                    14.,
                    self.prefs.accent(),
                    false,
                );
            }
            Ok(())
        });
    }
}
