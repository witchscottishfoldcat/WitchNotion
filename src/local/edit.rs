use super::*;
use crate::model::{Kind, Pos, units};
use std::{ops::Range, time::Instant};

#[derive(Default)]
pub(crate) struct TextFlow {
    pub task: Option<(usize, usize, f32)>,
    pub lines: Vec<Line>,
    pub start: usize,
    pub scroll: f32,
    goal: Option<f32>,
    clicks: Option<(Instant, Point, u8)>,
    pub vertical: Option<(Point, bool)>,
}
pub(crate) struct Line {
    pub block: usize,
    pub cell: usize,
    pub area: Rect,
    pub line: f32,
}
impl TextFlow {
    // Dragging through paragraph spacing must not lose the anchor. Use
    // line geometry from the last layout, corrected for edge scrolling.
    pub fn drag_hit(&self, at: Point, scroll: f32) -> Point {
        let mut point = at;
        let mut best = f32::INFINITY;
        for line in &self.lines {
            let r = line.area;
            let top = r.y + self.scroll - scroll;
            let bottom = top + r.h;
            let dy = (at.y - at.y.clamp(top, bottom)).abs();
            let dx = (at.x - at.x.clamp(r.x, r.x + r.w.max(0.))).abs();
            let cost = dy * 10000. + dx;
            if cost < best {
                best = cost;
                point.x = at.x.clamp(r.x, r.x + (r.w - 0.5).max(0.));
                point.y = at.y.clamp(top + 0.5, bottom - 0.5);
                if at.y < top {
                    point.x = r.x;
                }
                if at.y >= bottom {
                    point.x = r.x + (r.w - 0.5).max(0.);
                }
            }
        }
        if at.y < 50. || point.y < 50. {
            return at;
        }
        point
    }
    pub fn start(&self, choice: usize, n: usize) -> usize {
        self.start
            .min(choice)
            .max(choice.saturating_sub(5))
            .min(n.saturating_sub(6))
    }
    pub fn reset_column(&mut self) {
        self.goal = None;
        self.clicks = None;
    }
    pub fn down(&mut self, p: Point) -> i32 {
        self.goal = None;
        let n = match self.clicks {
            Some((t, q, n))
                if t.elapsed().as_millis() <= 440
                    && (q.x - p.x).abs() < 5.
                    && (q.y - p.y).abs() < 5. =>
            {
                n % 3 + 1
            }
            _ => 1,
        };
        self.clicks = Some((Instant::now(), p, n));
        match n {
            2 => 7,
            3 => 8,
            _ => 1,
        }
    }
}
impl Wn {
    pub(crate) fn multi_click(&mut self, triple: bool) {
        if !self.selecting || self.boxes.is_some() {
            return;
        }
        if !triple {
            let cell = self.d.cell();
            let pos = self.d.pos.u;
            if let Some(tag) = cell
                .links()
                .iter()
                .find(|a| a.mention && a.a <= pos && pos < a.b)
            {
                let (a, b) = (tag.a, tag.b);
                self.d.pos.anchor = a;
                self.d.pos.u = b;
                self.d.origin = None;
                return;
            }
            #[cfg(target_os = "macos")]
            {
                unsafe extern "C" {
                    fn wn_word(
                        data: *const u8,
                        len: usize,
                        at: u32,
                        a: &mut u32,
                        b: &mut u32,
                    ) -> i32;
                }
                let (mut a, mut b) = (0, 0);
                if unsafe { wn_word(cell.s.as_ptr(), cell.s.len(), pos, &mut a, &mut b) } != 0 {
                    self.d.origin = None;
                    self.d.pos.anchor = a;
                    self.d.pos.u = b;
                    return;
                }
            }
        }
        self.key(if triple { 35 } else { 34 }, false)
    }
    pub(crate) fn group(&self) -> Range<usize> {
        let (a, b) = self.d.bounds();
        let mut end = b.b + 1;
        let mut depth = self.d.blocks.level(a.b);
        for i in a.b..=b.b {
            depth = depth.min(self.d.blocks.level(i))
        }
        while end < self.d.blocks.len() && self.d.blocks.level(end) > depth {
            end += 1
        }
        a.b..end
    }
    pub(crate) fn mark(&mut self, anchor: usize, edge: usize) {
        self.selecting = false;
        self.menu = false;
        self.editing_url = None;
        self.d.mark_rows(anchor, edge);
        self.boxes = Some(anchor);
    }
    fn vertical(&mut self, down: bool, extend: bool) {
        let pos = self.d.pos;
        let here = self
            .flow
            .lines
            .iter()
            .find(|r| r.block == pos.b && r.cell == pos.c);
        if let Some(line) = here
            && self.info.h > 0.
        {
            let goal = *self.flow.goal.get_or_insert(self.info.x);
            let y = self.info.y + line.line * if down { 1.5 } else { -0.5 };
            let area = line.area;
            let hit = if y >= area.y && y < area.y + area.h {
                Some((line, y))
            } else {
                self.flow
                    .lines
                    .iter()
                    .filter(|r| {
                        if down {
                            r.area.y >= area.y + area.h - 0.5
                        } else {
                            r.area.y + r.area.h <= area.y + 0.5
                        }
                    })
                    .min_by(|l, r| {
                        let cost = |a: &Line| {
                            (a.area.y + if down { 0. } else { a.area.h } - y).abs() * 10000.
                                + (goal - goal.clamp(a.area.x, a.area.x + a.area.w.max(0.))).abs()
                        };
                        cost(l).total_cmp(&cost(r))
                    })
                    .map(|r| {
                        (
                            r,
                            if down {
                                r.area.y + r.line * 0.5
                            } else {
                                r.area.y + r.area.h - r.line * 0.5
                            },
                        )
                    })
            };
            if let Some((r, y)) = hit {
                self.flow.vertical = Some((
                    Point {
                        x: goal.clamp(r.area.x, r.area.x + (r.area.w - 1.).max(0.)),
                        y,
                    },
                    extend,
                ));
                return;
            }
        }
        self.d.navigate(down, true, extend)
    }
    pub(crate) fn local_key(&mut self, key: Key, m: Modifiers) -> bool {
        if self.mark.is_some() || self.menu || self.editing_url.is_some() {
            return false;
        }
        let cmd = m.control || m.command;
        if !matches!(key, Key::Up | Key::Down) {
            self.flow.goal = None
        }
        self.flow.clicks = None;
        #[cfg(target_os = "macos")]
        let codes = [0, 2, 11, 34, 32, 14, 16, 6];
        #[cfg(target_os = "windows")]
        let codes = [65, 68, 66, 73, 85, 69, 89, 90];
        if cmd
            && let Key::Other(code) = key
            && let Some(i) = codes.iter().position(|c| *c == code)
        {
            match i {
                0 => {
                    if self.boxes.is_none() && self.d.origin.is_none() && self.d.cell().s.is_empty()
                    {
                        self.mark(self.d.pos.b, self.d.pos.b);
                        return true;
                    }
                    let (a, b) = self.d.bounds();
                    if self.boxes.is_some()
                        || self.d.origin.is_some()
                        || a.u == 0 && b.u == units(&self.d.cell().s)
                    {
                        self.mark(0, self.d.blocks.len() - 1)
                    } else {
                        self.d.end_run();
                        self.d.pos.anchor = 0;
                        self.d.pos.u = units(&self.d.cell().s);
                    }
                }
                1 => {
                    let r = self.group();
                    let n = r.len();
                    let start = r.end;
                    self.d.duplicate(r);
                    self.mark(start, start + n - 1)
                }
                2..=5 => {
                    let flag = [1, 2, 32, 4][i - 2];
                    if self.boxes.is_none()
                        && self.d.origin.is_none()
                        && self.d.pos.range().is_empty()
                    {
                        self.d.toggle_style(flag)
                    } else {
                        self.d.end_run();
                        self.d.format(flag)
                    }
                }
                6 | 7 => {
                    self.boxes = None;
                    self.d.history(i == 6 || m.shift)
                }
                _ => return false,
            }
            return true;
        }
        if key == Key::Escape && self.parents.is_empty() {
            if self.boxes.take().is_some() {
                self.d.origin = None;
                self.d.pos.anchor = self.d.pos.u;
            } else {
                let (a, b) = self.d.bounds();
                self.mark(a.b, b.b);
            }
            return true;
        }
        if let Some(anchor) = self.boxes {
            let (a, b) = self.d.bounds();
            let edge = if anchor == a.b { b.b } else { a.b };
            match key {
                Key::Up | Key::Down if m.shift => {
                    let mut j = edge;
                    while let Some(next) =
                        j.checked_add_signed(if key == Key::Down { 1 } else { -1 })
                        && next < self.d.blocks.len()
                    {
                        j = next;
                        if !self.d.heights.hidden(j) {
                            break;
                        }
                    }
                    if !self.d.heights.hidden(j) {
                        self.mark(anchor, j);
                        self.d.follow = true
                    }
                }
                Key::Backspace | Key::Delete => {
                    let range = self.group();
                    self.boxes = None;
                    self.d.delete_group(range, None);
                }
                Key::Enter => {
                    let range = self.group();
                    self.boxes = None;
                    self.d
                        .insert_after(range.end, self.d.blocks.level(range.start))
                }
                Key::Tab => {
                    let range = self.group();
                    let level = self.d.blocks.level(range.start);
                    if m.shift && level > 0
                        || !m.shift
                            && range.start > 0
                            && self.d.blocks.level(range.start - 1) >= level
                            && level < 255
                    {
                        self.d.move_group(
                            range.clone(),
                            range.start,
                            if m.shift { level - 1 } else { level + 1 },
                        );
                        self.mark(anchor, edge)
                    }
                }
                Key::Left | Key::Right | Key::Up | Key::Down => {
                    self.boxes = None;
                    self.d.origin = None;
                    self.d.pos = if matches!(key, Key::Left | Key::Up) {
                        a
                    } else {
                        b
                    };
                    self.d.pos.anchor = self.d.pos.u;
                    self.d.follow = true;
                }
                _ => return false,
            }
            return true;
        }
        if matches!(key, Key::Backspace | Key::Delete) && self.d.cell().content.is_none() {
            if self.d.origin.is_none() && self.d.pos.range().is_empty() {
                if m.command && cfg!(target_os = "macos") {
                    let s = self.d.cell().s.as_ref();
                    let at = crate::model::byte(s, self.d.pos.u);
                    self.d.pos.anchor = if key == Key::Backspace {
                        units(&s[..s[..at].rfind('\n').map_or(0, |n| n + 1)])
                    } else {
                        units(&s[..s[at..].find('\n').map_or(s.len(), |n| at + n)])
                    };
                } else if m.alt || m.control {
                    self.local_key(
                        if key == Key::Backspace {
                            Key::Left
                        } else {
                            Key::Right
                        },
                        Modifiers {
                            alt: true,
                            shift: true,
                            ..Default::default()
                        },
                    );
                }
            }
            self.d.erase(key == Key::Delete);
            return true;
        }
        if matches!(key, Key::Space | Key::Other(_)) {
            return false;
        }
        self.d.end_run();
        match key {
            Key::Enter if m.shift => self.key(33, false),
            Key::Up | Key::Down if !cmd => self.vertical(key == Key::Down, m.shift),
            Key::Left | Key::Right if m.alt || m.control => {
                use unicode_segmentation::UnicodeSegmentation;
                let cell = self.d.cell();
                let mut p = self.d.pos;
                let right = key == Key::Right;
                let words = cell.s.unicode_word_indices();
                let at = crate::model::byte(&cell.s, p.u);
                let byte = if right {
                    words
                        .map(|(i, w)| i + w.len())
                        .find(|i| *i > at)
                        .unwrap_or(cell.s.len())
                } else {
                    words
                        .map(|(i, _)| i)
                        .take_while(|i| *i < at)
                        .last()
                        .unwrap_or(0)
                };
                p.u = cell.snap(units(&cell.s[..byte]));
                p.anchor = p.u;
                self.d.select(if m.shift { self.d.anchor() } else { p }, p);
            }
            Key::Up | Key::Down if cmd => {
                let b = if key == Key::Up {
                    0
                } else {
                    self.d.blocks.len() - 1
                };
                self.d.jump(b);
                if key == Key::Down {
                    let row = &self.d.blocks[self.d.pos.b];
                    self.d.pos.c = row.count() - 1;
                    self.key(6, false);
                }
            }
            _ => return false,
        }
        true
    }
    pub(crate) fn tail_click(&mut self) {
        let last = self.d.blocks.len() - 1;
        let b = &self.d.blocks[last];
        if b.kind == Kind::P && b.cells[0].s.is_empty() {
            self.d.pos = Pos {
                b: last,
                ..Default::default()
            };
            self.d.origin = None;
        } else {
            self.d.insert_after(last + 1, 0)
        }
    }
}
