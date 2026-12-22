// Clipboard conversion never loads URLs, external resources, stylesheets or scripts.
use crate::{
    model::*,
    rich::{Fragment, safe_url},
};
use Kind::*;
use html5ever::{parse_document, tendril::TendrilSink};
use markup5ever_rcdom::{Handle, NodeData, RcDom};
use std::fmt::Write;

fn name(h: &Handle) -> &str {
    match &h.data {
        NodeData::Element { name, .. } => name.local.as_ref(),
        _ => "",
    }
}
fn attr(h: &Handle, key: &str) -> Option<String> {
    if let NodeData::Element { attrs, .. } = &h.data {
        return attrs
            .borrow()
            .iter()
            .find(|a| a.name.local.as_ref() == key)
            .map(|a| a.value.to_string());
    }
    None
}
fn tag_flags(h: &Handle) -> u32 {
    let mut flags = match name(h) {
        "b" | "strong" => 1,
        "i" | "em" => 2,
        "code" | "kbd" => 4,
        "mark" => 8,
        "s" | "strike" | "del" => 16,
        "u" | "ins" => 32,
        "sup" => 256,
        "sub" => 512,
        _ => 0,
    };
    if let Some(css) = attr(h, "style") {
        for pair in css.split(';') {
            let Some((k, v)) = pair.split_once(':') else {
                continue;
            };
            let v = v.trim().to_ascii_lowercase();
            match k.trim() {
                "font-weight" if v == "bold" || v.parse::<u32>().is_ok_and(|n| n >= 600) => {
                    flags |= 1
                }
                "font-style" if v == "italic" => flags |= 2,
                "text-decoration" | "text-decoration-line" => {
                    if v.contains("underline") {
                        flags |= 32
                    }
                    if v.contains("line-through") {
                        flags |= 16
                    }
                }
                "background-color" if v != "transparent" => flags |= 8,
                _ => {}
            }
        }
    }
    flags
}
fn ignored(h: &Handle) -> bool {
    matches!(
        name(h),
        "script" | "style" | "iframe" | "template" | "head" | "object" | "svg" | "noscript"
    )
}
fn inline(h: &Handle, c: &mut Cell, flags: u32, depth: usize) {
    if depth > 96 || ignored(h) {
        return;
    }
    if let NodeData::Text { contents } = &h.data {
        let s = contents.borrow();
        let a = units(&c.s);
        c.s.to_mut().push_str(&s);
        if flags != 0 && !s.is_empty() {
            c.runs.push(Run {
                a,
                b: a + units(&s),
                flags,
                color: 0,
            });
        }
        return;
    }
    match name(h) {
        "br" => {
            c.s.to_mut().push('\n');
            return;
        }
        "ul" | "ol" | "table" => return,
        "img" => {
            if let Some(alt) = attr(h, "alt") {
                c.s.to_mut().push_str(&alt)
            }
            return;
        }
        _ => {}
    }
    let link = if name(h) == "a" {
        attr(h, "href")
            .filter(|s| safe_url(s))
            .map(|s| (units(&c.s), s))
    } else {
        None
    };
    let f = flags | tag_flags(h);
    for child in h.children.borrow().iter() {
        inline(child, c, f, depth + 1)
    }
    if let Some((start, target)) = link {
        c.annotate(start, units(&c.s), target, false)
    }
}
// HTML row/column spans describe a sparse grid. Expand only occupied
// slots and keep one copy of each merged cell's text at its origin.
fn table(h: &Handle, depth: usize) -> Option<Block> {
    fn rows(h: &Handle, out: &mut Vec<Handle>) {
        for n in h.children.borrow().iter() {
            match name(n) {
                "tr" => out.push(n.clone()),
                "thead" | "tfoot" | "tbody" => rows(n, out),
                _ => {}
            }
        }
    }
    let mut trs = vec![];
    rows(h, &mut trs);
    let mut occupied = vec![[false; 12]; trs.len()];
    let mut data = vec![Vec::new(); trs.len()];
    let mut cols = 0;
    let mut merges = vec![];
    for (y, row) in trs.iter().enumerate() {
        let mut x = 0;
        for td in row
            .children
            .borrow()
            .iter()
            .filter(|t| matches!(name(t), "td" | "th"))
        {
            while x < 12 && occupied[y][x] {
                x += 1
            }
            let width = attr(td, "colspan")
                .and_then(|a| a.parse::<usize>().ok())
                .unwrap_or(1)
                .max(1);
            if width > 12 - x {
                return None;
            }
            let height = match attr(td, "rowspan").and_then(|a| a.parse::<usize>().ok()) {
                Some(0) => trs.len() - y,
                Some(h) => h.min(trs.len() - y),
                None => 1,
            };
            for slots in &mut occupied[y..y + height] {
                if slots[x..x + width].contains(&true) {
                    return None;
                }
                slots[x..x + width].fill(true);
            }
            if width > 1 || height > 1 {
                merges.push([y, x, y + height - 1, x + width - 1]);
            }
            let mut contents = vec![];
            walk(td, 0, depth + 1, &mut contents);
            let cell = if contents.is_empty() {
                Cell::default()
            } else {
                Cell::from_blocks(contents)
            };
            data[y].resize(x + 1, Cell::default());
            data[y][x] = cell;
            x += width;
            cols = cols.max(x);
        }
    }
    if cols == 0 {
        return None;
    }
    let mut b = Block::plain(Cell::default());
    b.kind = Table;
    b.cells.clear();
    for mut row in data {
        row.resize(cols, Cell::default());
        b.cells.extend(row)
    }
    b.extras = Some(Box::new(Extras {
        widths: vec![1. / cols as f32; cols],
        merges,
        ..Default::default()
    }));
    Some(b)
}
fn flush(pending: &mut Cell, level: u8, dst: &mut Vec<Block>) {
    let c = std::mem::take(pending);
    if !c.s.trim().is_empty() {
        dst.push(Block {
            level,
            ..Block::plain(c)
        })
    }
}
fn walk(h: &Handle, level: u8, depth: usize, dst: &mut Vec<Block>) {
    if depth > 96 {
        return;
    }
    let mut pending = Cell::default();
    for n in h.children.borrow().iter() {
        if ignored(n) {
            continue;
        }
        let tag = name(n);
        let kind = match tag {
            "body" | "html" | "div" | "section" | "main" | "article" => {
                flush(&mut pending, level, dst);
                walk(n, level, depth + 1, dst);
                continue;
            }
            "p" => P,
            "h1" => H1,
            "h2" => H2,
            "h3" => Heading(3),
            "h4" => Heading(4),
            "h5" => Heading(5),
            "h6" => Heading(6),
            "pre" => Code,
            "blockquote" => Quote,
            "hr" => Rule,
            "ul" | "ol" => {
                flush(&mut pending, level, dst);
                for row in n.children.borrow().iter().filter(|r| name(r) == "li") {
                    let mut c = Cell::default();
                    inline(row, &mut c, 0, 0);
                    let kind = if tag == "ul" { Bullets } else { Numbers };
                    if let Some(last) = dst.last_mut()
                        && last.level == level
                        && last.kind == kind
                    {
                        last.cells.push(c)
                    } else {
                        dst.push(Block {
                            kind,
                            level,
                            ..Block::plain(c)
                        });
                    }
                    walk_lists(row, level + 1, depth + 1, dst);
                }
                continue;
            }
            "table" => {
                flush(&mut pending, level, dst);
                if let Some(mut b) = table(n, depth) {
                    b.level = level;
                    dst.push(b)
                }
                continue;
            }
            _ => {
                inline(n, &mut pending, 0, 0);
                continue;
            }
        };
        flush(&mut pending, level, dst);
        let mut c = Cell::default();
        inline(n, &mut c, 0, 0);
        dst.push(Block {
            kind,
            level,
            ..Block::plain(c)
        })
    }
    flush(&mut pending, level, dst);
}
fn walk_lists(row: &Handle, level: u8, depth: usize, dst: &mut Vec<Block>) {
    if row
        .children
        .borrow()
        .iter()
        .any(|n| matches!(name(n), "ol" | "ul"))
        && depth < 96
    {
        // Only visit nested lists: their parent text has already been collected.
        for n in row
            .children
            .borrow()
            .iter()
            .filter(|n| matches!(name(n), "ol" | "ul"))
        {
            let kind = if name(n) == "ul" { Bullets } else { Numbers };
            for li in n.children.borrow().iter().filter(|r| name(r) == "li") {
                let mut c = Cell::default();
                inline(li, &mut c, 0, 0);
                dst.push(Block {
                    kind,
                    level,
                    ..Block::plain(c)
                });
                walk_lists(li, level + 1, depth + 1, dst);
            }
        }
    }
}
pub(super) fn read(html: &str) -> Option<Fragment> {
    let html = html
        .split_once("<!--StartFragment-->")
        .and_then(|(_, t)| t.split_once("<!--EndFragment-->"))
        .map_or(html, |(body, _)| body);
    let dom = parse_document(RcDom::default(), Default::default()).one(html);
    let mut blocks = vec![];
    walk(&dom.document, 0, 0, &mut blocks);
    if blocks.is_empty() {
        return None;
    }
    Some(Fragment {
        version: 1,
        inline: blocks.len() == 1 && blocks[0].kind == P,
        blocks,
    })
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\n', "<br>")
}
fn encode_cell(c: &Cell, out: &mut String) {
    if let Some(blocks) = &c.content {
        write_blocks(blocks, out);
        return;
    }
    let mut cuts = vec![0, units(&c.s)];
    for r in &c.runs {
        cuts.extend([r.a, r.b]);
    }
    for l in c.links() {
        cuts.extend([l.a, l.b]);
    }
    cuts.sort_unstable();
    cuts.dedup();
    for w in cuts.windows(2) {
        let mut text = escape(&c.s[byte(&c.s, w[0])..byte(&c.s, w[1])]);
        for r in c.runs.iter().filter(|r| r.a <= w[0] && r.b >= w[1]) {
            for (flag, tag) in [
                (1, "strong"),
                (2, "em"),
                (4, "code"),
                (8, "mark"),
                (16, "s"),
                (32, "u"),
                (256, "sup"),
                (512, "sub"),
            ] {
                if r.flags & flag != 0 {
                    text = format!("<{tag}>{text}</{tag}>")
                }
            }
        }
        if let Some(t) = c
            .links()
            .iter()
            .find(|t| !t.mention && t.a <= w[0] && t.b >= w[1] && safe_url(&t.target))
        {
            text = format!("<a href=\"{}\">{text}</a>", escape(&t.target))
        }
        out.push_str(&text)
    }
}
pub(super) fn write(f: &Fragment) -> String {
    let mut out = String::new();
    write_blocks(&f.blocks, &mut out);
    out
}
fn write_blocks(blocks: &[Block], out: &mut String) {
    for b in blocks {
        let tag = match b.kind {
            P => "p",
            H1 => "h1",
            H2 => "h2",
            Heading(3) => "h3",
            Heading(4) => "h4",
            Heading(5) => "h5",
            Heading(_) => "h6",
            Quote => "blockquote",
            Code => "pre",
            Table => "table",
            Tasks | Bullets => "ul",
            Numbers => "ol",
            Rule => {
                out.push_str("<hr>");
                continue;
            }
            _ => "div",
        };
        let _ = write!(out, "<{tag}>");
        let n = b.cols();
        for (i, c) in b.cells.iter().enumerate() {
            if b.kind == Table {
                if i % n == 0 {
                    out.push_str("<tr>")
                }
                if b.master(i) == i {
                    let [r, c0, end, last] = b.span(i);
                    out.push_str("<td");
                    if end > r {
                        let _ = write!(out, " rowspan=\"{}\"", end - r + 1);
                    }
                    if last > c0 {
                        let _ = write!(out, " colspan=\"{}\"", last - c0 + 1);
                    }
                    out.push('>');
                    encode_cell(c, out);
                    out.push_str("</td>");
                }
                if i % n + 1 == n {
                    out.push_str("</tr>")
                }
            } else if matches!(b.kind, Tasks | Numbers | Bullets) {
                out.push_str("<li>");
                encode_cell(c, out);
                out.push_str("</li>")
            } else {
                if i > 0 {
                    out.push_str("<br>")
                }
                encode_cell(c, out);
            }
        }
        let _ = write!(out, "</{tag}>");
    }
}
