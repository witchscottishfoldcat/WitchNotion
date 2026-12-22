use super::*;
use Kind::*;
pub const MENU: &[(Kind, &str, &str)] = &[
    (P, "正文", "text paragraph"),
    (H1, "标题 1", "heading 1 h1"),
    (H2, "标题 2", "heading 2 h2"),
    (Heading(3), "标题 3", "heading 3 h3"),
    (Tasks, "待办清单", "to-do list todo task"),
    (Bullets, "项目列表", "bulleted list ul"),
    (Numbers, "有序列表", "numbered list ol"),
    (Quote, "引用", "quote blockquote"),
    (Code, "代码块", "code block"),
    (Fold, "折叠列表", "toggle list details"),
    (Rule, "分隔线", "divider rule"),
    (Columns(2), "2 栏", "2 columns 2col"),
    (Columns(3), "3 栏", "3 columns 3col"),
    (Columns(4), "4 栏", "4 columns 4col"),
    (Columns(5), "5 栏", "5 columns 5col"),
    (Heading(4), "标题 4", "heading 4 h4"),
    (Heading(5), "标题 5", "heading 5 h5"),
    (Heading(6), "标题 6", "heading 6 h6"),
    (Math, "数学公式", "equation math"),
    (P, "引用页面", "page link reference"),
    (Picture, "图片", "image picture"),
    (Table, "表格", "table grid"),
];
pub const LANGS: &[&str] = &[
    "rust",
    "python",
    "javascript",
    "typescript",
    "json",
    "html",
    "css",
    "sql",
    "c",
    "c++",
    "go",
    "java",
    "ruby",
    "shell",
    "markdown",
    "plain text",
];
impl Wn {
    pub fn options(&self) -> Vec<(Kind, &'static str)> {
        let q = self.query.to_lowercase();
        if self.mention {
            return ["Ada", "Lin", "Sam"]
                .into_iter()
                .filter(|v| v.to_lowercase().starts_with(&q))
                .map(|n| (P, n))
                .collect();
        }
        if self.language {
            return LANGS
                .iter()
                .filter(|v| v.contains(&q))
                .map(|n| (Code, *n))
                .collect();
        }
        let nested = self.d.blocks[self.d.pos.b].kind != P;
        MENU.iter()
            .filter(|(_, name, _)| self.gutter > 0. || *name != "引用页面")
            .filter(|(k, _, _)| {
                !nested
                    || matches!(
                        k,
                        P | H1 | H2 | Heading(_) | Tasks | Numbers | Bullets | Quote | Code
                    )
            })
            .filter(|(_, n, t)| n.contains(&q) || t.contains(&q))
            .map(|&(k, n, _)| (k, n))
            .collect()
    }
    pub fn show_menu(&mut self, what: char) {
        self.menu = true;
        self.choice = 0;
        self.query.clear();
        #[cfg(feature = "local")]
        {
            self.flow.start = 0;
        }
        self.mention = what == '@';
        self.language = what == '#';
    }
    pub fn choose(&mut self, index: usize) {
        let Some((k, name)) = self.options().get(index).copied() else {
            return;
        };
        self.menu = false;
        if self.mention {
            self.d
                .tagged(&format!("@{name} "), name.to_lowercase(), true);
            return;
        }
        #[cfg(feature = "local")]
        if k == Picture && self.media.db.is_some() {
            self.pending_link = Some("pick-image".into());
            return;
        }
        if name == "引用页面" {
            self.pending_link = Some("page-link".into());
            return;
        }
        let i = self.d.pos.b;
        if self.language {
            let mut b = self.d.blocks[i].clone();
            if b.kind == Code {
                b.extras.get_or_insert_with(Default::default).language = name.into();
                self.d.edit(i, 1, vec![b], self.d.pos);
            }
            return;
        }
        if self.d.blocks[i].kind != P {
            let p = self.d.pos;
            let mut b = self.d.blocks[i].clone();
            b.cells[p.c].role = Some(k);
            self.d.edit(i, 1, vec![b], p);
            return;
        }
        if !self.d.cell().s.is_empty() {
            if matches!(k, Picture | Rule) {
                let mut b = Block::plain(Cell::default());
                b.kind = k;
                self.d.insert_atom(b);
                return;
            }
            if !matches!(k, Table | Columns(_) | Math) {
                let mut b = self.d.blocks[i].clone();
                b.kind = k;
                if k == Fold {
                    b.open = true;
                    b.cells.push(Cell::default())
                }
                self.d.edit(i, 1, vec![b], self.d.pos);
                return;
            }
            self.d.enter();
        }
        let i = self.d.pos.b;
        let mut b = Block::plain(Cell::default());
        b.kind = k;
        b.level = self.d.blocks[i].level;
        match k {
            Table => b.cells.resize(9, Cell::default()),
            Columns(n) => b.cells.resize(n as usize, Cell::default()),
            Fold => {
                b.cells.push(Cell::default());
                b.open = true;
            }
            Math => b.cells[0].s = "x = 1".into(),
            Picture | Rule => {
                self.d.insert_atom(b);
                return;
            }
            _ => {}
        }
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
    pub(crate) fn dismiss_query(&mut self) {
        if self.menu {
            if !self.query.is_empty() {
                self.literal("")
            } else {
                self.menu = false
            }
        }
    }
    fn literal(&mut self, s: &str) {
        if !self.language {
            self.d.replace(&format!(
                "{}{}{s}",
                if self.mention { '@' } else { '/' },
                self.query
            ));
        }
        self.menu = false;
    }
    pub fn filter(&mut self, s: &str) {
        self.query.push_str(s);
        self.choice = 0;
        if (self.language || self.gutter == 0.) && self.options().is_empty() {
            self.literal("")
        }
    }
    pub fn menu_key(&mut self, k: i32) -> bool {
        if !self.menu {
            return false;
        }
        let count = self.options().len();
        if count == 0 && matches!(k, 7 | 17) {
            self.literal("");
            return true;
        }
        let n = count.max(1);
        match k {
            3 => self.choice = (self.choice + n - 1) % n,
            4 => self.choice = (self.choice + 1) % n,
            7 | 17 => self.choose(self.choice),
            8 => {
                if self.query.pop().is_none() {
                    self.menu = false
                }
                self.choice = 0;
            }
            _ => {
                self.literal("");
                return false;
            }
        }
        true
    }
}
impl Doc {
    pub fn insert_atom(&mut self, b: Block) {
        let p = self.pos;
        let prior = &self.blocks[p.b];
        let mut blocks = vec![];
        let mut tail = Block {
            level: prior.level,
            ..Block::plain(Cell::default())
        };
        let mut b = b;
        b.level = prior.level;
        if prior.kind == P && self.origin.is_none() {
            let c = self.cell();
            let r = p.range();
            if r.start > 0 {
                blocks.push(Block::plain(c.slice(0, r.start)))
            }
            tail.cells[0] = c.slice(r.end, units(&c.s));
        } else {
            blocks.push(prior.clone());
        }
        blocks.push(b);
        let at = p.b + blocks.len();
        blocks.push(tail);
        self.edit(
            p.b,
            1,
            blocks,
            Pos {
                b: at,
                ..Default::default()
            },
        );
    }
    pub fn grid(&mut self, op: usize) {
        let mut p = self.pos;
        let mut b = self.blocks[p.b].clone();
        if b.kind != Table {
            return;
        }
        let cols = b.cols();
        let rows = b.cells.len() / cols;
        let row = p.c / cols;
        let col = p.c % cols;
        let mut widths = b.widths();
        match op {
            0 => {
                b.cells.splice(
                    (row + 1) * cols..(row + 1) * cols,
                    vec![Cell::default(); cols],
                );
                p.c += cols;
            }
            1 if rows > 1 => {
                b.cells.drain(row * cols..(row + 1) * cols);
                p.c = row.min(rows - 2) * cols + col;
            }
            2 if cols < 12 => {
                for j in (0..rows).rev() {
                    b.cells.insert(j * cols + col + 1, Cell::default());
                }
                widths.insert(col + 1, 1. / cols as f32);
                p.c = row * (cols + 1) + col + 1;
            }
            3 if cols > 1 => {
                for j in (0..rows).rev() {
                    b.cells.remove(j * cols + col);
                }
                widths.remove(col);
                p.c = row * (cols - 1) + col.min(cols - 2);
            }
            _ => return,
        }
        b.adjust_merges(op, if op < 2 { row } else { col });
        let sum = widths.iter().sum::<f32>();
        for w in &mut widths {
            *w /= sum;
        }
        b.extras.get_or_insert_with(Default::default).widths = widths;
        p.c = b.master(p.c);
        p.u = 0;
        p.anchor = 0;
        self.edit(p.b, 1, vec![b], p)
    }
    pub fn tab(&mut self, back: bool) {
        let p = self.pos;
        let b = &self.blocks[p.b];
        if self.origin.is_some_and(|o| o.b != p.b) {
            self.indent_span(back);
            return;
        }
        match b.kind {
            Tasks | Bullets | Numbers if p.c == 0 && self.origin.is_none() => self.nest(back),
            Tasks | Bullets | Numbers | Fold => self.indent(back),
            Table | Columns(_) => {
                let next = if back {
                    (0..p.c).rev().find(|&c| b.master(c) == c)
                } else {
                    (p.c + 1..b.count()).find(|&c| b.master(c) == c)
                };
                if !back && next.is_none() && b.kind == Table {
                    self.grid(0);
                    self.pos.c = self.blocks[p.b].count() - self.blocks[p.b].cols();
                    return;
                }
                let c = next.unwrap_or(p.c);
                self.pos = Pos {
                    b: p.b,
                    c,
                    ..Default::default()
                };
                self.origin = None;
                self.follow = true;
            }
            Code => self.replace("    "),
            _ => self.nest(back),
        }
    }
}
/// # Safety
/// Data must reference a readable encoded image for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wn_attach(e: &mut Wn, data: *const u8, n: usize) -> i32 {
    if data.is_null() || n == 0 {
        return 0;
    }
    let bytes = unsafe { std::slice::from_raw_parts(data, n) };
    #[cfg(feature = "local")]
    if e.media.db.is_some() {
        return match e.attach_bytes(bytes) {
            Ok(()) => 1,
            Err(err) => {
                e.media.notice = Some(err.to_string());
                0
            }
        };
    }
    let Ok(reader) = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()
    else {
        return 0;
    };
    let Ok(img) = reader.decode() else { return 0 };
    let mut img = if img.width() > 1600 || img.height() > 1600 {
        img.thumbnail(1600, 1600)
    } else {
        img
    }
    .into_rgba8();
    if img.width() == 0 || img.height() == 0 {
        return 0;
    }
    for px in img.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
        let a = px[3] as u16;
        for c in &mut px[..3] {
            *c = (*c as u16 * a / 255) as u8;
        }
    }
    let mut b = Block::plain(Cell::default());
    b.kind = Picture;
    b.extras = Some(Box::new(Extras {
        image: Some(std::rc::Rc::new(Asset {
            width: img.width(),
            height: img.height(),
            bgra: img.into_raw(),
        })),
        ..Default::default()
    }));
    e.finish();
    e.menu = false;
    if matches!(e.d.blocks[e.d.pos.b].kind, Table | Columns(_)) {
        e.enter_cell();
    }
    e.d.insert_atom(b);
    1
}
