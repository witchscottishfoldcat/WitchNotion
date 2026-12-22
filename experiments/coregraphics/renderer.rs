//! WitchNotion macOS software compositor. GPUI still owns the entire live scene,
//! input/IME connection, Core Text glyph masks, focus and event routing.
use anyhow::{Result, ensure};
use core_graphics::{color_space::CGColorSpace, data_provider::CGDataProvider, image::CGImage};
use foreign_types::ForeignType;
use gpui::{
    AtlasBackend, AtlasInvalidationFlag, AtlasKey, AtlasState, AtlasTextureId, AtlasTextureKind,
    AtlasTile, Bounds, Corners, DevicePixels, Hsla, PlatformAtlas, Point, PrimitiveBatch,
    ScaledPixels, Scene, Size, TileId,
};
use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
use parking_lot::Mutex;
use std::{borrow::Cow, collections::HashMap, sync::Arc};

#[derive(Clone, Default)]
pub struct Context;

#[derive(Default)]
struct Store {
    last: u32,
    images: HashMap<u32, Vec<u8>>,
}
impl AtlasBackend for Store {
    fn insert(
        &mut self,
        kind: AtlasTextureKind,
        _: bool,
        size: Size<DevicePixels>,
        bytes: &[u8],
    ) -> Result<AtlasTile> {
        let (w, h) = (size.width.0, size.height.0);
        let channels = if kind == AtlasTextureKind::Monochrome {
            1
        } else {
            4
        };
        ensure!(
            w > 0 && h > 0 && (w as usize * h as usize).checked_mul(channels) == Some(bytes.len()),
            "invalid sprite data"
        );
        self.last = self
            .last
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("tile id overflow"))?;
        let index = self.last;
        self.images.insert(index, bytes.to_vec());
        Ok(AtlasTile {
            texture_id: AtlasTextureId { kind, index },
            tile_id: TileId(index),
            padding: 0,
            bounds: Bounds {
                origin: Point::default(),
                size,
            },
        })
    }
    fn remove(&mut self, tile: AtlasTile) {
        self.images.remove(&tile.texture_id.index);
    }
    fn texture_bytes(&self, id: AtlasTextureId) -> usize {
        self.images.get(&id.index).map_or(0, Vec::len)
    }
}
pub struct Atlas {
    state: Mutex<AtlasState<Store>>,
    invalid: AtlasInvalidationFlag,
}
impl PlatformAtlas for Atlas {
    fn get_or_insert_with<'a>(
        &self,
        key: AtlasKey,
        f: &mut dyn FnMut() -> Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> Result<Option<AtlasTile>> {
        self.state.lock().get_or_insert_with(key, f)
    }
    fn remove(&self, key: &AtlasKey) {
        self.state.lock().remove(key);
    }
    fn remove_where(&self, f: &mut dyn FnMut(&AtlasKey) -> bool) {
        self.state.lock().remove_where(f);
    }
    fn texture_bytes(&self, id: AtlasTextureId) -> usize {
        self.state.lock().texture_bytes(id)
    }
    fn take_glyphs_invalidated(&self) -> bool {
        self.invalid.take()
    }
}

pub struct Renderer {
    layer: Retained<AnyObject>,
    atlas: Arc<Atlas>,
    size: Size<DevicePixels>,
    transaction: bool,
    frames: Vec<Frame>,
    scratch: Vec<Vec<u32>>,
    space: CGColorSpace,
}
pub fn new_renderer(_: Context, transparent: bool, _: bool) -> Result<Renderer> {
    let state = AtlasState::new(Store::default());
    let invalid = state.glyphs_invalidated_flag();
    let atlas = Arc::new(Atlas {
        state: Mutex::new(state),
        invalid,
    });
    // NSView calls its delegate's displayLayer: to request a new scene.
    let layer: Retained<AnyObject> = unsafe { msg_send![class!(CALayer), new] };
    let space =
        CGColorSpace::create_with_name(unsafe { core_graphics::color_space::kCGColorSpaceSRGB })
            .unwrap_or_else(CGColorSpace::create_device_rgb);
    let mut r = Renderer {
        layer,
        atlas,
        size: Size::default(),
        transaction: false,
        frames: Vec::new(),
        scratch: Vec::new(),
        space,
    };
    r.update_transparency(transparent);
    Ok(r)
}
impl Renderer {
    pub fn layer_ptr(&self) -> *mut AnyObject {
        Retained::as_ptr(&self.layer).cast_mut()
    }
    pub fn sprite_atlas(&self) -> &Arc<Atlas> {
        &self.atlas
    }
    pub fn destroy(&mut self) {
        self.frames.clear();
    }
    pub fn update_transparency(&mut self, v: bool) {
        unsafe {
            let _: () = msg_send![&*self.layer,setOpaque: !v];
        }
    }
    pub fn update_drawable_size(&mut self, s: Size<DevicePixels>) {
        if self.size != s {
            self.size = s;
            self.frames.clear();
        }
    }
    pub fn set_presents_with_transaction(&mut self, v: bool) {
        self.transaction = v;
    }
    pub fn presents_with_transaction(&self) -> bool {
        self.transaction
    }
    pub fn diagnostics(&self) -> serde_json::Value {
        serde_json::json!({"renderer":"CoreGraphics","drawable_size":[self.size.width.0,self.size.height.0]})
    }
    pub fn draw(&mut self, scene: &Scene) {
        let (w, h) = (
            self.size.width.0.max(0) as usize,
            self.size.height.0.max(0) as usize,
        );
        if w == 0 || h == 0 {
            return;
        }
        let len = w * h * 4;
        // Reuse storage only after Core Animation has released the last CGImage.
        let free = self
            .frames
            .iter()
            .position(|f| Arc::strong_count(&f.pixels) == 1);
        let mut frame = free
            .map(|i| self.frames.swap_remove(i))
            .unwrap_or_else(|| Frame::new(len));
        let valid = record(&mut self.scratch, scene, h);
        let dirty: Vec<_> = self
            .scratch
            .iter()
            .enumerate()
            .map(|(i, v)| !valid || !frame.valid || frame.record.get(i) != Some(v))
            .collect();
        let p = Arc::get_mut(&mut frame.pixels).unwrap();
        let mut dirty_count = 0;
        for (i, stripe) in p.chunks_mut(BAND * w * 4).enumerate() {
            if dirty[i] {
                stripe.fill(255);
                dirty_count += 1;
            }
        }
        if dirty_count > 0 {
            Canvas {
                w,
                h,
                p,
                dirty: &dirty,
            }
            .render(scene, &self.atlas.state.lock().backend);
        }
        #[cfg(feature = "test-support")]
        if std::env::var_os("VERIFY_PAINT").is_some() {
            let mut oracle = vec![255; len];
            Canvas {
                w,
                h,
                p: &mut oracle,
                dirty: &vec![true; h.div_ceil(BAND)],
            }
            .render(scene, &self.atlas.state.lock().backend);
            assert!(p == &oracle, "stale band during incremental paint");
            eprintln!("VERIFIED,{dirty_count},{}", dirty.len());
        }
        std::mem::swap(&mut self.scratch, &mut frame.record);
        frame.valid = valid;
        let pixels = &frame.pixels;
        let provider = CGDataProvider::from_buffer(pixels.clone());
        let image = CGImage::new(w, h, 8, 32, w * 4, &self.space, 0x2002, &provider, false, 0);
        // The retained layer owns the image, and the provider retains its Arc.
        unsafe {
            let _: () = msg_send![class!(CATransaction), begin];
            let _: () = msg_send![class!(CATransaction),setDisableActions:true];
            let _: () = msg_send![&*self.layer,setContents:image.as_ptr().cast::<AnyObject>()];
            let _: () = msg_send![class!(CATransaction), commit];
        }
        if self.frames.len() < 2 {
            self.frames.push(frame);
        }
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn render_to_image(&mut self, scene: &Scene) -> Result<image::RgbaImage> {
        let (w, h) = (self.size.width.0 as usize, self.size.height.0 as usize);
        let mut p = vec![255; w * h * 4];
        Canvas {
            w,
            h,
            p: &mut p,
            dirty: &vec![true; h.div_ceil(BAND)],
        }
        .render(scene, &self.atlas.state.lock().backend);
        for rgba in p.chunks_exact_mut(4) {
            rgba.swap(0, 2);
        }
        Ok(image::RgbaImage::from_raw(w as u32, h as u32, p).unwrap())
    }
}

type Rect = Bounds<ScaledPixels>;
#[derive(Clone, Copy)]
struct R {
    l: f32,
    t: f32,
    r: f32,
    b: f32,
}
impl From<Rect> for R {
    fn from(r: Rect) -> Self {
        Self {
            l: r.origin.x.0,
            t: r.origin.y.0,
            r: r.origin.x.0 + r.size.width.0,
            b: r.origin.y.0 + r.size.height.0,
        }
    }
}
impl R {
    fn distance(self, x: f32, y: f32, c: Corners<ScaledPixels>) -> f32 {
        let rad = match (x * 2. < self.l + self.r, y * 2. < self.t + self.b) {
            (true, true) => c.top_left,
            (true, false) => c.bottom_left,
            (false, true) => c.top_right,
            (false, false) => c.bottom_right,
        }
        .0
        .min((self.r - self.l).min(self.b - self.t) * 0.5);
        let dx = (self.l - x).max(x - self.r) + rad;
        let dy = (self.t - y).max(y - self.b) + rad;
        if dx <= 0. || dy <= 0. {
            dx.max(dy) - rad
        } else {
            (dx * dx + dy * dy).sqrt() - rad
        }
    }
}
#[derive(Clone, Copy)]
struct Ink {
    c: [u8; 3],
    a: f32,
}
fn ink(h: Hsla) -> Ink {
    let v = h.to_rgb();
    Ink {
        c: [v.b, v.g, v.r].map(|f| (f * 255.).round() as u8),
        a: v.a,
    }
}
#[inline]
fn over(buf: &mut [u8], v: Ink, coverage: f32) {
    let alpha = (v.a * coverage * 255.).round().clamp(0., 255.) as u32;
    if alpha == 0 {
        return;
    }
    if alpha == 255 {
        buf[..3].copy_from_slice(&v.c);
        return;
    }
    for j in 0..3 {
        buf[j] = ((buf[j] as u32 * (255 - alpha) + v.c[j] as u32 * alpha + 127) / 255) as u8;
    }
}
struct Canvas<'a> {
    w: usize,
    h: usize,
    p: &'a mut [u8],
    dirty: &'a [bool],
}
impl Canvas<'_> {
    fn clip(&self, r: R, mask: Rect) -> (usize, usize, usize, usize) {
        let m = R::from(mask);
        let boundary = |v: f32| (v - 0.5).ceil().max(0.) as usize;
        (
            boundary(r.l.max(m.l)).min(self.w),
            boundary(r.t.max(m.t)).min(self.h),
            boundary(r.r.min(m.r)).min(self.w),
            boundary(r.b.min(m.b)).min(self.h),
        )
    }
    fn paint(&mut self, r: R, mask: Rect, mut f: impl FnMut(&mut [u8], f32, f32)) {
        let (x0, y0, x1, y1) = self.clip(r, mask);
        if x1 <= x0 {
            return;
        }
        for y in y0..y1 {
            if !self.dirty[y / BAND] {
                continue;
            }
            let a = (y * self.w + x0) * 4;
            for (i, p) in self.p[a..a + 4 * (x1 - x0)].chunks_exact_mut(4).enumerate() {
                f(p, (x0 + i) as f32 + 0.5, y as f32 + 0.5);
            }
        }
    }
    fn render(&mut self, s: &Scene, cache: &Store) {
        for batch in s.batches() {
            match batch {
                PrimitiveBatch::Quads(range) => {
                    for q in &s.quads[range] {
                        let fill = ink(q.background.as_solid().unwrap_or_default());
                        let border = ink(q.border_color);
                        let r = R::from(q.bounds);
                        let m = q.content_mask.bounds;
                        let c = q.corner_radii;
                        let b = q.border_widths;
                        if c == Corners::default() && b == Default::default() {
                            if fill.a == 1. {
                                let (x, y, right, bottom) = self.clip(r, m);
                                if x < right {
                                    for j in y..bottom {
                                        if !self.dirty[j / BAND] {
                                            continue;
                                        }
                                        let start = 4 * (j * self.w + x);
                                        for px in self.p[start..start + 4 * (right - x)]
                                            .chunks_exact_mut(4)
                                        {
                                            px.copy_from_slice(&[
                                                fill.c[0], fill.c[1], fill.c[2], 255,
                                            ]);
                                        }
                                    }
                                }
                            } else if fill.a > 0. {
                                self.paint(r, m, |p, _, _| over(p, fill, 1.));
                            }
                            continue;
                        }
                        let inner = R {
                            l: r.l + b.left.0,
                            t: r.t + b.top.0,
                            r: r.r - b.right.0,
                            b: r.b - b.bottom.0,
                        };
                        self.paint(r, m, |p, x, y| {
                            let a = (0.5 - r.distance(x, y, c)).clamp(0., 1.);
                            over(p, fill, a);
                            if border.a > 0. && b != Default::default() {
                                over(p, border, a * (0.5 + inner.distance(x, y, c)).clamp(0., 1.));
                            }
                        });
                    }
                }
                PrimitiveBatch::Underlines(range) => {
                    for u in &s.underlines[range] {
                        let line = ink(u.color);
                        let r = R::from(u.bounds);
                        self.paint(r, u.content_mask.bounds, |p, x, y| {
                            if !u.wavy.as_bool() {
                                over(p, line, 1.);
                                return;
                            }
                            let height = (r.b - r.t).max(1.);
                            let omega = std::f32::consts::TAU * u.thickness.0 / (height * height);
                            let phase = (x - r.l) * omega;
                            let amplitude = u.thickness.0 * 0.8;
                            let slope = amplitude * omega * phase.cos();
                            let dist = (y - (r.t + r.b) * 0.5 - amplitude * phase.sin()).abs()
                                / (1. + slope * slope).sqrt();
                            over(p, line, (0.5 + u.thickness.0 * 0.5 - dist).clamp(0., 1.));
                        });
                    }
                }
                PrimitiveBatch::Shadows(range) => {
                    for q in &s.shadows[range] {
                        let r = R::from(q.shape_bounds);
                        let color = ink(q.color);
                        let sigma = q.blur_radius.0.max(0.5);
                        self.paint(R::from(q.bounds), q.content_mask.bounds, |p, x, y| {
                            let a = r.distance(x, y, q.shape_corner_radii) / sigma;
                            over(p, color, 1. / (1. + (1.7 * a).exp()));
                        });
                    }
                }
                PrimitiveBatch::MonochromeSprites { range, .. } => {
                    for glyph in &s.monochrome_sprites[range] {
                        self.sprite(
                            cache,
                            glyph.tile,
                            glyph.bounds,
                            glyph.content_mask.bounds,
                            Some(ink(glyph.color)),
                            1.,
                        );
                    }
                }
                PrimitiveBatch::PolychromeSprites { range, .. } => {
                    for image in &s.polychrome_sprites[range] {
                        self.sprite(
                            cache,
                            image.tile,
                            image.bounds,
                            image.content_mask.bounds,
                            None,
                            image.opacity,
                        );
                    }
                }
                other => {
                    if std::env::var_os("TRACE").is_some() {
                        eprintln!("unhandled {}", other.label());
                    }
                }
            }
        }
    }
    fn sprite(
        &mut self,
        cache: &Store,
        t: AtlasTile,
        b: Rect,
        mask: Rect,
        tint: Option<Ink>,
        opacity: f32,
    ) {
        let Some(data) = cache.images.get(&t.texture_id.index) else {
            return;
        };
        let w = t.bounds.size.width.0 as usize;
        let h = t.bounds.size.height.0 as usize;
        let r = R::from(b);
        let sx = w as f32 / b.size.width.0;
        let sy = h as f32 / b.size.height.0;
        let channels = if tint.is_some() { 1 } else { 4 };
        if data.len() != w * h * channels {
            return;
        }
        if let Some(col) = tint
            && sx == 1.
            && sy == 1.
            && r.l.fract() == 0.
            && r.t.fract() == 0.
        {
            let (x0, y0, x1, y1) = self.clip(r, mask);
            if x1 <= x0 {
                return;
            }
            for y in y0..y1 {
                if !self.dirty[y / BAND] {
                    continue;
                }
                let first = (y as f32 - r.t) as usize * w + (x0 as f32 - r.l) as usize;
                let a = (y * self.w + x0) * 4;
                for (&alpha, p) in data[first..first + x1 - x0]
                    .iter()
                    .zip(self.p[a..a + 4 * (x1 - x0)].chunks_exact_mut(4))
                {
                    if alpha != 0 {
                        over(p, col, alpha as f32 / 255.);
                    }
                }
            }
            return;
        }
        self.paint(r, mask, |p, x, y| {
            let tx = ((x - r.l) * sx - 0.5).clamp(0., (w - 1) as f32);
            let ty = ((y - r.t) * sy - 0.5).clamp(0., (h - 1) as f32);
            let ix = tx as usize;
            let iy = ty as usize;
            let a = (iy * w + ix) * channels;
            let sample = |k: usize| {
                if sx == 1. && sy == 1. && r.l.fract() == 0. && r.t.fract() == 0. {
                    return data[a + k] as f32;
                }
                let blend = |i: usize, j: usize, t: f32| {
                    data[i + k] as f32 * (1. - t) + data[j + k] as f32 * t
                };
                let dx = if ix + 1 < w { channels } else { 0 };
                let dy = if iy + 1 < h { w * channels } else { 0 };
                let v = ty.fract();
                blend(a, a + dx, tx.fract()) * (1. - v) + blend(a + dy, a + dx + dy, tx.fract()) * v
            };
            if let Some(color) = tint {
                over(p, color, sample(0) / 255.)
            } else {
                over(
                    p,
                    Ink {
                        c: [0, 1, 2].map(|j| sample(j).round() as u8),
                        a: opacity,
                    },
                    sample(3) / 255.,
                )
            }
        });
    }
}
// The compositor may retain each image for different durations. Compare each
// band to the commands that produced *that allocation*, not the previous frame.
const BAND: usize = 32;
struct Frame {
    pixels: Arc<Vec<u8>>,
    record: Vec<Vec<u32>>,
    valid: bool,
}
impl Frame {
    fn new(len: usize) -> Self {
        Self {
            pixels: Arc::new(vec![255; len]),
            record: Vec::new(),
            valid: false,
        }
    }
}
fn record(bands: &mut Vec<Vec<u32>>, s: &Scene, h: usize) -> bool {
    bands.resize_with(h.div_ceil(BAND), Vec::new);
    for b in bands.iter_mut() {
        b.clear();
    }
    let mut add = |tag: u32, rect: Rect, mask: Rect, words: &[u32]| {
        let area = R::from(rect);
        let clip = R::from(mask);
        let top = (area.t.max(clip.t).floor() as usize).min(h);
        let bottom = (area.b.min(clip.b).ceil() as usize).min(h);
        if bottom <= top {
            return;
        }
        let geometry = [
            area.l, area.t, area.r, area.b, clip.l, clip.t, clip.r, clip.b,
        ]
        .map(f32::to_bits);
        for b in &mut bands[top / BAND..bottom.div_ceil(BAND)] {
            b.push(tag);
            b.extend_from_slice(&geometry);
            b.extend_from_slice(words);
        }
    };
    let color = |val: Hsla| {
        let c = ink(val);
        u32::from_le_bytes([c.c[0], c.c[1], c.c[2], (c.a * 255.).round() as u8])
    };
    for batch in s.batches() {
        match batch {
            PrimitiveBatch::Quads(range) => {
                for q in &s.quads[range] {
                    let c = q.corner_radii;
                    let b = q.border_widths;
                    add(
                        1,
                        q.bounds,
                        q.content_mask.bounds,
                        &[
                            color(q.background.as_solid().unwrap_or_default()),
                            color(q.border_color),
                            c.top_left.0.to_bits(),
                            c.top_right.0.to_bits(),
                            c.bottom_left.0.to_bits(),
                            c.bottom_right.0.to_bits(),
                            b.left.0.to_bits(),
                            b.top.0.to_bits(),
                            b.right.0.to_bits(),
                            b.bottom.0.to_bits(),
                        ],
                    );
                }
            }
            PrimitiveBatch::MonochromeSprites { range, .. } => {
                for v in &s.monochrome_sprites[range] {
                    if v.transformation != gpui::TransformationMatrix::unit() {
                        return false;
                    }
                    add(
                        2,
                        v.bounds,
                        v.content_mask.bounds,
                        &[v.tile.tile_id.0, color(v.color)],
                    );
                }
            }
            PrimitiveBatch::PolychromeSprites { range, .. } => {
                for v in &s.polychrome_sprites[range] {
                    add(
                        3,
                        v.bounds,
                        v.content_mask.bounds,
                        &[v.tile.tile_id.0, v.opacity.to_bits()],
                    );
                }
            }
            PrimitiveBatch::Underlines(range) => {
                for u in &s.underlines[range] {
                    add(
                        4,
                        u.bounds,
                        u.content_mask.bounds,
                        &[
                            color(u.color),
                            u.thickness.0.to_bits(),
                            u.wavy.as_bool() as u32,
                        ],
                    );
                }
            }
            // Overlays and paths may cover pixels outside their logical bounds.
            _ => return false,
        }
    }
    true
}
