use crate::model::{Asset, Kind, Kind::*};
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg,
};
use std::sync::OnceLock;
macro_rules! glyphs {
 ($($name:literal),+)=>{[$(include_str!(concat!("../icons/",$name,".svg"))),+]};
}
static SVG: [&str; 26] = glyphs!(
    "bold",
    "italic",
    "underline",
    "strikethrough",
    "code",
    "pilcrow",
    "heading-1",
    "heading-2",
    "heading-3",
    "heading-4",
    "heading-5",
    "heading-6",
    "list-checks",
    "list",
    "list-ordered",
    "text-quote",
    "square-code",
    "list-collapse",
    "minus",
    "columns-2",
    "columns-3",
    "columns-4",
    "sigma",
    "image",
    "table",
    "at-sign"
);
pub fn index(k: Kind) -> usize {
    match k {
        P => 5,
        H1 => 6,
        H2 => 7,
        Heading(n) => 5 + n.clamp(3, 6) as usize,
        Tasks => 12,
        Bullets => 13,
        Numbers => 14,
        Quote => 15,
        Code => 16,
        Fold => 17,
        Rule => 18,
        Columns(n) => 17 + n.min(4) as usize,
        Math => 22,
        Picture => 23,
        Table => 24,
    }
}
pub fn icon(i: usize, active: bool) -> &'static Asset {
    themed(i, active, 0)
}
pub fn themed(i: usize, active: bool, palette: usize) -> &'static Asset {
    // Only materialize the combinations actually used in menus.
    static CACHE: [OnceLock<Asset>; 130] = [const { OnceLock::new() }; 130];
    let group = if active { 1 + palette.min(3) } else { 0 };
    CACHE[i + 26 * group].get_or_init(|| {
        let color = ["#4f6156", "#367c26", "#275eb1", "#7246b6", "#b73967"][group];
        let svg = SVG[i].replace("currentColor", color);
        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).expect("bundled icon");
        let mut pix = Pixmap::new(32, 32).unwrap();
        resvg::render(
            &tree,
            Transform::from_scale(32. / 24., 32. / 24.),
            &mut pix.as_mut(),
        );
        let mut bgra = pix.take();
        for p in bgra.as_chunks_mut::<4>().0 {
            p.swap(0, 2)
        }
        Asset {
            width: 32,
            height: 32,
            bgra,
        }
    })
}
