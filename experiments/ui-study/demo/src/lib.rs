//! A synthetic job queue. One height index, one reusable caption, no row objects.
use std::{ffi::c_void, fmt::Write};
use ui_core_study::{Heights, Painter, Surface};
const N: usize = 10_000;
const HEADER: f32 = 90.;
const NAMES: [&str; 4] = [
    "Export assets",
    "Sync documents",
    "Archive reports",
    "Refresh index",
];
pub struct Queue {
    list: Heights,
    offset: f32,
    selected: Option<usize>,
    caption: String,
}
impl Queue {
    fn new() -> Self {
        let mut list = Heights::zeroed(N);
        for i in 0..N {
            list.set(i, if i % 4 == 0 { 60. } else { 48. });
        }
        Self {
            list,
            offset: 0.,
            selected: None,
            caption: String::with_capacity(48),
        }
    }
    fn frame(&mut self, s: &Surface, w: f32, h: f32, dy: f32, click: bool) -> u32 {
        let bottom = (self.list.y(N) - (h - HEADER).max(0.)).max(0.);
        self.offset = (self.offset + dy).clamp(0., bottom);
        if click && s.inside(w - 114., 26., 90., 34.) {
            self.offset = if self.offset == 0. { bottom } else { 0. };
        } else if click && s.inside(0., HEADER, w, h - HEADER) {
            self.selected = Some(self.list.at(self.offset + s.y - HEADER));
        }
        s.rect(0., 0., w, h, 0xf8f9fb, 0.);
        s.rect(0., HEADER - 1., w, 1., 0xe1e4ed, 0.);
        s.label(26., 14., w - 154., "Job queue", 23., 0x19243b, 1);
        s.label(
            27.,
            51.,
            w - 154.,
            "10,000 jobs    /    Local workspace",
            13.,
            0x607088,
            0,
        );
        s.rect(w - 114., 26., 90., 34., 0x265bb9, 8.);
        s.label(
            w - 98.,
            32.,
            68.,
            if self.offset == 0. {
                "Go to end"
            } else {
                "Back up"
            },
            13.,
            0xffffff,
            1,
        );
        let first = self.list.at(self.offset);
        let mut visible = 0;
        s.send(ui_core_study::Draw {
            op: 4,
            x: 0.,
            y: HEADER,
            w,
            h: (h - HEADER).max(0.),
            ..Default::default()
        });
        for i in first..N {
            let y = HEADER + self.list.y(i) - self.offset;
            if y >= h {
                break;
            }
            let mid = y + (self.list.y(i + 1) - self.list.y(i)) * 0.5;
            let active = self.selected == Some(i);
            s.rect(
                0.,
                y,
                w,
                2. * (mid - y) - 1.,
                if active { 0xe0ebff } else { 0xffffff },
                0.,
            );
            self.caption.clear();
            write!(self.caption, "#{:05}     {}", i + 1, NAMES[i % 4]).unwrap();
            s.label(26., mid - 11., w - 160., &self.caption, 14., 0x24344e, 0);
            let done = i % 3 != 0;
            s.rect(
                w - 109.,
                mid - 12.,
                80.,
                24.,
                if done { 0xe3f5ed } else { 0xfff1da },
                10.,
            );
            s.label(
                w - 95.,
                mid - 9.,
                64.,
                if done { "Complete" } else { "Queued" },
                12.,
                if done { 0x19674c } else { 0x88520b },
                0,
            );
            visible += 1;
        }
        s.send(ui_core_study::Draw {
            op: 5,
            ..Default::default()
        });
        visible
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn queue_new() -> *mut Queue {
    Box::into_raw(Box::new(Queue::new()))
}
/// # Safety
/// Call once per live pointer returned by queue_new.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn queue_free(p: *mut Queue) {
    drop(unsafe { Box::from_raw(p) })
}
/// # Safety
/// The host exclusively owns p for this frame. Paint consumes borrowed data immediately.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn queue_frame(
    p: *mut Queue,
    ctx: *mut c_void,
    paint: Painter,
    w: f32,
    h: f32,
    x: f32,
    y: f32,
    dy: f32,
    click: i32,
) -> u32 {
    unsafe { &mut *p }.frame(&Surface { ctx, paint, x, y }, w, h, dy, click != 0)
}
#[test]
fn navigation() {
    extern "C" fn ignore(_: *mut c_void, _: &mut ui_core_study::Draw) {}
    let mut s = Surface {
        ctx: std::ptr::null_mut(),
        paint: ignore,
        x: 590.,
        y: 40.,
    };
    let mut q = Queue::new();
    let count = q.frame(&s, 640., 660., 0., true);
    assert!((10..=13).contains(&count));
    s.y = 659.;
    q.frame(&s, 640., 660., 0., true);
    assert_eq!(q.selected, Some(N - 1));
    q.frame(&s, 640., 660., -1e6, false);
    assert_eq!(q.offset, 0.);
}
