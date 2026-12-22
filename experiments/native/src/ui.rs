use super::*;
use Kind::*;
pub use witchui_core::raw::Painter;
use witchui_core::raw::{Draw, Surface as Canvas};
const _: () = {
    assert!(std::mem::size_of::<Run>() == std::mem::size_of::<witchui_core::raw::Style>());
    assert!(std::mem::align_of::<Run>() == std::mem::align_of::<witchui_core::raw::Style>());
};
struct Surface(Canvas);
impl std::ops::Deref for Surface {
    type Target = Canvas;
    fn deref(&self) -> &Canvas {
        &self.0
    }
}
impl Surface {
    // All image, text and style slices are owned by this frame or the document.
    // Host renderers copy bytes before deferring a draw.
    #[inline]
    fn send(&self, d: Draw) -> Draw {
        unsafe { self.0.send(d) }
    }
    fn icon(&self, x: f32, y: f32, index: usize, active: bool) {
        let img = icons::icon(index, active);
        self.send(Draw {
            op: 3,
            text: img.bgra.as_ptr(),
            len: 32,
            flags: 32,
            x,
            y,
            w: 16.,
            h: 16.,
            ..Default::default()
        });
    }
}
const FORMAT: [(&str, u32); 5] = [("B", 1), ("I", 2), ("U", 32), ("S", 16), ("<>", 4)];
impl Wn {
    fn menu_position(&self, w: f32, bottom: f32, count: usize) -> (f32, f32) {
        let h = 41. + 32. * count.min(8) as f32;
        let below = self.info.y + self.info.h + 5.;
        let y = if below + h <= bottom {
            below
        } else {
            self.info.y - h - 5.
        };
        (
            self.info.x.min(w - 243.).max(8.),
            y.min(bottom - h).max(50.),
        )
    }
    pub(crate) fn bubble(&self, w: f32, h: f32) -> Option<(f32, f32)> {
        if self.title_focus
            || self.mark.is_some()
            || self.menu
            || self.editing_url.is_some()
            || self.boxes.is_some()
            || self.selecting
            || self.info.h == 0.
            || self.d.origin.is_none() && self.d.pos.range().is_empty()
        {
            return None;
        }
        let (start, end) = self.d.bounds();
        let top = (84. + self.d.inset + self.d.heights.y(start.b) - self.d.scroll).min(self.info.y);
        let bottom = (84. + self.d.inset + self.d.heights.y(end.b + 1) - self.d.scroll)
            .max(self.info.y + self.info.h);
        let y = if top >= 94. {
            top - 42.
        } else if bottom + 38. < h - 35. {
            bottom + 1.
        } else {
            (self.info.y + self.info.h + 5.).min(h - 75.)
        };
        Some((
            (self.info.x - 110.).clamp(self.gutter + 6., (w - 246.).max(self.gutter + 6.)),
            y.clamp(52., (h - 74.).max(52.)),
        ))
    }
    #[allow(clippy::too_many_arguments, reason = "shared C drawing callback ABI")]
    pub(super) unsafe fn frame(
        &mut self,
        ctx: *mut c_void,
        paint: Painter,
        w: f32,
        h: f32,
        x: f32,
        y: f32,
        event: i32,
        shift: bool,
    ) {
        let s = Surface(unsafe { Canvas::new(ctx, paint, x, y) });
        #[cfg(feature = "local")]
        if matches!(event, 0 | 4) {
            self.flow.lines.clear()
        }
        if matches!(event, 0 | 4) {
            self.formulas.begin()
        }
        if event == 1 {
            self.editing_url = None;
            if self.boxes.take().is_some() {
                self.d.origin = None;
                self.d.pos.anchor = self.d.pos.u;
            }
        }
        #[cfg(feature = "local")]
        let (limit, (body_size, body_line), accent) = (
            self.prefs.max_width(),
            self.prefs.body(),
            self.prefs.accent(),
        );
        #[cfg(not(feature = "local"))]
        let (limit, (body_size, body_line), accent) = (716., (16., 24.), 0x367c26);
        let col = (w - self.gutter - 112.).clamp(200., limit);
        let left = ((w + self.gutter - col) / 2.).round();
        let bottom = h - 35.;
        let view = bottom - 50.;
        if event == 1 {
            self.scroll_grab = None;
        }
        if (event == 1 && x >= w - 13. && y >= 50. && y <= bottom)
            || self.scroll_grab.is_some() && matches!(event, 2 | 3)
        {
            let total = self.d.inset + self.d.heights.y(self.d.blocks.len()) + 64.;
            let max_scroll = (total - view).max(0.);
            let thumb = (view * view / total).clamp(22., view.max(22.));
            let travel = (view - thumb).max(1.);
            let top = 50. + travel * self.d.scroll / max_scroll.max(1.);
            let grab = *self.scroll_grab.get_or_insert({
                if y >= top && y <= top + thumb {
                    y - top
                } else {
                    thumb * 0.5
                }
            });
            self.d.scroll = ((y - 50. - grab) / travel).clamp(0., 1.) * max_scroll;
            self.d.follow = false;
            self.menu = false;
            if event == 3 {
                self.scroll_grab = None;
            }
            return;
        }
        if event == 1 {
            self.selecting = false;
            self.drag = None;
            self.finish();
        }
        if event == 1
            && self.gutter == 0.
            && let Some((bx, by)) = self.bubble(w, h)
            && s.inside(bx, by, 236., 36.)
        {
            let ix = ((x - bx - 5.).max(0.) / 28.) as usize;
            match ix {
                0..=4 => self.d.format(FORMAT[ix].1),
                5 => self.d.format(8),
                6 => {
                    #[cfg(feature = "local")]
                    {
                        self.pending_link = Some("inline-color".to_owned())
                    }
                }
                _ => self.key(27, false),
            }
            return;
        }
        if (event == 2 || event == 3) && self.resize.is_some() {
            let (i, j, start, widths) = self.resize.as_ref().unwrap();
            let mut sizes = widths.clone();
            let cw = if self
                .d
                .blocks
                .get(*i)
                .is_some_and(|b| matches!(b.kind, Columns(_)))
            {
                col
            } else {
                col.min(672.)
            };
            let min = (sizes[*j].min(sizes[*j + 1])).min(36. / cw);
            let delta = ((x - start) / cw).clamp(min - sizes[*j], sizes[*j + 1] - min);
            sizes[*j] += delta;
            sizes[*j + 1] -= delta;
            if event == 3 {
                let i = *i;
                self.resize = None;
                if let Some(block) = self.d.blocks.get(i)
                    && matches!(block.kind, Table | Columns(_))
                {
                    let mut b = block.clone();
                    b.extras.get_or_insert_with(Default::default).widths = sizes;
                    self.d.edit(
                        i,
                        1,
                        vec![b],
                        Pos {
                            b: i,
                            ..Default::default()
                        },
                    );
                }
                return;
            }
        }
        if self.resize.is_some() && event == 1 {
            self.resize = None
        }
        if event == 1 && self.menu && self.gutter == 0. {
            let (menu_x, menu_y) = self.menu_position(w, bottom, self.options().len());
            self.menu = false;
            let start = self.choice.saturating_sub(7);
            for (i, _) in self.options().iter().skip(start).take(8).enumerate() {
                if s.inside(menu_x, menu_y + 34. + i as f32 * 32., 236., 32.) {
                    self.choose(start + i);
                    return;
                }
            }
        }
        if event == 1 && y < 50. && !self.parents.is_empty() && x < self.gutter + 330. {
            self.leave_cell();
            return;
        }
        if event == 1 && y < 50. {
            for (i, (a, ww, _)) in nav(w).iter().enumerate() {
                if s.inside(*a, 6., *ww, 38.) {
                    match i {
                        0 => self.key(10, false),
                        1 => self.key(11, false),
                        _ => wn_jump(self, [1, 1000, 5000, usize::MAX][i - 2]),
                    }
                    return;
                }
            }
            return;
        }
        let client = self.client_pos();
        let d = &mut self.d;
        let total = d.inset + d.heights.y(d.blocks.len());
        if d.follow {
            let active = &d.blocks[client.b];
            let row_y = if active.list() && active.count() > 64 {
                d.list_rows
                    .as_ref()
                    .and_then(|rows| rows.offset(client))
                    .unwrap_or(client.c as f32 * 30.)
            } else {
                0.
            };
            let t = d.inset + d.heights.y(client.b) + row_y;
            if t < d.scroll - 30. || t > d.scroll + view - 60. {
                d.scroll = (t - 24.).max(0.);
            }
        }
        d.scroll = d.scroll.clamp(0., (total + 64. - view).max(0.));
        let first = d.heights.at((d.scroll - d.inset - 34.).max(0.));
        d.blocks.prepare(first);
        let mut top = 84. + d.inset + d.heights.y(first) - d.scroll;
        self.info.visible = 0;
        self.info.h = 0.;
        s.send(Draw {
            op: 4,
            x: 0.,
            y: 50.,
            w,
            h: view,
            ..Default::default()
        });
        let mut target = None;
        for i in first..d.blocks.len() {
            if top >= bottom {
                break;
            }
            if d.heights.hidden(i) {
                continue;
            }
            let indent = (d.blocks.level(i) as f32 * 24.).min((col - 195.).max(0.));
            let left = left + indent;
            let col = col - indent;
            self.info.visible += 1;
            let block = &d.blocks[i];
            let k = block.kind;
            let mut cy = top;
            let mut row_end = cy;
            let mut pic = false;
            let (lo, hi) = d.bounds();
            let boxed = self.boxes.is_some() && i >= lo.b && i <= hi.b;
            if boxed {
                s.rect(
                    left - 6.,
                    top - 2.,
                    col + 12.,
                    d.heights.y(i + 1) - d.heights.y(i),
                    0xe8f5dd,
                    4.,
                );
            }
            if k == P
                && block.cells[0].s.contains("$$")
                && d.part(i, 0).is_none_or(|r| r.is_empty())
                && (d.pos.b != i || self.mark.is_none())
                && let Some(flow) = s.inline_math(
                    &mut self.formulas,
                    &block.cells[0],
                    (left, cy, col),
                    (d.pos.b == i).then_some(d.pos.u),
                )
            {
                if let Some((x, y, h)) = flow.caret {
                    self.info.x = x;
                    self.info.y = y;
                    self.info.h = h
                }
                if (event == 1 || event == 2 && self.selecting)
                    && y >= 50.
                    && y < bottom
                    && let Some(u) = flow.hit
                {
                    let u = block.cells[0].snap(u);
                    let p = Pos {
                        b: i,
                        c: 0,
                        u,
                        anchor: u,
                    };
                    let origin = if event == 2 || shift { d.anchor() } else { p };
                    d.select(origin, p);
                    self.selecting = true;
                    d.follow = true;
                    return;
                }
                cy = flow.end_y;
                pic = true;
            }
            if k == Math
                && let Some(a) = self.formulas.get(&block.cells[0].s)
            {
                let width = (a.width as f32 * 0.5).min(col - 16.);
                let height = width * a.height as f32 / a.width as f32;
                s.send(Draw {
                    op: 3,
                    text: a.bgra.as_ptr(),
                    len: a.width as usize,
                    flags: a.height,
                    x: (w + self.gutter - width) / 2.,
                    y: cy + 6.,
                    w: width,
                    h: height,
                    ..Default::default()
                });
                if event == 1 && s.inside(left, cy, col, height + 12.) {
                    let u = units(&block.cells[0].s);
                    d.select(
                        Pos {
                            b: i,
                            ..Default::default()
                        },
                        Pos {
                            b: i,
                            u,
                            ..Default::default()
                        },
                    );
                    return;
                }
                cy += height + 12.;
                pic = d.pos.b != i;
            }
            if k == Picture {
                cy += 2.;
                let asset = block.extras.as_ref().and_then(|e| e.image.as_ref());
                #[cfg(feature = "local")]
                let cached = block
                    .extras
                    .as_ref()
                    .and_then(|e| e.asset.as_deref())
                    .and_then(|key| self.media.get(key));
                #[cfg(feature = "local")]
                let asset = cached.as_ref().or(asset);
                #[cfg(feature = "local")]
                if asset.is_none() && block.extras.as_ref().is_some_and(|e| e.asset.is_some()) {
                    s.label(left, cy, col, "图片资源不可用", 14., 0xbc3f46, 0);
                    cy += 40.;
                    d.heights.set(i, cy - top);
                    top = cy;
                    continue;
                }
                let ww = col.min(asset.map_or(672., |p| p.width.min(672) as f32));
                let hh = ww * asset.map_or(98. / 672., |p| p.height as f32 / p.width as f32);
                s.send(Draw {
                    op: 3,
                    text: asset.map_or(std::ptr::null(), |p| p.bgra.as_ptr()),
                    len: asset.map_or(0, |p| p.width as usize),
                    flags: asset.map_or(0, |p| p.height),
                    x: (w + self.gutter - ww) / 2.,
                    y: cy,
                    w: ww,
                    h: hh,
                    ..Default::default()
                });
                cy += hh + 19.;
                pic = true;
            } else if k == Rule {
                s.rect(left, cy + 9., col, 1., 0xdce4da, 0.);
                cy += 28.;
                pic = true;
            }
            if k == Code {
                cy += 36.;
            }
            let grid = matches!(k, Table | Columns(_));
            let cols = block.cols();
            let mut widths = if grid { block.widths() } else { Vec::new() };
            let cw = if k == Table { col.min(672.) } else { col };
            let gx = if k == Table { left + 6. } else { left };
            if grid {
                if let Some((idx, j, start, base)) = &self.resize
                    && *idx == i
                    && base.len() == cols
                {
                    let min = base[*j].min(base[*j + 1]).min(36. / cw);
                    let delta = ((x - start) / cw).clamp(min - base[*j], base[*j + 1] - min);
                    widths[*j] += delta;
                    widths[*j + 1] -= delta;
                }
                if k == Table {
                    cy += 12.;
                }
            }
            let grid_top = cy;
            let mut edges = Vec::new();
            if grid {
                let mut heights = vec![35f32; block.count() / cols];
                for (j, cell) in block.cells.iter().enumerate() {
                    if block.master(j) != j {
                        continue;
                    }
                    let [r, c, end, last] = block.span(j);
                    let width = (cw * widths[c..=last].iter().sum::<f32>() - 20.).max(1.);
                    let mut measure = Draw {
                        op: 6,
                        w: width,
                        h: if k == Table { 23. } else { 24. },
                        size: if k == Table { 14. } else { 16. },
                        flags: u32::from(k == Table && r == 0),
                        color: 0x252933,
                        text: cell.s.as_ptr(),
                        len: cell.s.len(),
                        styles: cell.runs.as_ptr().cast(),
                        count: cell.runs.len(),
                        ..Default::default()
                    };
                    unsafe { s.invoke(&mut measure) };
                    let extra =
                        (measure.height + 12. - heights[r..=end].iter().sum::<f32>()).max(0.);
                    heights[end] += extra;
                }
                edges.push(grid_top);
                for h in heights {
                    edges.push(edges.last().unwrap() + h);
                }
            }
            if !pic {
                let mut counters = [0usize; 9];
                let long = block.list() && block.count() > 64;
                let rows = if long {
                    ListRows::ensure(&mut d.list_rows, i, block, col);
                    d.list_rows.as_ref()
                } else {
                    None
                };
                let first_cell = rows
                    .as_ref()
                    .map_or(0, |r| r.heights.at((48. - cy).max(0.)));
                if let Some(r) = &rows {
                    cy += r.heights.y(first_cell)
                }
                for c in first_cell..block.count() {
                    if long && cy > bottom + 2. {
                        break;
                    }
                    let row_top = cy;
                    let cell = &block.cells[c];
                    let mut last_col = 0;
                    if grid {
                        let [row, j, end, last] = block.span(c);
                        if row * cols + j != c {
                            continue;
                        }
                        last_col = last;
                        cy = edges[row];
                        row_end = edges[end + 1];
                    }
                    let active = client.b == i && client.c == c;
                    let (mut tx, mut width, mut size, mut line, mut flags) =
                        (left, col, body_size, body_line, 0);
                    let mut color = 0x252933;
                    match k {
                        H1 => {
                            size = 30.;
                            line = 39.;
                            flags = 1
                        }
                        H2 => {
                            size = 24.;
                            line = 33.;
                            flags = 1
                        }
                        Heading(_) => {
                            size = 20.;
                            line = 26.;
                            flags = 1;
                        }
                        Math => {
                            size = 19.;
                            line = 33.;
                            flags = 2;
                            tx += 30.;
                            width -= 60.;
                            color = 0x415849;
                        }
                        Code => {
                            size = 14.;
                            line = 20.;
                            flags = 4;
                            tx += 24.;
                            width -= 48.;
                        }
                        Quote => {
                            color = 0x456b38;
                            tx += 25.;
                            width -= 49.;
                        }
                        Table | Columns(_) => {
                            let j = c % cols;
                            tx = gx + widths[..j].iter().sum::<f32>() * cw + 10.;
                            width = (cw * widths[j..=last_col].iter().sum::<f32>() - 20.).max(1.);
                            if k == Table {
                                line = 23.;
                                size = 14.;
                                if c < cols {
                                    flags = 1;
                                }
                            }
                        }
                        Tasks | Bullets | Numbers | Fold => {
                            let role = cell.role.unwrap_or(k);
                            let left = left + cell.depth as f32 * 22.;
                            let gutter = block.marker_width(c);
                            tx += gutter + cell.depth as f32 * 22.;
                            width -= gutter + cell.depth as f32 * 22.;
                            let depth = usize::from(cell.depth.min(8));
                            counters[depth + 1..].fill(0);
                            if role == Numbers {
                                counters[depth] += 1
                            } else {
                                counters[depth] = 0
                            }
                            if cell.depth > 0 {
                                s.rect(left - 10., cy, 1., 27., 0xe0e8df, 0.)
                            }
                            if role == Tasks {
                                let fill = if cell.checked { accent } else { 0x81917e };
                                #[cfg(feature = "local")]
                                let pulse = self
                                    .flow
                                    .task
                                    .filter(|(row, col, _)| *row == i && *col == c)
                                    .map_or(0., |(_, _, v)| v);
                                #[cfg(not(feature = "local"))]
                                let pulse = 0_f32;
                                #[cfg(feature = "local")]
                                if pulse > 0. {
                                    let halo =
                                        witchui::motion::color(0xffffff, accent, pulse * 0.17);
                                    s.rect(left + 1., cy + 1., 22., 22., halo, 8.);
                                }
                                let inset = pulse.round();
                                s.rect(
                                    left + 4. + inset,
                                    cy + 4. + inset,
                                    16. - 2. * inset,
                                    16. - 2. * inset,
                                    fill,
                                    4.,
                                );
                                if cell.checked {
                                    s.label(left + 6., cy + 1., 16., "✓", 13., 0xffffff, 1);
                                    color = 0x738171;
                                    flags |= 16;
                                } else {
                                    s.rect(
                                        left + 5.5 + inset,
                                        cy + 5.5 + inset,
                                        13. - 2. * inset,
                                        13. - 2. * inset,
                                        0xffffff,
                                        2.5,
                                    )
                                }
                            } else {
                                let marker = match role {
                                    Numbers => format!(
                                        "{}.",
                                        if long {
                                            d.list_rows.as_ref().unwrap().numbers[c]
                                        } else {
                                            counters[depth]
                                        }
                                    ),
                                    H1 | H2 | Heading(_) => {
                                        size = 20.;
                                        line = 28.;
                                        flags = 1;
                                        "".into()
                                    }
                                    P => "".into(),
                                    Quote => {
                                        s.rect(left + 6., cy, 3., 24., 0x95c86b, 0.);
                                        "".into()
                                    }
                                    Code => {
                                        flags = 4;
                                        size = 14.;
                                        "".into()
                                    }
                                    Bullets if cell.depth % 2 == 1 => "◦".into(),
                                    Fold if c > 0 => "".into(),
                                    Fold if block.open => "▾".into(),
                                    Fold => "▸".into(),
                                    _ => "•".into(),
                                };
                                s.label(left + 5., cy, gutter - 6., &marker, 16., 0x56734b, 0);
                            }
                            if event == 1
                                && y >= 50.
                                && y < bottom
                                && s.inside(left, cy, 26., 26.)
                                && (role == Tasks || role == Fold && c == 0)
                            {
                                d.toggle(i, c);
                                return;
                            }
                        }
                        _ => {}
                    }
                    let mut preview;
                    let mut runs;
                    let syntax;
                    let mut shown = cell;
                    let (mut anchor, mut head) = (-1, -1);
                    if active && !self.title_focus && (self.boxes.is_none() || self.mark.is_some())
                    {
                        anchor = d.pos.anchor as i32;
                        head = d.pos.u as i32;
                        if let Some(m) = &self.mark {
                            preview = cell.clone();
                            let r = &m.range;
                            preview.replace(r.start, r.end, &m.value);
                            preview.runs.push(Run {
                                a: r.start,
                                b: r.start + units(&m.value),
                                color: 0,
                                flags: 32,
                            });
                            shown = &preview;
                            head = (r.start + m.caret) as i32;
                            anchor = (r.start + m.anchor) as i32;
                        }
                    }
                    if let Some(r) = d.part(i, c)
                        && d.origin.is_some()
                        && self.boxes.is_none()
                        && self.mark.is_none()
                    {
                        anchor = r.start as i32;
                        head = r.end as i32;
                        if !active && r.is_empty() {
                            anchor = -1;
                            head = -1;
                        }
                    }
                    let styles = if k == Code {
                        syntax = syntax::highlight(block.language(), &shown.s);
                        if shown.runs.is_empty() {
                            syntax.as_ref()
                        } else {
                            runs = syntax.as_ref().clone();
                            runs.extend_from_slice(&shown.runs);
                            &runs
                        }
                    } else {
                        &shown.runs
                    };
                    let mut links;
                    let styles = if shown.links().is_empty() {
                        styles.as_slice()
                    } else {
                        links = styles.to_vec();
                        for t in shown.links() {
                            links.push(Run {
                                a: t.a,
                                b: t.b,
                                flags: if t.mention {
                                    rich::MENTION
                                } else {
                                    rich::LINK | 32
                                },
                                color: accent,
                            })
                        }
                        &links
                    };
                    let ty = cy + if k == Table { 6. } else { 0. };
                    let mut cmd = Draw {
                        op: 2,
                        x: tx,
                        y: ty,
                        w: width,
                        h: line,
                        size,
                        color,
                        flags,
                        text: shown.s.as_ptr(),
                        len: shown.s.len(),
                        styles: styles.as_ptr().cast(),
                        count: styles.len(),
                        anchor,
                        head,
                        ..Default::default()
                    };
                    if k == Code || grid {
                        if k == Code {
                            cmd.height = s.code_lines(&cmd, &shown.s, styles, true).height;
                            s.rect(left, top, col, cmd.height + 72., 0xf5f7f3, 10.);
                            if s.inside(left, top, col, cmd.height + 72.) {
                                s.label(
                                    left + 22.,
                                    top + 6.,
                                    156.,
                                    &format!("{} ▾", block.language()),
                                    12.,
                                    0x606d63,
                                    0,
                                );
                                if event == 1 && y >= 50. && s.inside(left, top, 170., 30.) {
                                    d.pos = Pos {
                                        b: i,
                                        ..Default::default()
                                    };
                                    d.origin = None;
                                    self.show_menu('#');
                                    return;
                                }
                            }
                        } else {
                            if last_col + 1 < cols
                                && event == 1
                                && y >= 50.
                                && s.inside(tx + width + 7., cy, 6., row_end - cy)
                            {
                                self.resize = Some((i, last_col, x, widths));
                                return;
                            }
                            if k == Table {
                                s.rect(tx - 10., cy, width + 20., row_end - cy, 0xdce4da, 0.);
                                s.rect(
                                    tx - 9.,
                                    cy + 1.,
                                    width + 18.,
                                    row_end - cy - 2.,
                                    if d.pos.b == i
                                        && d.rect()
                                            .is_some_and(|r| crate::grid::contains(r, c, cols))
                                    {
                                        0xe3f3d4
                                    } else if c < cols {
                                        0xf5f7f3
                                    } else {
                                        0xffffff
                                    },
                                    0.,
                                );
                            } else if !c.is_multiple_of(cols) {
                                s.rect(tx - 10., cy, 1., row_end - cy, 0xdce4da, 0.)
                            }
                        }
                    }
                    if active && shown.s.is_empty() && k == P && !self.menu {
                        s.label(
                            tx,
                            ty,
                            width,
                            "写点什么，或输入 / 插入内容块…",
                            16.,
                            0x939f91,
                            0,
                        )
                    }
                    if grid && s.inside(tx - 10., cy, width + 20., row_end - cy) {
                        let edge = tx + width - 10.;
                        s.rect(edge, row_end - 18., 17., 17., 0xe7f4db, 4.);
                        s.label(edge + 2., row_end - 19., 16., "↗", 12., accent, 1);
                        if event == 1
                            && y > 50.
                            && y < bottom
                            && s.inside(edge, row_end - 18., 17., 17.)
                        {
                            d.pos = Pos {
                                b: i,
                                c,
                                ..Default::default()
                            };
                            d.origin = None;
                            self.enter_cell();
                            return;
                        }
                    }
                    let result = if k == Code {
                        s.code_lines(&cmd, &shown.s, styles, false)
                    } else {
                        s.send(cmd)
                    };
                    let hh = result.height.max(line);
                    #[cfg(feature = "local")]
                    if self.gutter > 0. {
                        if matches!(event, 0 | 4) {
                            self.flow.lines.push(crate::local::edit::Line {
                                block: i,
                                cell: c,
                                area: witchui::Rect::new(tx, ty, width, hh),
                                line,
                            });
                        }
                        if event == 6 && s.inside(tx, ty, width, hh) {
                            let u = cell.snap(result.hit.max(0) as u32);
                            let p = Pos {
                                b: i,
                                c,
                                u,
                                anchor: u,
                            };
                            let base = if shift { d.anchor() } else { p };
                            d.select(base, p);
                            return;
                        }
                    }
                    if active {
                        self.info.x = result.cx;
                        self.info.y = result.cy;
                        self.info.h = line;
                    }
                    if k == Quote {
                        s.rect(left, cy, 4., hh, accent, 2.);
                    }
                    if matches!(event, 1 | 5)
                        && s.inside(tx, ty, width, hh)
                        && let Some(link) = cell.links().iter().find(|t| {
                            t.mention
                                && (t.target.starts_with("page:")
                                    || rich::block_link(&t.target).is_some())
                                && t.a <= result.hit as u32
                                && (result.hit as u32) < t.b
                        })
                    {
                        self.pending_link = Some(link.target.clone());
                        return;
                    }
                    if event == 5
                        && s.inside(tx, ty, width, hh)
                        && let Some(link) = cell.links().iter().find(|t| {
                            !t.mention && t.a <= result.hit as u32 && (result.hit as u32) < t.b
                        })
                        && rich::safe_url(&link.target)
                    {
                        self.pending_link = Some(link.target.clone());
                        return;
                    }
                    if (event == 1 || event == 2 && self.selecting && self.boxes.is_none())
                        && y >= 50.
                        && y < bottom
                        && (s.inside(tx - 4., ty - 3., width + 8., hh + 6.)
                            || grid && s.inside(tx - 10., cy, width + 20., row_end - cy)
                            || event == 2 && !grid && y >= ty && y < ty + hh)
                    {
                        let u = cell.snap(result.hit.max(0) as u32);
                        let p = Pos {
                            b: i,
                            c,
                            u,
                            anchor: u,
                        };
                        let base = if shift || event == 2 { d.anchor() } else { p };
                        d.select(base, p);
                        self.selecting = true;
                        d.follow = event != 2;
                        return;
                    }
                    if grid {
                        if c % cols == cols - 1 {
                            cy = row_end
                        }
                    } else {
                        cy += hh
                            + if matches!(k, Tasks | Bullets | Numbers | Fold) {
                                6.
                            } else {
                                0.
                            };
                    }
                    if long {
                        d.list_rows.as_mut().unwrap().heights.set(c, cy - row_top)
                    }
                }
                if long {
                    cy = top + d.list_rows.as_ref().unwrap().heights.total()
                }
            }
            if grid {
                cy = *edges.last().unwrap();
            }
            cy += match k {
                Rule | Picture => 0.,
                Tasks => 16.,
                Bullets | Numbers | Fold => 10.,
                Code => 49.,
                Table if d.pos.b == i && !self.menu => 30.,
                Table => 17.,
                H2 if d.blocks.get(i + 1).is_some_and(|b| b.kind == Tasks) => 15.,
                H2 => 21.,
                H1 => 16.,
                _ => 16.,
            };
            if d.pos.b == i && k == Table && !self.menu {
                for (index, name) in ["＋行", "－行", "＋列", "－列", "合/拆"].iter().enumerate()
                {
                    let xx = gx + cw - 220. + index as f32 * 44.;
                    let yy = cy - 27.;
                    s.rect(xx, yy, 43., 23., 0xe7f4db, 6.);
                    s.label(xx + 5., yy + 2., 40., name, 12., accent, 0);
                    if event == 1 && y >= 50. && y < bottom && s.inside(xx, yy, 43., 23.) {
                        if index == 4 {
                            d.merge()
                        } else {
                            d.grid(index);
                        }
                        return;
                    }
                }
            }
            d.heights.set(i, cy - top);
            if y >= 50. && y < bottom && y >= top && y < cy {
                target = Some(i);
                #[cfg(feature = "local")]
                if self.gutter > 0.
                    && (event == 1 || event == 2 && self.selecting)
                    && x >= left
                    && x <= left + col
                    && !matches!(k, Picture | Rule | Columns(_) | Table)
                    && y >= cy - 16.
                {
                    let c = block.count() - 1;
                    let u = units(&block.cells[c].s);
                    let pos = Pos {
                        b: i,
                        c,
                        u,
                        anchor: u,
                    };
                    let anchor = if event == 2 || shift { d.anchor() } else { pos };
                    d.select(anchor, pos);
                    d.follow = event != 2;
                    self.selecting = true;
                    return;
                }
                if event == 1
                    && (x < left - 34. || x > left + col + 6. || matches!(k, Picture | Rule))
                {
                    self.boxes = Some(i);
                    self.selecting = true;
                }
                if self.selecting
                    && matches!(event, 1 | 2)
                    && let Some(a) = self.boxes
                {
                    let first = a.min(i);
                    let last = a.max(i);
                    let c = d.blocks[last].count() - 1;
                    let u = units(&d.blocks[last].cells[c].s);
                    d.select(
                        Pos {
                            b: first,
                            ..Default::default()
                        },
                        Pos {
                            b: last,
                            c,
                            u,
                            anchor: u,
                        },
                    );
                    return;
                }
                if self.gutter == 0. && x >= left - 33. && x < left && event == 1 {
                    self.drag = Some(i);
                    return;
                }
                if self.gutter == 0. && x >= left - 36. && x <= left + col {
                    s.label(left - 25., top, 24., "⠿", 18., 0x818c9e, 0);
                }
                if self.drag.is_some() {
                    s.rect(left, top, col, 2., accent, 0.)
                }
            }
            top = cy;
        }
        s.send(Draw {
            op: 5,
            ..Default::default()
        });
        #[cfg(feature = "local")]
        if self.gutter > 0.
            && event == 1
            && target.is_none()
            && y >= top
            && y < bottom
            && x >= left - 10.
            && x < left + col + 10.
        {
            self.tail_click();
            return;
        }
        if event == 3 {
            self.selecting = false;
            if let (Some(i), Some(j)) = (self.drag.take(), target) {
                d.reorder(i, j)
            }
        }
        if event == 4 && d.follow && self.info.h > 0. {
            if self.info.y + self.info.h > bottom - 4. {
                d.scroll += self.info.y + self.info.h - bottom + 10.;
            } else if self.info.y < 52. {
                d.scroll = (d.scroll + self.info.y - 57.).max(0.);
            }
            d.follow = false;
        }
        let bar = (view * view / (total + 64.)).clamp(22., view.max(22.));
        // The scroll indicator is a distinct command, never part of the
        // scrolled content. Its x range stays outside the editable column.
        if self.gutter == 0. || total + 64. > view {
            s.send(Draw {
                op: 8,
                x: w - 8.,
                y: 50. + ((view - bar) * d.scroll / (total + 64. - view).max(1.)).round(),
                w: 4.,
                h: bar.round(),
                color: 0xc3cec1,
                size: 2.,
                ..Default::default()
            });
        }
        if self.gutter == 0. {
            s.rect(0., 0., w, 50., 0xffffff, 0.);
            s.rect(0., 49., w, 1., 0xeceeea, 0.);
            s.rect(18., 12., 25., 25., 0x155f53, 7.);
            s.label(23., 14., 19., "W", 14., 0xffffff, 1);
            s.label(53., 14., 118., "WitchNotion", 15., 0x222b29, 1);
            if let Some(parent) = self.parents.last() {
                s.rect(16., 7., 337., 36., 0xf1f7f4, 6.);
                s.label(
                    26.,
                    14.,
                    315.,
                    &format!("‹ 返回   /   {}   ·   Esc", parent.label),
                    14.,
                    0x155f53,
                    1,
                );
            } else {
                s.label(158., 15., 192., "体验文档 · 关闭后不保存", 13., 0x838b87, 0);
            }
            for (a, ww, label) in nav(w) {
                if s.inside(a, 9., ww, 32.) {
                    s.rect(a, 10., ww, 30., 0xe8f3ef, 6.)
                }
                s.label(a + 9., 15., ww, label, 13., 0x39554d, 0);
            }
            s.rect(w - 227., 16., 1., 16., 0xe0e7e4, 0.);
            s.rect(0., bottom, w, 35., 0xfafbfa, 0.);
            s.rect(0., bottom, w, 1., 0xe6ebe8, 0.);
            s.label(
                self.gutter + 20.,
                bottom + 9.,
                340.,
                &if self.gutter > 0. {
                    format!("第 {} 块   /   共 {} 块", d.pos.b + 1, d.blocks.len())
                } else {
                    format!(
                        "位置 {} / {} 块    ·    排版 {} 块",
                        first + 1,
                        d.blocks.len(),
                        self.info.visible
                    )
                },
                12.,
                0x535f70,
                0,
            );
        }
        if self.gutter == 0.
            && let Some((bx, by)) = self.bubble(w, h)
        {
            s.rect(bx, by, 236., 36., 0xbecde2, 9.);
            s.rect(bx + 1., by + 1., 234., 34., 0xffffff, 8.);
            for (j, (_, flag)) in FORMAT.iter().enumerate() {
                let xx = bx + 5. + j as f32 * 28.;
                let selected = self
                    .d
                    .cell()
                    .runs
                    .iter()
                    .any(|r| r.a <= self.d.pos.u && r.b >= self.d.pos.u && r.flags & flag != 0);
                if selected || s.inside(xx, by + 4., 28., 28.) {
                    s.rect(xx, by + 4., 28., 28., 0xdceaff, 5.)
                }
                s.icon(xx + 6., by + 10., j, selected);
            }
            for (i, t) in ["H", "A", "链接"].iter().enumerate() {
                let xx = bx + 145. + 28. * i as f32;
                if s.inside(xx, by + 4., 28., 28.) {
                    s.rect(xx, by + 4., 28., 28., 0xdceaff, 5.)
                }
                if i == 0 {
                    s.rect(xx + 5., by + 9., 18., 18., 0xffedac, 4.)
                }
                if i == 1 {
                    s.rect(xx + 6., by + 26., 16., 2., accent, 1.)
                }
                s.label(
                    xx + if i == 2 { 1. } else { 9. },
                    by + 8.,
                    32.,
                    t,
                    13.,
                    0x374b66,
                    1,
                );
            }
        }
        if let Some(url) = &self.editing_url {
            let x = self.info.x.min(w - 375.).max(6.);
            let y = (self.info.y + 27.).min(bottom - 65.).max(52.);
            s.rect(x, y, 368., 60., 0xdce4da, 7.);
            s.rect(x + 1., y + 1., 366., 58., 0xffffff, 6.);
            s.label(
                x + 12.,
                y + 6.,
                335.,
                "链接  ·  回车确认，清空后回车移除",
                12.,
                0x606d63,
                0,
            );
            let short = url
                .chars()
                .rev()
                .take(34)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<String>();
            s.label(
                x + 12.,
                y + 28.,
                344.,
                if url.is_empty() { "https://" } else { &short },
                13.,
                accent,
                0,
            );
        }
        if self.menu && self.gutter == 0. {
            let items = self.options();
            // On a jump followed by typing before the next frame, use the new
            // caret geometry from this display pass instead of the last frame.
            let (menu_x, menu_y) = self.menu_position(w, bottom, items.len());
            let start = self.choice.saturating_sub(7);
            let height = 41. + items.len().min(8) as f32 * 32.;
            s.rect(menu_x, menu_y, 236., height, 0xd3ddef, 8.);
            s.rect(menu_x + 1., menu_y + 1., 234., height - 2., 0xffffff, 7.);
            let title = if self.mention {
                "提及"
            } else if self.language {
                "代码语言"
            } else {
                "插入内容块"
            };
            s.label(
                menu_x + 12.,
                menu_y + 8.,
                215.,
                &format!(
                    "{title}  {}   {}/{}",
                    self.query,
                    self.choice + 1,
                    items.len()
                ),
                12.,
                0x71817b,
                0,
            );
            for (i, (_, name)) in items.iter().skip(start).take(8).enumerate() {
                let b = menu_y + 34. + i as f32 * 32.;
                if self.choice == start + i || s.inside(menu_x, b, 236., 32.) {
                    s.rect(menu_x + 5., b, 226., 31., 0xd3e3fd, 4.)
                }
                let k = items[start + i].0;
                s.icon(
                    menu_x + 14.,
                    b + 8.,
                    if self.mention { 25 } else { icons::index(k) },
                    self.choice == start + i,
                );
                s.label(menu_x + 42., b + 4., 188., name, 14., 0x263652, 0);
            }
        }
    }
}
pub(super) fn nav(w: f32) -> [(f32, f32, &'static str); 6] {
    [
        (w - 327., 46., "撤销"),
        (w - 281., 46., "重做"),
        (w - 216., 46., "开头"),
        (w - 170., 55., "1,000"),
        (w - 115., 55., "5,000"),
        (w - 60., 50., "末尾"),
    ]
}
// Inline math keeps source offsets in the original cell. A caret inside
// the delimiters temporarily exposes the source for normal text/IME editing.
struct Flow {
    end_y: f32,
    hit: Option<u32>,
    caret: Option<(f32, f32, f32)>,
}
impl Surface {
    fn inline_math(
        &self,
        cache: &mut formula::Formulas,
        cell: &Cell,
        area: (f32, f32, f32),
        cursor: Option<u32>,
    ) -> Option<Flow> {
        use unicode_segmentation::UnicodeSegmentation;
        let (x, y, width) = area;
        let source = cell.s.as_ref();
        let spans = formula::ranges(source);
        if spans.is_empty()
            || spans
                .iter()
                .any(|r| cursor.is_some_and(|u| u > r.start && u < r.end))
        {
            return None;
        }
        let mut rows = vec![(0f32, 24f32)];
        let mut runs = vec![];
        let mut offset = 0;
        for range in spans
            .into_iter()
            .chain(std::iter::once(units(source)..units(source)))
        {
            let text = &source[byte(source, offset)..byte(source, range.start)];
            for word in text.split_word_bounds() {
                if word == "\n" {
                    rows.push((0., 24.));
                    offset += 1;
                    continue;
                }
                let mut remaining = word;
                while !remaining.is_empty() {
                    let mut n = remaining.len();
                    let mut part;
                    let mut w;
                    loop {
                        part = cell.slice(offset, offset + units(&remaining[..n]));
                        for l in part.links().to_owned() {
                            part.runs.push(Run {
                                a: l.a,
                                b: l.b,
                                flags: 32,
                                color: 0x367c26,
                            });
                        }
                        w = self
                            .send(Draw {
                                op: 7,
                                w: 1e6,
                                h: 24.,
                                size: 16.,
                                color: 0x252933,
                                text: part.s.as_ptr(),
                                len: part.s.len(),
                                styles: part.runs.as_ptr().cast(),
                                count: part.runs.len(),
                                ..Default::default()
                            })
                            .cx;
                        if w <= width {
                            break;
                        }
                        let short = remaining[..n]
                            .grapheme_indices(true)
                            .nth(remaining[..n].graphemes(true).count() / 2)
                            .map_or(0, |(a, _)| a);
                        if short == 0 {
                            break;
                        }
                        n = short;
                    }
                    if rows.last()?.0 + w > width && rows.last()?.0 > 0. {
                        rows.push((0., 24.))
                    }
                    let end = offset + units(&part.s);
                    runs.push((
                        rows.len() - 1,
                        rows.last()?.0,
                        w,
                        offset..end,
                        Some(part),
                        None,
                    ));
                    rows.last_mut()?.0 += w;
                    offset = end;
                    remaining = &remaining[n..];
                }
            }
            if range.is_empty() {
                break;
            }
            let formula = &source[byte(source, range.start + 2)..byte(source, range.end - 2)];
            let image = cache.inline(formula)?;
            let w = (image.width as f32 / 2.).min(width - 6.) + 6.;
            let height = (w - 6.) * image.height as f32 / image.width as f32;
            if rows.last()?.0 + w > width && rows.last()?.0 > 0. {
                rows.push((0., 24.))
            }
            let j = rows.len() - 1;
            rows[j].1 = rows[j].1.max(height + 4.);
            offset = range.end;
            runs.push((j, rows[j].0, w, range, None, Some(image)));
            rows[j].0 += w;
        }
        let mut end_y = y;
        for row in &mut rows {
            row.0 = end_y;
            end_y += row.1;
        }
        let mut flow = Flow {
            end_y,
            hit: None,
            caret: None,
        };
        for (j, dx, w, range, part, image) in runs {
            let (ty, h) = rows[j];
            let tx = x + dx;
            let inside = self.inside(tx, ty, w, h);
            if let Some(c) = part {
                let pos = cursor
                    .filter(|u| *u >= range.start && *u <= range.end)
                    .map_or(-1, |u| (u - range.start) as i32);
                let r = self.send(Draw {
                    op: 2,
                    x: tx,
                    y: ty + (h - 24.) / 2.,
                    w: w.ceil() + 2.,
                    h: 24.,
                    size: 16.,
                    color: 0x252933,
                    text: c.s.as_ptr(),
                    len: c.s.len(),
                    styles: c.runs.as_ptr().cast(),
                    count: c.runs.len(),
                    head: -1,
                    anchor: -1,
                    ..Default::default()
                });
                if inside {
                    flow.hit = Some(range.start + (r.hit.max(0) as u32).min(range.len() as u32))
                }
                if pos >= 0 {
                    let end = byte(&c.s, pos as u32);
                    let advance = if end == 0 {
                        0.
                    } else if end == c.s.len() {
                        w
                    } else {
                        let t = c.slice(0, pos as u32);
                        self.send(Draw {
                            op: 7,
                            w: 1e6,
                            h: 24.,
                            size: 16.,
                            text: t.s.as_ptr(),
                            len: t.s.len(),
                            styles: t.runs.as_ptr().cast(),
                            count: t.runs.len(),
                            ..Default::default()
                        })
                        .cx
                    };
                    flow.caret = Some((tx + advance, ty, h));
                }
            } else if let Some(a) = image {
                let ph = (w - 6.) * a.height as f32 / a.width as f32;
                self.send(Draw {
                    op: 3,
                    x: tx + 3.,
                    y: ty + (h - ph) / 2.,
                    w: w - 6.,
                    h: ph,
                    len: a.width as usize,
                    flags: a.height,
                    text: a.bgra.as_ptr(),
                    ..Default::default()
                });
                if inside {
                    flow.hit = Some(range.start + 2);
                }
                if cursor == Some(range.start) {
                    flow.caret = Some((tx, ty, h))
                }
                if cursor == Some(range.end) {
                    flow.caret = Some((tx + w, ty, h))
                }
            }
        }
        if let Some((x, y, h)) = flow.caret {
            self.rect(x.round(), y + 2., 1.5, h - 4., 0x367c26, 0.)
        }
        Some(flow)
    }
}

// A change on one logical line must not invalidate the rest of a code
// block. Syntect still parses the whole source, so multiline styles can
// propagate. Measure and paint with identical clipped UTF-16 runs.
impl Surface {
    fn code_lines(&self, base: &Draw, source: &str, styles: &[Run], measure: bool) -> Draw {
        let mut result = Draw {
            hit: 0,
            cx: base.x,
            cy: base.y,
            ..Default::default()
        };
        let mut off = 0i32;
        let mut spans = Vec::new();
        for line in source.split('\n') {
            let end = off + units(line) as i32;
            spans.clear();
            for r in styles {
                let a = r.a.max(off as u32);
                let b = r.b.min(end as u32);
                if a < b {
                    spans.push(Run {
                        a: a - off as u32,
                        b: b - off as u32,
                        ..*r
                    })
                }
            }
            let (mut head, mut anchor) = (-1, -1);
            if base.head >= 0 {
                let overlaps =
                    base.anchor.max(base.head) >= off && base.anchor.min(base.head) <= end;
                if overlaps {
                    head = base.head.clamp(off, end) - off;
                    anchor = base.anchor.clamp(off, end) - off;
                    if anchor == head && base.head != base.anchor {
                        head = -1;
                        anchor = -1;
                    }
                }
            }
            let y = base.y + result.height;
            let row = self.send(Draw {
                op: if measure { 6 } else { 2 },
                x: base.x,
                y,
                w: base.w,
                h: base.h,
                size: base.size,
                flags: base.flags,
                color: base.color,
                text: line.as_ptr(),
                len: line.len(),
                styles: spans.as_ptr().cast(),
                count: spans.len(),
                head,
                anchor,
                ..Default::default()
            });
            result.height += row.height.max(base.h);
            if (off..=end).contains(&base.head) {
                result.cx = row.cx;
                result.cy = row.cy;
            }
            if self.y >= y {
                result.hit = off + row.hit.max(0);
            }
            off = end + 1;
        }
        result
    }
}
