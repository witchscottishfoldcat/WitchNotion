// Shared native controls. Coordinates are logical points, icons use a 16pt
// centre-aligned grid. No web fonts, animated shadows or additional layers.
use super::*;
use witchui::graphics::{Cap, Join, Path, PathBuilder, Stroke};

pub(super) const INK: u32 = 0x27312c;
pub(super) const BODY: u32 = 0x364139;
pub(super) const MUTED: u32 = 0x606d63;
pub(super) const ICON: u32 = 0x607167;
pub(super) const ACCENT: u32 = 0x367c26;
pub(super) const EDGE: u32 = 0xdce4da;
pub(super) const BG: u32 = 0xf5f7f3;
pub(super) const SURFACE: u32 = 0xffffff;
pub(super) const HOT: u32 = 0xe8eee5;
pub(super) const TINT: u32 = 0xe3f3d4;
pub(super) const SOFT: u32 = 0xf9faf7;
pub(super) const DANGER: u32 = 0xbc3f46;
pub(super) const ALERT: u32 = 0xffedef;
pub(super) const ROW_RADIUS: f32 = 12.;
pub(super) const BUTTON_RADIUS: f32 = 16.;
pub(super) const LABEL: f32 = 14.;
pub(super) const SMALL: f32 = 12.;
pub(super) const TITLE: f32 = 32.;
pub(super) const PAD: f32 = 16.;

pub(super) fn theme() -> Theme {
    Theme {
        ink: BODY,
        muted: MUTED,
        border: EDGE,
        surface: SURFACE,
        hover: HOT,
        accent: ACCENT,
        pressed: 0x285e24,
        tint: TINT,
    }
}

pub(super) fn bordered(f: &mut Frame<'_>, r: Rect, radius: f32, border: u32, bg: u32) {
    f.fill(r, border, radius);
    f.fill(
        Rect::new(r.x + 1., r.y + 1., r.w - 2., r.h - 2.),
        bg,
        radius - 1.,
    );
}
pub(super) fn card(f: &mut Frame<'_>, r: Rect) {
    bordered(f, r, 16., EDGE, SURFACE)
}
pub(super) fn text(f: &mut Frame<'_>, x: f32, y: f32, s: &str, size: f32, color: u32, bold: bool) {
    f.label(Point { x, y }, 1e6, s, Text { size, color, bold })
}
// Align the right edge for both the macOS and Windows spellings.
pub(super) fn keycap(f: &mut Frame<'_>, right: f32, cy: f32, s: &str, hot: bool) {
    let style = Text::new(SMALL, MUTED);
    let w = f.text_width(s, style).ceil();
    let x = right - 5. - w;
    f.fill(
        Rect::new(x - 5., cy - 10., w + 10., 20.),
        if hot { TINT } else { 0xeaf0e7 },
        5.,
    );
    f.label(Point { x, y: cy - 9. }, w + 2., s, style);
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Glyph {
    Settings,
    Keyboard,
    Brush,
    Search,
    Page,
    Image,
    Archive,
    Trash,
    Smile,
    Pen,
    Copy,
    Up,
    Down,
    Left,
    Right,
    Plus,
    Close,
    Link,
    External,
    Type,
    Color,
    Menu,
    Back,
    Undo,
    Redo,
    Sidebar,
    Check,
    Chevron,
}
pub(super) fn icon(f: &mut Frame<'_>, kind: Glyph, x: f32, y: f32, color: u32) {
    use Glyph::*;
    let p = |a: f32, b: f32| Point { x: x + a, y: y + b };
    let stroke = Stroke {
        cap: Cap::Round,
        join: Join::Round,
        ..Stroke::new(1.5)
    };
    let mut path = PathBuilder::new();
    let mut lines = |points: &[(f32, f32)]| {
        let Some((&(sx, sy), rest)) = points.split_first() else {
            return;
        };
        path.move_to(p(sx, sy));
        for &(dx, dy) in rest {
            path.line_to(p(dx, dy));
        }
    };
    match kind {
        Settings => {
            for (v, a) in [(-5., -2.), (0., 3.), (5., -1.)] {
                lines(&[(-7., v), (a - 2., v)]);
                lines(&[(a + 2., v), (7., v)]);
                let _ = f.stroke_path(
                    &Path::ellipse(Rect::new(x + a - 1.8, y + v - 1.8, 3.6, 3.6)),
                    color,
                    stroke,
                );
            }
        }
        Keyboard => {
            lines(&[(-8., -5.5), (8., -5.5), (8., 5.5), (-8., 5.5), (-8., -5.5)]);
            for a in [-5., -1.7, 1.7, 5.] {
                lines(&[(a, -2.), (a, -1.5)]);
            }
            lines(&[(-4., 2.), (4., 2.)]);
        }
        Brush => {
            lines(&[(0., 3.), (-3., 0.), (5., -7.), (7., -5.), (0., 3.)]);
            path.move_to(p(-1., 4.))
                .quad_to(p(-2., 8.), p(-7., 7.))
                .quad_to(p(-5., 6.), p(-5., 4.))
                .quad_to(p(-4., 0.), p(-1., 4.));
        }
        Search | Smile => {
            let (u, r) = if kind == Search {
                (-1.5, 5.8)
            } else {
                (0., 7.)
            };
            let _ = f.stroke_path(
                &Path::ellipse(Rect::new(x + u - r, y + u - r, 2. * r, 2. * r)),
                color,
                stroke,
            );
            if kind == Search {
                lines(&[(3., 3.), (7., 7.)]);
            } else {
                for a in [-2.6, 2.6] {
                    f.fill(Rect::new(x + a - 0.85, y - 2.6, 1.7, 1.7), color, 0.85);
                }
                path.move_to(p(-3., 1.5)).quad_to(p(0., 5.), p(3., 1.5));
            }
        }
        Page => {
            lines(&[
                (-6., -7.5),
                (2., -7.5),
                (6., -3.5),
                (6., 7.5),
                (-6., 7.5),
                (-6., -7.5),
            ]);
            lines(&[(1.5, -7.), (1.5, -3.), (5.5, -3.)]);
            lines(&[(-3., 0.), (3., 0.)]);
            lines(&[(-3., 3.5), (1., 3.5)]);
        }
        Image | Sidebar => {
            let mut frame = PathBuilder::new();
            frame
                .move_to(p(-5., -6.5))
                .line_to(p(5., -6.5))
                .quad_to(p(7.5, -6.5), p(7.5, -4.))
                .line_to(p(7.5, 4.))
                .quad_to(p(7.5, 6.5), p(5., 6.5))
                .line_to(p(-5., 6.5))
                .quad_to(p(-7.5, 6.5), p(-7.5, 4.))
                .line_to(p(-7.5, -4.))
                .quad_to(p(-7.5, -6.5), p(-5., -6.5))
                .close();
            let _ = f.stroke_path(&frame.finish(), color, stroke);
            if kind == Sidebar {
                lines(&[(-2.5, -6.), (-2.5, 6.)]);
            } else {
                f.fill(Rect::new(x - 5., y - 4., 2.6, 2.6), color, 1.3);
                lines(&[(-6., 5.5), (-2., 1.5), (0., 3.5), (4., -1.), (7., 2.)]);
            }
        }
        Archive => {
            lines(&[
                (-7.5, -6.5),
                (7.5, -6.5),
                (7.5, -3.),
                (-7.5, -3.),
                (-7.5, -6.5),
            ]);
            lines(&[(-6., -3.), (-6., 6.5), (6., 6.5), (6., -3.)]);
            lines(&[(-2., 0.5), (2., 0.5)]);
        }
        Trash => {
            lines(&[(-7., -4.5), (7., -4.5)]);
            lines(&[(-3., -5.), (-2., -7.), (2., -7.), (3., -5.)]);
            lines(&[(-5.5, -4.), (-4.5, 7.), (4.5, 7.), (5.5, -4.)]);
            for a in [-1.7, 1.7] {
                lines(&[(a, -1.5), (a, 4.)]);
            }
        }
        Copy => {
            lines(&[(-3., -3.), (7., -3.), (7., 7.), (-3., 7.), (-3., -3.)]);
            lines(&[(-7., 3.), (-7., -7.), (3., -7.)]);
        }
        Pen => {
            lines(&[
                (-6.5, 6.5),
                (-5.5, 2.5),
                (3.5, -6.5),
                (6.5, -3.5),
                (-2.5, 5.5),
                (-6.5, 6.5),
            ]);
            lines(&[(1., -4.), (4., -1.)]);
        }
        Up | Down => {
            let d = if kind == Up { -1. } else { 1. };
            lines(&[(0., -6. * d), (0., 6. * d)]);
            lines(&[(-5., d), (0., 6. * d), (5., d)]);
        }
        Left | Right | Back => {
            let d = if kind == Right { 1. } else { -1. };
            lines(&[(d, -4.5), (6. * d, 0.), (d, 4.5)]);
            lines(&[(6. * d, 0.), (-6. * d, 0.)]);
            if kind == Back {
                lines(&[(6., 0.), (6., 5.)]);
            }
        }
        Plus => {
            lines(&[(-6., 0.), (6., 0.)]);
            lines(&[(0., -6.), (0., 6.)]);
        }
        Close => {
            lines(&[(-4.5, -4.5), (4.5, 4.5)]);
            lines(&[(-4.5, 4.5), (4.5, -4.5)]);
        }
        External => {
            lines(&[(-5., 5.), (5., -5.)]);
            lines(&[(-3., -5.), (5., -5.), (5., 3.)]);
        }
        Link => {
            for d in [-1., 1.] {
                path.move_to(p(-d, -4. * d))
                    .line_to(p(1. * d, -6. * d))
                    .cubic_to(p(4.5 * d, -9.5 * d), p(9.5 * d, -4.5 * d), p(6. * d, -d))
                    .line_to(p(4. * d, d));
            }
            path.move_to(p(-3., 3.)).line_to(p(3., -3.));
        }
        Type => {
            lines(&[(-6., -3.), (-6., -6.), (6., -6.), (6., -3.)]);
            lines(&[(0., -6.), (0., 6.)]);
            lines(&[(-3., 6.), (3., 6.)]);
        }
        Color => {
            lines(&[(-5., 3.), (0., -7.), (5., 3.)]);
            lines(&[(-3., 0.), (3., 0.)]);
            f.fill(Rect::new(x - 7., y + 5., 14., 2.5), ACCENT, 1.);
        }
        Menu => {
            for d in [-5., 0., 5.] {
                f.fill(Rect::new(x + d - 1.25, y - 1.25, 2.5, 2.5), color, 1.25);
            }
            return;
        }
        Undo | Redo => {
            let d = if kind == Undo { 1. } else { -1. };
            lines(&[(-3. * d, -7.), (-7.5 * d, -2.5), (-3. * d, 2.)]);
            path.move_to(p(-7. * d, -2.5))
                .line_to(p(2.5 * d, -2.5))
                .cubic_to(p(9.5 * d, -2.5), p(9.5 * d, 6.), p(2.5 * d, 6.))
                .line_to(p(-1.5 * d, 6.));
        }
        Check => lines(&[(-5.5, 0.), (-1.5, 4.), (6., -4.)]),
        Chevron => lines(&[(-2., -4.), (2., 0.), (-2., 4.)]),
    }
    let _ = f.stroke_path(&path.finish(), color, stroke);
}

pub(super) fn capsule(f: &mut Frame<'_>, r: Rect, hot: bool, palette: settings::Palette) {
    use witchui::graphics::{Color, FillRule, Paint, Stop};
    let radius = r.h * 0.5;
    let x = r.x + radius;
    let x2 = r.x + r.w - radius;
    let cy = r.y + radius;
    let mut b = PathBuilder::new();
    let p = |x, y| Point { x, y };
    let d = radius * 0.552285;
    b.move_to(p(x, r.y))
        .line_to(p(x2, r.y))
        .cubic_to(p(x2 + d, r.y), p(x2 + radius, cy - d), p(x2 + radius, cy))
        .cubic_to(
            p(x2 + radius, cy + d),
            p(x2 + d, cy + radius),
            p(x2, cy + radius),
        )
        .line_to(p(x, cy + radius))
        .cubic_to(p(x - d, cy + radius), p(r.x, cy + d), p(r.x, cy))
        .cubic_to(p(r.x, cy - d), p(x - d, r.y), p(x, r.y))
        .close();
    let (a, z) = if hot {
        (palette.to, palette.accent)
    } else {
        (palette.from, palette.to)
    };
    let stops = [Stop::new(0., Color::rgb(a)), Stop::new(1., Color::rgb(z))];
    let _ = f.fill_path(
        &b.finish(),
        Paint::Linear {
            start: p(r.x, cy),
            end: p(r.x + r.w, cy),
            stops: &stops,
        },
        FillRule::NonZero,
    );
}

pub(super) fn cover_art(f: &mut Frame<'_>, r: Rect) {
    let pixels = include_bytes!(concat!(env!("OUT_DIR"), "/note"));
    unsafe {
        f.surface().invoke(&mut witchui_core::raw::Draw {
            op: 3,
            text: pixels.as_ptr(),
            len: 408,
            flags: 272,
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
            ..Default::default()
        })
    }
}

// The same scalable silhouette is used for the native sidebar and app bundle.
pub(super) fn brand(f: &mut Frame<'_>, color: u32) {
    use resvg::{tiny_skia::PathSegment, usvg};
    use std::sync::OnceLock;
    static MARK: OnceLock<Path> = OnceLock::new();
    let path = MARK.get_or_init(|| {
        let tree = usvg::Tree::from_data(
            include_bytes!("../../artwork/mark.svg"),
            &usvg::Options::default(),
        )
        .expect("bundled mark");
        let usvg::Node::Path(node) = &tree.root().children()[0] else {
            unreachable!()
        };
        let mut b = PathBuilder::new();
        let pt = |v: resvg::tiny_skia::Point| Point {
            x: 17. + v.x * 0.5,
            y: 14. + v.y * 0.5,
        };
        for e in node.data().segments() {
            match e {
                PathSegment::MoveTo(v) => b.move_to(pt(v)),
                PathSegment::LineTo(v) => b.line_to(pt(v)),
                PathSegment::QuadTo(a, v) => b.quad_to(pt(a), pt(v)),
                PathSegment::CubicTo(a, z, v) => b.cubic_to(pt(a), pt(z), pt(v)),
                PathSegment::Close => b.close(),
            };
        }
        b.finish()
    });
    let _ = f.fill_path(path, color, witchui::graphics::FillRule::EvenOdd);
}
