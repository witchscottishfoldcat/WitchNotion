//! Document-space strips keep their layer slot as the viewport moves.
//! WitchUI owns the surfaces. We retain only visible commands and their payloads.
use std::{
    ffi::c_void,
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
};
use witchui::{Frame, Rect};
use witchui_core::raw::{Draw, Painter, Style, Surface};

struct Item {
    cmd: Draw,
    bytes: Range<usize>,
    styles: Range<usize>,
    key: u64,
    width: f32,
    photo: Option<std::rc::Rc<crate::model::Asset>>,
}
impl Item {
    fn bottom(&self) -> f32 {
        self.cmd.y + self.cmd.h.max(self.cmd.height) + 2.
    }
}
// Only layout metrics, never selection, hit tests or borrowed text.
#[derive(Default, Clone, Copy)]
struct Metrics {
    stamp: u64,
    height: f32,
    width: f32,
}
pub(crate) struct Tiles {
    metrics: Box<[Metrics]>,
    scale: f32,
    items: Vec<Item>,
    bytes: Vec<u8>,
    styles: Vec<Style>,
    image: &'static [u8],
    size: (u32, u32),
    body_end: usize,
    bar: Option<Draw>,
    pub photos: super::media::Images,
}
struct Pass<'a> {
    surface: &'a Surface,
    list: Option<&'a mut Tiles>,
}
unsafe extern "C" fn record(ctx: *mut c_void, d: &mut Draw) {
    // This call is synchronous. The painter contract keeps all borrowed slices
    // valid until return. Store offsets into owned buffers, never the pointers.
    let p = unsafe { &mut *ctx.cast::<Pass<'_>>() };
    #[cfg(wn_type_lab)]
    if matches!(d.op, 2 | 6 | 7) && d.flags & 4 == 0 {
        d.flags |= super::type_lab::draw_flags() << 24;
    }
    let mut cached = None;
    let mut stamp = 0;
    if matches!(d.op, 2 | 6 | 7)
        && let Some(list) = p.list.as_ref()
        && (d.op != 2 || d.head < 0)
    {
        let mut h = DefaultHasher::new();
        (
            d.op,
            d.flags,
            d.color,
            d.size.to_bits(),
            d.w.to_bits(),
            d.h.to_bits(),
            d.len,
            d.count,
        )
            .hash(&mut h);
        if d.len > 0 {
            unsafe { std::slice::from_raw_parts(d.text, d.len) }.hash(&mut h)
        }
        if d.count > 0 {
            unsafe { std::slice::from_raw_parts(d.styles, d.count) }.hash(&mut h)
        }
        stamp = h.finish().max(1);
        cached = list.metric(stamp);
    }
    match d.op {
        2 => {
            if let Some(m) = cached {
                d.height = m.height
            } else {
                d.op = 11;
                unsafe { p.surface.invoke(d) };
                d.op = 2;
            }
        }
        6 | 7 => {
            if let Some(m) = cached {
                d.height = m.height;
                d.cx = m.width
            } else {
                unsafe { p.surface.invoke(d) }
                if let Some(list) = &mut p.list {
                    list.remember(Metrics {
                        stamp,
                        height: d.height,
                        width: d.cx,
                    });
                }
            }
            return;
        }
        _ => (),
    }
    let Some(t) = &mut p.list else { return };
    match d.op {
        4 => return, // the editor emits one body clip, handled by row_plane
        5 => {
            t.body_end = t.items.len();
            return;
        }
        8 => {
            t.bar = Some(*d);
            return;
        }
        _ => (),
    }
    let mut cmd = *d;
    let begin = t.bytes.len();
    // Imported images already have immutable, premultiplied pixels in the
    // viewport cache. Pin those pixels through replay, even after eviction.
    let shared = if d.op == 3 && !d.text.is_null() {
        t.photos
            .borrow()
            .iter()
            .find(|(_, p)| {
                p.bgra.as_ptr() == d.text && p.width as usize == d.len && p.height == d.flags
            })
            .cloned()
    } else {
        None
    };
    if d.op == 3 && d.text.is_null() {
        cmd.len = t.size.0 as usize;
        cmd.flags = t.size.1;
    } else if shared.is_none() && !d.text.is_null() && d.len > 0 {
        let len = if d.op == 3 {
            d.len * d.flags as usize * 4
        } else {
            d.len
        };
        t.bytes
            .extend_from_slice(unsafe { std::slice::from_raw_parts(d.text, len) });
    }
    let first = t.styles.len();
    if d.count > 0 && !d.styles.is_null() {
        t.styles
            .extend_from_slice(unsafe { std::slice::from_raw_parts(d.styles, d.count) });
    }
    // For one shaped line use Core Text's actual advance plus overhang.
    // Keep the original width when replaying, so line breaking is unchanged.
    let width = if let Some(m) = cached {
        m.width
    } else if d.op == 2 && d.height <= d.h && d.w > 96. {
        let mut measure = Draw { op: 7, ..*d };
        unsafe { p.surface.invoke(&mut measure) }
        (measure.cx.ceil() + d.size).max(4.).min(d.w)
    } else {
        d.w
    };
    if stamp != 0 && cached.is_none() {
        t.remember(Metrics {
            stamp,
            height: d.height,
            width,
        });
    }
    cmd.text = std::ptr::null();
    cmd.styles = std::ptr::null();
    let mut hash = DefaultHasher::new();
    (
        cmd.op,
        cmd.x.to_bits(),
        cmd.w.to_bits(),
        cmd.h.to_bits(),
        cmd.size.to_bits(),
        cmd.color,
        cmd.flags,
        cmd.len,
        cmd.anchor,
        cmd.head,
    )
        .hash(&mut hash);
    if stamp != 0 {
        stamp.hash(&mut hash)
    } else {
        t.bytes[begin..].hash(&mut hash);
        t.styles[first..].hash(&mut hash);
    }
    let photo = shared.map(|(id, p)| {
        id.hash(&mut hash);
        p
    });
    t.items.push(Item {
        cmd,
        width,
        photo,
        bytes: begin..t.bytes.len(),
        styles: first..t.styles.len(),
        key: hash.finish(),
    });
}
impl Tiles {
    // Four ways per set prevent adjacent runs from continually evicting
    // each other without increasing the metrics budget.
    fn metric(&self, stamp: u64) -> Option<Metrics> {
        let at = (stamp as usize % self.metrics.len()) & !3;
        self.metrics[at..at + 4]
            .iter()
            .find(|m| m.stamp == stamp)
            .copied()
    }
    fn remember(&mut self, m: Metrics) {
        let at = (m.stamp as usize % self.metrics.len()) & !3;
        self.metrics.copy_within(at..at + 3, at + 1);
        self.metrics[at] = m;
    }
    pub fn with_image(image: &'static [u8], w: u32, h: u32) -> Self {
        assert_eq!(image.len(), w as usize * h as usize * 4);
        Self {
            metrics: vec![Metrics::default(); 512].into_boxed_slice(),
            scale: 0.,
            items: vec![],
            bytes: vec![],
            styles: vec![],
            image,
            size: (w, h),
            body_end: 0,
            bar: None,
            photos: Default::default(),
        }
    }
    pub fn trim(&mut self) {
        *self = Self::with_image(self.image, self.size.0, self.size.1);
    }
    pub unsafe fn pass<T>(
        &mut self,
        f: &Frame<'_>,
        save: bool,
        run: impl FnOnce(*mut c_void, Painter) -> T,
    ) -> T {
        if self.scale != f.viewport().scale {
            self.scale = f.viewport().scale;
            self.metrics.fill(Metrics::default());
        }
        if save {
            self.items.clear();
            self.bytes.clear();
            self.styles.clear();
            self.body_end = 0;
            self.bar = None;
        }
        let mut pass = Pass {
            surface: f.surface(),
            list: save.then_some(self),
        };
        run(std::ptr::from_mut(&mut pass).cast(), record)
    }
    fn replay(&self, f: &Frame<'_>, item: &Item) {
        let mut d = item.cmd;
        d.text = if let Some(photo) = &item.photo {
            photo.bgra.as_ptr()
        } else if d.op == 3 && item.bytes.is_empty() {
            self.image.as_ptr()
        } else {
            self.bytes[item.bytes.clone()].as_ptr()
        };
        d.styles = self.styles[item.styles.clone()].as_ptr();
        // Both buffers are immutably borrowed through the entire call.
        unsafe { f.surface().invoke(&mut d) }
    }
    #[allow(
        clippy::too_many_arguments,
        reason = "strip geometry and native clip are separate"
    )]
    fn strip(
        &self,
        f: &mut Frame<'_>,
        items: &[Item],
        top: f32,
        height: f32,
        clip: (f32, f32),
        focused: bool,
    ) {
        let (start, end) = clip;
        let mut hash = DefaultHasher::new();
        focused.hash(&mut hash);
        let mut left = f.viewport().width;
        let mut right = 0f32;
        let mut ink_top = top + height;
        let mut ink_bottom = top;
        let visible = |i: &&Item| i.bottom() > top && i.cmd.y - 2. < top + height;
        for item in items.iter().filter(visible) {
            ink_top = ink_top.min((item.cmd.y - 3.).floor());
            ink_bottom = ink_bottom.max((item.bottom() + 1.).ceil());
            left = left.min(item.cmd.x - 3.);
            right = right.max(item.cmd.x + item.width + 3.);
            hash.write_u64(item.key);
            hash.write_u32((item.cmd.y - top).to_bits());
        }
        let x = left.floor().max(0.);
        let w = right.ceil().min(f.viewport().width) - x;
        // A tile of short lines may have a large transparent tail. Keep the
        // source and crop in window coordinates, and retain only painted rows.
        let y = ink_top.max(top);
        let y2 = ink_bottom.min(top + height);
        let start = start.max(y);
        let end = end.min(y2);
        if w <= 0. || end <= start {
            // Keep the native layer index of the other strips unchanged.
            f.fill(Rect::new(0., 0., 1., 1.), 0xffffff, 0.);
            return;
        }
        hash.write_u32(x.to_bits());
        hash.write_u32((y - top).to_bits());
        let bounds = Rect::new(x, y, w, y2 - y);
        let crop = Rect::new(x, start, w, end - start);
        let mut version = hash.finish().max(1);
        if Self::direct() {
            version = 0;
        }
        let _ = f.row_plane(bounds, crop, version, |f| {
            for item in items.iter().filter(visible) {
                self.replay(f, item)
            }
            Ok(())
        });
    }
    fn direct() -> bool {
        #[cfg(wn_render_lab)]
        return super::type_lab::mode() == 1;
        #[cfg(not(wn_render_lab))]
        false
    }
    pub fn paint(&self, f: &mut Frame<'_>, focused: bool, scroll: f32) {
        let v = f.viewport();
        f.fill(Rect::new(0., 0., v.width, v.height), 0xffffff, 0.);
        let bottom = v.height - 35.;
        // Align to physical pixels so fractional scroll never blurs text.
        let offset = (scroll * v.scale).round() / v.scale;
        // Wider bands reduce the number of layers updated for normal text.
        // Keep the original sampling grid for resized photos and dense screens:
        // a different clip origin changes bilinear rounding near the boundary.
        let tile = if cfg!(feature = "markdown")
            && v.scale == 1.
            && !self.items[..self.body_end]
                .iter()
                .any(|item| item.cmd.op == 3)
        {
            96.
        } else {
            56.
        };
        let slots = ((bottom - 50.) / tile).ceil() as usize + 1;
        let first = (offset / tile).floor() as usize;
        if Self::direct() {
            // One uncached surface for the visible document. No strip replay.
            self.strip(
                f,
                &self.items[..self.body_end],
                50.,
                bottom - 50.,
                (50., bottom),
                focused,
            );
        } else {
            for slot in 0..slots {
                let index = first + (slot + slots - first % slots) % slots;
                let y = 50. + index as f32 * tile - offset;
                self.strip(
                    f,
                    &self.items[..self.body_end],
                    y,
                    tile,
                    (y.max(50.), (y + tile).min(bottom)),
                    focused,
                );
            }
        }
        if let Some(b) = self.bar {
            f.fill(Rect::new(b.x, b.y, b.w, b.h), b.color, b.size)
        }
        let overlay = &self.items[self.body_end..];
        if !overlay.is_empty() {
            let top = overlay
                .iter()
                .map(|i| i.cmd.y - 2.)
                .fold(v.height, f32::min)
                .floor()
                .max(0.);
            let end = overlay
                .iter()
                .map(Item::bottom)
                .fold(0., f32::max)
                .ceil()
                .min(v.height);
            self.strip(f, overlay, top, end - top, (top, end), focused);
        }
    }
}
