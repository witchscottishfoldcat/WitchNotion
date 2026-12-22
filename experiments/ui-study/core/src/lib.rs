//! Experimental native UI bridge. The host must consume borrowed data synchronously.
//! This raw C ABI is private to the experiment, not a safe widget API.
use std::ffi::c_void;
#[repr(C)]
pub struct Style {
    pub a: u32,
    pub b: u32,
    pub flags: u32,
    pub color: u32,
}
#[repr(C)]
#[derive(Default)]
pub struct Draw {
    pub op: i32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub size: f32,
    pub color: u32,
    pub flags: u32,
    pub text: *const u8,
    pub len: usize,
    pub styles: *const Style,
    pub count: usize,
    pub anchor: i32,
    pub head: i32,
    pub mx: f32,
    pub my: f32,
    pub hit: i32,
    pub height: f32,
    pub cx: f32,
    pub cy: f32,
}
pub type Painter = extern "C" fn(*mut c_void, &mut Draw);
pub struct Surface {
    pub ctx: *mut c_void,
    pub paint: Painter,
    pub x: f32,
    pub y: f32,
}
impl Surface {
    #[inline]
    pub fn send(&self, mut d: Draw) -> Draw {
        d.mx = self.x;
        d.my = self.y;
        d.hit = -1;
        (self.paint)(self.ctx, &mut d);
        d
    }
    #[inline]
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, color: u32, r: f32) {
        self.send(Draw {
            op: 1,
            x,
            y,
            w,
            h,
            color,
            size: r,
            ..Default::default()
        });
    }
    #[allow(
        clippy::too_many_arguments,
        reason = "matches the flat native text command"
    )]
    #[inline]
    pub fn label(&self, x: f32, y: f32, w: f32, s: &str, size: f32, color: u32, flags: u32) {
        self.send(Draw {
            op: 2,
            x,
            y,
            w,
            h: size + 6.,
            text: s.as_ptr(),
            len: s.len(),
            size,
            color,
            flags,
            anchor: -1,
            head: -1,
            ..Default::default()
        });
    }
    #[inline]
    pub fn inside(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        self.x >= x && self.x < x + w && self.y >= y && self.y < y + h
    }
}
// Fenwick tree: adjacent height corrections and y-to-block lookup are logarithmic.
pub struct Heights {
    tree: Vec<f32>,
    values: Vec<f32>,
}
impl Heights {
    pub fn zeroed(len: usize) -> Self {
        Self {
            tree: vec![0.; len + 1],
            values: vec![0.; len],
        }
    }
    pub fn hidden(&self, i: usize) -> bool {
        self.values[i] == 0.
    }
    pub fn set(&mut self, i: usize, v: f32) {
        let delta = v - self.values[i];
        if delta == 0. {
            return;
        }
        self.values[i] = v;
        let mut j = i + 1;
        while j < self.tree.len() {
            self.tree[j] += delta;
            j += j.isolate_lowest_one()
        }
    }
    pub fn y(&self, mut i: usize) -> f32 {
        let mut s = 0.;
        while i > 0 {
            s += self.tree[i];
            i &= i - 1;
        }
        s
    }
    /// Returns zero for empty input. Caller must check the row count before indexing.
    pub fn at(&self, y: f32) -> usize {
        let mut k = 0;
        let mut step = self.tree.len().next_power_of_two();
        let mut sum = 0.;
        while step > 0 {
            if k + step < self.tree.len() && sum + self.tree[k + step] <= y {
                sum += self.tree[k + step];
                k += step;
            }
            step /= 2
        }
        k.min(self.values.len().saturating_sub(1))
    }
}
