use crate::model::Asset;
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg,
};
use std::{collections::HashMap, rc::Rc, sync::OnceLock};
// The native canvas borrows raster data through the end of a frame. Keep
// both the last viewport and the recording viewport alive while recording.
#[derive(Default)]
pub struct Formulas {
    old: HashMap<String, Rc<Asset>>,
    current: HashMap<String, Rc<Asset>>,
}
impl Formulas {
    pub fn begin(&mut self) {
        self.old.clear();
        std::mem::swap(&mut self.old, &mut self.current)
    }
    pub fn get(&mut self, text: &str) -> Option<&Asset> {
        if !self.current.contains_key(text) {
            let bitmap = if let Some(b) = self.old.remove(text) {
                b
            } else {
                Rc::new(typeset(text, true)?)
            };
            self.current.insert(text.to_owned(), bitmap);
        }
        self.current.get(text).map(Rc::as_ref)
    }
}
pub fn ranges(text: &str) -> Vec<std::ops::Range<u32>> {
    let mut out = vec![];
    let mut opening = None;
    let mut bytes = text.char_indices().peekable();
    while let Some((i, c)) = bytes.next() {
        if c == '\n' {
            opening = None;
            continue;
        }
        if c != '$' {
            continue;
        }
        let mut count = 1;
        while bytes.peek().is_some_and(|(_, n)| *n == '$') {
            bytes.next();
            count += 1;
        }
        if count != 2 {
            opening = None;
            continue;
        }
        if let Some(start) = opening.take() {
            out.push(crate::units(&text[..start])..crate::units(&text[..i + 2]))
        } else {
            opening = Some(i)
        }
    }
    out
}
impl Formulas {
    pub fn inline(&mut self, text: &str) -> Option<Rc<Asset>> {
        let key = format!("\0inline{text}");
        if let Some(img) = self.current.get(&key) {
            return Some(img.clone());
        }
        let img = match self.old.remove(&key) {
            Some(p) => p,
            None => Rc::new(typeset(text, false)?),
        };
        self.current.insert(key, img.clone());
        Some(img)
    }
}
fn typeset(text: &str, display: bool) -> Option<Asset> {
    if text.trim().is_empty() {
        return None;
    }
    static FONT: OnceLock<latex_rust::MathFont> = OnceLock::new();
    let font = FONT.get_or_init(|| latex_rust::MathFont::stix_two_math().expect("STIX Two Math"));
    let svg = latex_rust::latex_to_svg(
        text,
        font,
        &latex_rust::SvgOptions {
            display,
            ..Default::default()
        },
    )
    .ok()?;
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let scale = 2f32.min(3000. / size.width()).min(1600. / size.height());
    let width = (size.width() * scale).ceil() as u32;
    let height = (size.height() * scale).ceil() as u32;
    let mut pix = Pixmap::new(width, height)?;
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pix.as_mut(),
    );
    let mut bgra = pix.take();
    for p in bgra.as_chunks_mut::<4>().0 {
        p.swap(0, 2)
    }
    Some(Asset {
        width,
        height,
        bgra,
    })
}
