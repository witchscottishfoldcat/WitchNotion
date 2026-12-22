mod actions;
mod composition;
use composition::Mark;
mod formula;
mod grid;
mod html;
mod icons;
#[cfg(feature = "markdown")]
mod markdown;
mod model;
mod nested;
mod rich;
mod rtf;
mod rules;
mod store;
mod syntax;
mod ui;
use model::*;
use std::ffi::c_void;
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Info {
    x: f32,
    y: f32,
    h: f32,
    anchor: i32,
    head: i32,
    marked: i32,
    marklen: i32,
    active: usize,
    total: usize,
    visible: usize,
}
pub struct Wn {
    #[cfg(feature = "local")]
    flow: local::edit::TextFlow,
    #[cfg(feature = "local")]
    media: local::media::Media,
    #[cfg(feature = "local")]
    prefs: local::settings::Preferences,
    gutter: f32,
    title_focus: bool,
    d: Doc,
    parents: Vec<nested::Parent>,
    formulas: formula::Formulas,
    pending_link: Option<String>,
    editing_url: Option<String>,
    boxes: Option<usize>,
    mark: Option<Mark>,
    info: Info,
    drag: Option<usize>,
    selecting: bool,
    menu: bool,
    choice: usize,
    query: String,
    mention: bool,
    language: bool,
    resize: Option<(usize, usize, f32, Vec<f32>)>,
    scroll_grab: Option<f32>,
    buffer: String,
}
impl Wn {
    fn new() -> Self {
        Self::with_doc(Doc::new())
    }
    fn with_doc(d: Doc) -> Self {
        Self {
            #[cfg(feature = "local")]
            media: Default::default(),
            #[cfg(feature = "local")]
            prefs: Default::default(),
            gutter: 0.,
            #[cfg(feature = "local")]
            flow: Default::default(),
            title_focus: false,
            d,
            parents: vec![],
            formulas: Default::default(),
            pending_link: None,
            editing_url: None,
            boxes: None,
            mark: None,
            info: Info::default(),
            drag: None,
            selecting: false,
            menu: false,
            choice: 0,
            query: String::new(),
            mention: false,
            language: false,
            resize: None,
            scroll_grab: None,
            buffer: String::new(),
        }
    }
    fn finish(&mut self) {
        if let Some(m) = &self.mark {
            let text = m.value.clone();
            self.input(&text, 0, -1, 0, 0)
        }
    }
    fn key(&mut self, k: i32, shift: bool) {
        if k == 16
            && self.mark.is_none()
            && !self.menu
            && self.editing_url.is_none()
            && !self.parents.is_empty()
        {
            self.leave_cell();
            return;
        }
        if k == 36 {
            self.finish();
            self.enter_cell();
            return;
        }
        if self.d.cell().content.is_some()
            && self.d.origin.is_none()
            && self.boxes.is_none()
            && matches!(k,7..=9|13..=15|19..=21|27..=30|33)
        {
            self.enter_cell();
        }
        if self.boxes.is_some() && matches!(k, 8 | 9) {
            self.boxes = None;
            let (a, b) = self.d.bounds();
            let n = self.d.blocks.subtree_end(b.b) - a.b;
            let remaining = self.d.blocks.len() - n;
            let at = a.b.min(remaining.saturating_sub(1));
            self.d.edit(
                a.b,
                n,
                if remaining == 0 {
                    vec![Block::plain(Cell::default())]
                } else {
                    vec![]
                },
                Pos {
                    b: at,
                    ..Default::default()
                },
            );
            return;
        }
        if !matches!(k,13..=15|19..=21|28|29) {
            self.boxes = None;
        }
        if k == 27 && self.d.origin.is_some() {
            self.editing_url = Some(String::new());
            return;
        }
        if k == 27 && self.d.origin.is_none() {
            let pos = self.d.pos;
            let url = self
                .d
                .cell()
                .links()
                .iter()
                .find(|t| !t.mention && t.a <= pos.u && pos.u <= t.b)
                .cloned();
            if let Some(t) = url {
                self.d.pos.anchor = t.a;
                self.d.pos.u = t.b;
                self.editing_url = Some(t.target);
            } else {
                self.editing_url = Some(String::new())
            }
            return;
        }
        if let Some(url) = &mut self.editing_url {
            match k {
                7 => {
                    let t = url.trim().to_owned();
                    if t.is_empty() || rich::safe_url(&t) {
                        let text = if self.d.pos.range().is_empty() {
                            t.as_str()
                        } else {
                            ""
                        };
                        if self.d.origin.is_some() {
                            self.d.link_span(&t)
                        } else {
                            self.d.tagged(text, t.clone(), false)
                        }
                        self.editing_url = None;
                    }
                }
                8 => {
                    url.pop();
                }
                12 => url.clear(),
                16 => self.editing_url = None,
                _ => {}
            }
            return;
        }
        if k == 16 {
            self.mark = None;
            self.menu = false;
            self.drag = None;
            return;
        }
        self.finish();
        if self.menu_key(k) {
            return;
        }
        let d = &mut self.d;
        match k {
            1..=4 => d.navigate(k % 2 == 0, k > 2, shift),
            5 | 6 => {
                if !shift {
                    d.origin = None;
                }
                d.pos.u = if k == 5 { 0 } else { units(&d.cell().s) };
                if !shift {
                    d.pos.anchor = d.pos.u
                }
                d.follow = true;
            }
            7 => d.enter(),
            8 | 9 => d.remove(k == 9),
            10 | 11 => d.history(k == 11),
            12 => {
                let b = d.blocks.len() - 1;
                let c = d.blocks[b].count() - 1;
                let u = units(&d.blocks[b].cells[c].s);
                d.select(Pos::default(), Pos { b, c, u, anchor: u });
            }
            13 => d.format(1),
            14 => d.format(2),
            15 => d.format(8),
            17 => d.tab(shift),
            19 => d.format(32),
            20 => d.format(16),
            21 => d.format(4),
            34 | 35 => {
                use unicode_segmentation::UnicodeSegmentation;
                let mut p = d.pos;
                let cell = d.cell();
                let s = cell.s.as_ref();
                let offset = byte(s, p.u);
                let word = s
                    .split_word_bound_indices()
                    .find(|(i, t)| offset < *i + t.len());
                if k == 34
                    && let Some((i, t)) = word
                {
                    p.anchor = units(&s[..i]);
                    p.u = p.anchor + units(t)
                } else {
                    p.anchor = 0;
                    p.u = units(s)
                }
                d.origin = None;
                d.pos = p;
            }
            30 => d.branch(),
            31 => d.nest(true),
            32 => d.nest(false),
            33 => d.replace("\n"),
            26 => d.merge(),
            28 => d.format(256),
            29 => d.format(512),
            22..=25 => d.grid((k - 22) as usize),
            _ => {}
        }
    }
    fn input(&mut self, s: &str, mode: i32, start: i32, len: i32, caret: i32) {
        if mode == 1 && s.is_empty() {
            self.mark = None;
            return;
        }
        if self.mark.is_none()
            && self.d.origin.is_none()
            && self.boxes.is_none()
            && !self.menu
            && self.editing_url.is_none()
            && (self.d.cell().content.is_some() || s == "/" && self.d.cell().s.is_empty())
        {
            self.enter_cell();
        }
        if mode == 1 {
            self.compose(s, start, len, caret);
            return;
        }
        if s.is_empty() && start < 0 {
            self.mark = None;
            return;
        }
        let composed = self.commit_range(start, len);
        let d = &mut self.d;
        if let Some(url) = &mut self.editing_url {
            url.push_str(s);
            return;
        }
        if self.menu {
            self.filter(s);
            return;
        }
        if !composed
            && self.boxes.is_none()
            && d.origin.is_none()
            && (s == "/"
                && (d.cell().s.is_empty()
                    || self.gutter > 0.
                        && d.blocks[d.pos.b].kind == Kind::P
                        && d.pos.range().is_empty()
                        && d.pos.u == units(&d.cell().s)
                        && d.cell().s.ends_with(char::is_whitespace))
                && matches!(
                    d.blocks[d.pos.b].kind,
                    Kind::P | Kind::Tasks | Kind::Numbers | Kind::Bullets | Kind::Fold
                )
                || s == "@" && d.blocks[d.pos.b].kind != Kind::Code)
        {
            self.show_menu(s.chars().next().unwrap());
            return;
        }
        if self.boxes.take().is_some() {
            let (a, b) = d.bounds();
            let u = units(s);
            d.edit(
                a.b,
                d.blocks.subtree_end(b.b) - a.b,
                vec![Block::plain(Cell {
                    s: s.to_owned().into(),
                    ..Default::default()
                })],
                Pos {
                    b: a.b,
                    c: 0,
                    u,
                    anchor: u,
                },
            );
        } else if composed {
            // Each IME confirmation is a single, separate undo operation.
            d.replace(s)
        } else {
            #[cfg(feature = "local")]
            if self.gutter > 0. {
                self.flow.reset_column();
                d.type_run(s);
                return;
            }
            d.replace(s);
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn wn_new() -> *mut Wn {
    Box::into_raw(Box::new(Wn::new()))
}
/// # Safety
/// Pass null or the unique live pointer returned by wn_new, exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wn_free(p: *mut Wn) {
    if !p.is_null() {
        drop(unsafe { Box::from_raw(p) })
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn wn_key(e: &mut Wn, k: i32, shift: i32) {
    e.key(k, shift != 0)
}
#[unsafe(no_mangle)]
pub extern "C" fn wn_jump(e: &mut Wn, b: usize) {
    e.finish();
    e.editing_url = None;
    e.boxes = None;
    e.menu = false;
    e.d.jump(b.saturating_sub(1))
}
#[unsafe(no_mangle)]
pub extern "C" fn wn_scroll(e: &mut Wn, delta: f32) {
    e.d.scroll = (e.d.scroll + delta).max(0.);
    e.d.follow = false;
    e.menu = false;
}
/// # Safety
/// For nonzero n, p must reference n readable bytes for this call and must
/// not alias the editor. UTF-16 offsets are relative to the active text cell.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wn_input(
    e: &mut Wn,
    p: *const u8,
    n: usize,
    mode: i32,
    start: i32,
    len: i32,
    caret: i32,
) {
    let bytes = if n == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(p, n) }
    };
    if let Ok(s) = std::str::from_utf8(bytes) {
        e.input(s, mode, start, len, caret)
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn wn_info(e: &Wn) -> Info {
    let mut i = e.info;
    let p = e.client_pos();
    i.active = p.b + 1;
    i.total = e.d.blocks.len();
    i.anchor = p.anchor as i32;
    i.head = p.u as i32;
    i.marked = -1;
    i.marklen = 0;
    if let Some(m) = &e.mark {
        i.marked = m.range.start as i32;
        i.marklen = units(&m.value) as i32;
        i.head = i.marked + m.caret as i32;
        i.anchor = i.marked + m.anchor as i32;
    }
    i
}
#[unsafe(no_mangle)]
pub extern "C" fn wn_text(e: &mut Wn, n: &mut usize, sel: i32) -> *const u8 {
    let p = e.client_pos();
    let c = &e.d.blocks[p.b].cells[p.c];
    let r = e
        .mark
        .as_ref()
        .map_or_else(|| p.range(), |m| m.range.clone());
    let a = byte(&c.s, r.start);
    let b = byte(&c.s, r.end);
    e.buffer = if sel != 0 {
        e.d.selected()
    } else {
        let mut s = c.s.to_string();
        if let Some(m) = &e.mark {
            s.replace_range(a..b, &m.value)
        }
        s
    };
    *n = e.buffer.len();
    e.buffer.as_ptr()
}
#[unsafe(no_mangle)]
pub extern "C" fn wn_release_text(e: &mut Wn) {
    // The caller has copied the bytes. Do not pin an arbitrarily large
    // selection or bitmap JSON string until the next clipboard operation.
    if e.buffer.capacity() > 8192 {
        e.buffer = String::new();
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn wn_image() -> *const u8 {
    include_bytes!(concat!(env!("OUT_DIR"), "/image")).as_ptr()
}
#[unsafe(no_mangle)]
/// # Safety
/// The host must keep ctx valid for paint during this call. The callback must
/// consume or copy all borrowed slices synchronously and never reenter e.
pub unsafe extern "C" fn wn_frame(
    e: &mut Wn,
    ctx: *mut c_void,
    paint: ui::Painter,
    w: f32,
    h: f32,
    x: f32,
    y: f32,
    event: i32,
    shift: i32,
) -> i32 {
    let scroll = e.d.scroll;
    unsafe { e.frame(ctx, paint, w, h, x, y, event, shift != 0) };
    i32::from(scroll != e.d.scroll)
}
// Independent of the test runner: compare all parsed blocks, cells and styles.
#[unsafe(no_mangle)]
pub extern "C" fn wn_check(e: &Wn, scenario: i32) -> i32 {
    let indices = match scenario {
        1 => [11, 5000, 10000, 1000, 11],
        2 => [11, 5009, 9969, 1009, 11],
        _ => [1, 5000, 10000, 1000, 1],
    };
    if e.d.blocks.len() != 10000 {
        return 0;
    }
    for (i, (s, actual)) in SOURCE.lines().zip(e.d.blocks.iter()).enumerate() {
        let mut expected = Block::parse(s);
        let count = indices.iter().filter(|&&v| v == i + 1).count() * 30;
        if count > 0 {
            if scenario == 2 && actual.kind != Kind::Code {
                return 0;
            }
            expected.cells[0]
                .s
                .to_mut()
                .insert_str(0, &"测".repeat(count));
        }
        if &expected != actual.as_ref() {
            eprintln!(
                "MISMATCH,block={},kind={:?},expected_units={},actual_units={}",
                i + 1,
                actual.kind,
                units(&expected.cells[0].s),
                units(&actual.cells[0].s)
            );
            return 0;
        }
    }
    1
}
#[cfg(test)]
mod tests;

#[unsafe(no_mangle)]
pub extern "C" fn wn_origin(e: &Wn) -> f32 {
    e.d.scroll
}

#[cfg(feature = "host")]
pub mod host;

#[cfg(feature = "local")]
mod local;
#[cfg(feature = "local")]
pub use local::run_local;
