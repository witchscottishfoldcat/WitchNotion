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
    bands: Vec<Band>,
    previous: Vec<Vec<u32>>,
    valid: bool,
    scale: f64,
    scratch: Vec<Vec<u32>>,
    space: CGColorSpace,
    encoder: Encoder,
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
    unsafe {
        use core_foundation::base::TCFType;
        let white = core_graphics::color::CGColor::rgb(1., 1., 1., 1.);
        let _: () =
            msg_send![&*layer,setBackgroundColor:white.as_concrete_TypeRef().cast::<AnyObject>()];
    }
    let mut r = Renderer {
        layer,
        atlas,
        size: Size::default(),
        transaction: false,
        bands: Vec::new(),
        previous: Vec::new(),
        valid: false,
        scale: 0.,
        scratch: Vec::new(),
        space,
        encoder: Encoder::default(),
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
        self.bands.clear();
        self.valid = false;
    }
    pub fn update_transparency(&mut self, v: bool) {
        unsafe {
            let _: () = msg_send![&*self.layer,setOpaque: !v];
        }
    }
    pub fn update_drawable_size(&mut self, s: Size<DevicePixels>) {
        if self.size != s {
            self.size = s;
            self.bands.clear();
            self.valid = false;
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
        // AppKit exposes points. Keep all rasterization at the native device
        // resolution and attach immutable images only for invalidated stripes.
        let scale: f64 = unsafe { msg_send![&*self.layer, contentsScale] };
        let valid = record(&mut self.scratch, scene, h);
        let dirty: Vec<_> = self
            .scratch
            .iter()
            .enumerate()
            .map(|(i, v)| {
                !valid || !self.valid || self.scale != scale || self.previous.get(i) != Some(v)
            })
            .collect();
        if dirty.iter().all(|v| !*v) {
            return;
        }
        // One reusable working stripe, even for a full-screen scroll.
        let mut stripe = Vec::with_capacity(4 * BAND * w);
        let mut compact = Vec::with_capacity(4 * BAND * w);
        let mut active = vec![false; dirty.len()];
        let cache = self.atlas.state.lock();
        std::mem::swap(&mut self.scratch, &mut self.previous);
        self.valid = valid;
        // Commit together: a scroll must never mix two different positions.
        unsafe {
            let _: () = msg_send![class!(CATransaction), begin];
            let _: () = msg_send![class!(CATransaction),setDisableActions:true];
            let flipped: bool = msg_send![&*self.layer, isGeometryFlipped];
            if self.scale != scale {
                self.bands.clear();
                self.scale = scale;
            }
            let factor = scale.max(1.);
            for i in 0..dirty.len() {
                if !dirty[i] {
                    continue;
                }
                let top = i * BAND;
                let rows = BAND.min(h - top);
                if i == self.bands.len() {
                    let layer: Retained<AnyObject> = msg_send![class!(CALayer), new];
                    let _: () = msg_send![&*layer,setContentsScale:factor];
                    let _: () = msg_send![&*layer,setOpaque:true];
                    let _: () = msg_send![&*self.layer,addSublayer:&*layer];
                    self.bands.push(Band {
                        layer,
                        #[cfg(feature = "test-support")]
                        bytes: Arc::default(),
                    });
                }
                stripe.resize(4 * w * rows, 255);
                stripe.fill(255);
                active[i] = true;
                Canvas {
                    w,
                    h,
                    p: std::slice::from_mut(&mut stripe),
                    dirty: &active,
                    offset: i,
                }
                .render(scene, &cache.backend);
                active[i] = false;
                let bytes = &stripe;
                let crop = crop_rect(bytes, w, rows);
                let x = crop.0;
                let y0 = crop.1;
                let width = crop.2;
                let height = crop.3;
                compact.clear();
                for y in y0..y0 + height {
                    let a = (y * w + x) * 4;
                    compact.extend_from_slice(&bytes[a..a + width * 4]);
                }
                let y = if flipped {
                    top + y0
                } else {
                    h - top - y0 - height
                };
                let frame = objc2_foundation::NSRect::new(
                    objc2_foundation::NSPoint::new(x as f64 / factor, y as f64 / factor),
                    objc2_foundation::NSSize::new(width as f64 / factor, height as f64 / factor),
                );
                let _: () = msg_send![&*self.bands[i].layer,setFrame:frame];
                let data = self.encoder.provider(&compact);
                #[cfg(feature = "test-support")]
                {
                    // Rebuild from the actual provider. This checks the compressed
                    // bytes, all white margins and the fractional scaling offsets.
                    let restored = data.copy_data();
                    assert_eq!(restored.bytes().len(), width * height * 4);
                    let mut raw = vec![255u8; w * rows * 4];
                    for (idx, src) in restored.bytes().chunks_exact(width * 4).enumerate() {
                        let start = ((idx + y0) * w + x) * 4;
                        raw[start..start + src.len()].copy_from_slice(src);
                    }
                    assert_eq!(raw.as_slice(), bytes.as_slice());
                    self.bands[i].bytes = Arc::new(raw);
                }
                let image = CGImage::new(
                    width,
                    height,
                    8,
                    32,
                    width * 4,
                    &self.space,
                    0x2002,
                    &data,
                    false,
                    0,
                );
                let _: () =
                    msg_send![&*self.bands[i].layer,setContents:image.as_ptr().cast::<AnyObject>()];
            }
            let _: () = msg_send![class!(CATransaction), commit];
        }
        drop(cache);
        #[cfg(feature = "test-support")]
        if std::env::var_os("VERIFY_PAINT").is_some() {
            let expected = self.all_pixels(scene, w, h);
            for (band, bytes) in self.bands.iter().zip(expected.chunks(w * 4 * BAND)) {
                assert_eq!(band.bytes.len(), bytes.len());
                assert!(band.bytes.as_slice() == bytes, "stale pixels");
            }
            eprintln!(
                "VERIFIED,{},{}",
                dirty.iter().filter(|v| **v).count(),
                dirty.len()
            );
        }
    }
    #[cfg(any(test, feature = "test-support"))]
    fn all_pixels(&self, scene: &Scene, w: usize, h: usize) -> Vec<u8> {
        let mut tiles: Vec<_> = (0..h.div_ceil(BAND))
            .map(|i| vec![255; 4 * w * (h - i * BAND).min(BAND)])
            .collect();
        Canvas {
            w,
            h,
            p: &mut tiles,
            offset: 0,
            dirty: &vec![true; h.div_ceil(BAND)],
        }
        .render(scene, &self.atlas.state.lock().backend);
        tiles.concat()
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn render_to_image(&mut self, scene: &Scene) -> Result<image::RgbaImage> {
        let (w, h) = (self.size.width.0 as usize, self.size.height.0 as usize);
        let mut p = self.all_pixels(scene, w, h);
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
    p: &'a mut [Vec<u8>],
    dirty: &'a [bool],
    offset: usize,
}
impl Canvas<'_> {
    fn clip(&self, r: R, mask: Rect) -> (usize, usize, usize, usize) {
        let m = R::from(mask);
        let boundary = |v: f32| (v - 0.5).ceil().max(0.) as usize;
        (
            boundary(r.l.max(m.l)).min(self.w),
            boundary(r.t.max(m.t)).min(self.h).max(self.offset * BAND),
            boundary(r.r.min(m.r)).min(self.w),
            boundary(r.b.min(m.b))
                .min(self.h)
                .min((self.offset + self.p.len()) * BAND),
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
            let a = ((y % BAND) * self.w + x0) * 4;
            for (i, p) in self.p[y / BAND - self.offset][a..a + 4 * (x1 - x0)]
                .chunks_exact_mut(4)
                .enumerate()
            {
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
                                        let start = 4 * ((j % BAND) * self.w + x);
                                        for px in self.p[j / BAND - self.offset]
                                            [start..start + 4 * (right - x)]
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
        if b.origin.y.0 + b.size.height.0 <= (self.offset * BAND) as f32
            || b.origin.y.0 >= ((self.offset + self.p.len()) * BAND) as f32
        {
            return;
        }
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
                let a = ((y % BAND) * self.w + x0) * 4;
                for (&alpha, p) in data[first..first + x1 - x0]
                    .iter()
                    .zip(self.p[y / BAND - self.offset][a..a + 4 * (x1 - x0)].chunks_exact_mut(4))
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
const BAND: usize = 32;
struct Band {
    layer: Retained<AnyObject>,
    #[cfg(feature = "test-support")]
    bytes: Arc<Vec<u8>>,
}
impl Drop for Band {
    fn drop(&mut self) {
        unsafe {
            let _: () = msg_send![&*self.layer, removeFromSuperlayer];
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
// Lossless, immutable backing of individual bands. Quartz can request any byte
// range, on any thread. The callback allocates scratch only for partial reads.
use std::ffi::c_void;
struct Packed {
    bytes: Vec<u8>,
    size: usize,
}
#[repr(C)]
struct Callbacks {
    version: u32,
    acquire: Option<unsafe extern "C" fn(*mut c_void) -> *const c_void>,
    release: Option<unsafe extern "C" fn(*mut c_void, *const c_void)>,
    read: unsafe extern "C" fn(*mut c_void, *mut u8, i64, usize) -> usize,
    dispose: unsafe extern "C" fn(*mut c_void),
}
#[link(name = "compression")]
unsafe extern "C" {
    fn compression_encode_scratch_buffer_size(algorithm: u32) -> usize;
    fn compression_encode_buffer(
        dst: *mut u8,
        capacity: usize,
        input: *const u8,
        len: usize,
        scratch: *mut c_void,
        algorithm: u32,
    ) -> usize;
    fn compression_decode_buffer(
        dst: *mut u8,
        capacity: usize,
        input: *const u8,
        len: usize,
        scratch: *mut c_void,
        algorithm: u32,
    ) -> usize;
    fn CGDataProviderCreateDirect(
        data: *mut c_void,
        bytes: i64,
        callbacks: *const Callbacks,
    ) -> *mut c_void;
}
const LZ4_RAW: u32 = 0x101;
unsafe extern "C" fn unpack(info: *mut c_void, out: *mut u8, position: i64, count: usize) -> usize {
    if info.is_null() || out.is_null() || position < 0 || count == 0 {
        return 0;
    }
    // Provider owns a Box<Packed> until the dispose callback.
    let block = unsafe { &*info.cast::<Packed>() };
    let from = position as usize;
    let take = count.min(block.size.saturating_sub(from));
    if take == 0 {
        return 0;
    }
    let mut temp = Vec::<u8>::new();
    let dst = if take == block.size {
        out
    } else {
        temp.resize(block.size, 0);
        temp.as_mut_ptr()
    };
    let decoded = unsafe {
        compression_decode_buffer(
            dst,
            block.size,
            block.bytes.as_ptr(),
            block.bytes.len(),
            std::ptr::null_mut(),
            LZ4_RAW,
        )
    };
    if decoded != block.size {
        return 0;
    }
    if take != block.size {
        unsafe { std::ptr::copy_nonoverlapping(dst.add(from), out, take) }
    }
    take
}
unsafe extern "C" fn dispose(info: *mut c_void) {
    unsafe { drop(Box::from_raw(info.cast::<Packed>())) }
}
static CALLBACKS: Callbacks = Callbacks {
    version: 0,
    acquire: None,
    release: None,
    read: unpack,
    dispose,
};
// CGImage may outlive a draw. Only lend temporary storage to the encoder,
// and give the provider an independent, exactly sized immutable result.
#[derive(Default)]
struct Encoder {
    scratch: Vec<u128>,
    output: Vec<u8>,
}
impl Encoder {
    fn provider(&mut self, bytes: &[u8]) -> CGDataProvider {
        let size = bytes.len();
        if self.scratch.is_empty() {
            let required = unsafe { compression_encode_scratch_buffer_size(LZ4_RAW) };
            self.scratch.resize(required.div_ceil(16).max(1), 0);
        }
        let output = &mut self.output;
        output.clear();
        output.reserve(size / 2);
        let n = unsafe {
            compression_encode_buffer(
                output.as_mut_ptr(),
                size / 2,
                bytes.as_ptr(),
                size,
                self.scratch.as_mut_ptr().cast(),
                LZ4_RAW,
            )
        };
        if n == 0 {
            return CGDataProvider::from_buffer(Arc::new(bytes.to_vec()));
        }
        unsafe { output.set_len(n) }

        let info = Box::into_raw(Box::new(Packed {
            size,
            bytes: output.clone(),
        }))
        .cast::<c_void>();
        unsafe {
            let p = CGDataProviderCreateDirect(info, size as i64, &CALLBACKS);
            if p.is_null() {
                dispose(info);
                return CGDataProvider::from_buffer(Arc::new(bytes.to_vec()));
            }
            CGDataProvider::from_ptr(p.cast())
        }
    }
}

// Return a rectangle containing every pixel different from the opaque white
// backing layer. Padding is removed losslessly, at physical-pixel precision.
fn crop_rect(p: &[u8], width: usize, rows: usize) -> (usize, usize, usize, usize) {
    let (mut left, mut right, mut top, mut bottom) = (width, 0, rows, 0);
    for (y, row) in p.chunks_exact(4 * width).enumerate() {
        let nonwhite = |b: &[u8]| b != &[255u8; 32][..b.len()];
        if let Some(l) = row.chunks(32).position(nonwhite) {
            top = top.min(y);
            bottom = y + 1;
            left = left.min(l * 8);
            let white = row.chunks(32).rev().take_while(|v| !nonwhite(v)).count();
            right = right.max((width.div_ceil(8) - white) * 8);
        }
    }
    if bottom == 0 {
        (0, 0, 1, 1)
    } else {
        (left, top, right.min(width) - left, bottom - top)
    }
}
