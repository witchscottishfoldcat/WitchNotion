use super::*;
use crate::model::{Run, units};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
pub(super) fn parser(s: &str) -> Parser<'_> {
    Parser::new_ext(
        s,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    )
}
// One entry per outermost construct, including all of its trailing whitespace.
// A syntax token not represented by events (e.g. a link definition) stays raw.
pub(super) fn starts(s: &str) -> Vec<usize> {
    let mut starts = vec![];
    let mut depth = 0;
    let mut end = 0;
    for (event, r) in parser(s).into_offset_iter() {
        if depth == 0 {
            if r.start < end || !s[end..r.start].trim().is_empty() {
                return vec![];
            }
            let first = s[..r.start].rfind('\n').map_or(0, |j| j + 1);
            if !starts.is_empty() && first < end {
                return vec![];
            }
            starts.push(if starts.is_empty() { 0 } else { first });
            end = r.end;
        }
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            _ => (),
        }
    }
    if !s[end..].trim().is_empty() {
        return vec![];
    }
    starts
}
fn append(c: &mut Cell, s: &str, flags: u32) {
    if s.is_empty() {
        return;
    }
    if flags != 0 {
        let a = units(&c.s);
        let b = a + units(s);
        if let Some(prev) = c.runs.last_mut()
            && prev.b == a
            && prev.flags == flags
        {
            prev.b = b;
        } else {
            c.runs.push(Run {
                a,
                b,
                flags,
                color: 0,
            });
        }
    }
    c.s.to_mut().push_str(s);
}
pub(super) fn parse(s: &str) -> Option<Block> {
    use Kind::*;
    #[cfg(feature = "mdsync")]
    if s.trim() == "<!-- wn:empty -->" {
        return Some(Block::plain(Cell::default()));
    }
    #[cfg(feature = "mdsync")]
    if let Some((key, ext)) = s
        .trim()
        .strip_prefix("![WitchNotion](assets/wn-")
        .and_then(|v| v.strip_suffix(')'))
        .and_then(|v| v.rsplit_once('.'))
        .filter(|(k, e)| asset_key(k) && safe_ext(e))
    {
        let mut b = Block::plain(Cell::default());
        b.kind = Picture;
        b.extras = Some(Box::new(Extras {
            language: if ext == "png" {
                String::new()
            } else {
                ext.into()
            },
            asset: Some(key.to_owned()),
            ..Default::default()
        }));
        return Some(b);
    }
    let mut b = Block::plain(Cell::default());
    let mut depth = 0;
    let mut roots = 0;
    let mut lists = vec![];
    let mut formatting = vec![];
    let mut link = None;
    let mut paragraphs = 0;
    let mut incomplete = false;
    for ev in parser(s) {
        if depth == 0 {
            roots += 1;
            if roots > 1 {
                return None;
            }
            b.kind = match &ev {
                Event::Start(Tag::Paragraph) => P,
                Event::Start(Tag::Heading { level, .. }) => match *level as u8 {
                    1 => H1,
                    2 => H2,
                    n => Heading(n),
                },
                Event::Start(Tag::BlockQuote(_)) => Quote,
                Event::Start(Tag::CodeBlock(fence)) => {
                    let language = match fence {
                        CodeBlockKind::Fenced(v) => v.to_string(),
                        CodeBlockKind::Indented => String::new(),
                    };
                    b.extras = Some(Box::new(Extras {
                        language,
                        ..Default::default()
                    }));
                    Code
                }
                Event::Start(Tag::List(n)) => {
                    b.cells.clear();
                    if n.is_some() { Numbers } else { Bullets }
                }
                Event::Start(Tag::Table(cols)) => {
                    if cols.is_empty()
                        || cols.len() > 12
                        || cols.iter().any(|v| *v != pulldown_cmark::Alignment::None)
                    {
                        return None;
                    }
                    b.cells.clear();
                    b.extras = Some(Box::new(Extras {
                        widths: vec![1. / cols.len() as f32; cols.len()],
                        ..Default::default()
                    }));
                    Table
                }
                Event::Rule => Rule,
                _ => return None,
            };
        }
        let flags = *formatting.last().unwrap_or(&0);
        match ev {
            Event::Start(t) => {
                depth += 1;
                match t {
                    Tag::List(n) => {
                        if !matches!(b.kind, Numbers | Tasks | Bullets)
                            || lists.len() >= 9
                            || n.is_some_and(|v| v != 1)
                        {
                            return None;
                        }
                        lists.push(if n.is_some() { Numbers } else { Bullets });
                    }
                    Tag::Item => {
                        let role = *lists.last()?;
                        b.cells.push(Cell {
                            depth: (lists.len() - 1) as u8,
                            role: Some(role),
                            ..Default::default()
                        });
                        paragraphs = 0;
                    }
                    Tag::TableCell => b.cells.push(Cell::default()),
                    Tag::TableHead | Tag::TableRow if b.kind == Table => (),
                    Tag::Paragraph => {
                        paragraphs += 1;
                        if paragraphs > 1 {
                            return None;
                        }
                    }
                    Tag::Strong => formatting.push(flags | 1),
                    Tag::Emphasis => formatting.push(flags | 2),
                    Tag::Strikethrough => formatting.push(flags | 16),
                    Tag::Link {
                        dest_url, title, ..
                    } if title.is_empty() && crate::rich::safe_url(&dest_url) => {
                        link = Some((units(&b.cells.last()?.s), dest_url.to_string()));
                    }
                    _ if depth == 1 => (),
                    _ => return None,
                }
            }
            Event::End(t) => {
                depth -= 1;
                match t {
                    TagEnd::List(_) => {
                        lists.pop()?;
                        incomplete = !lists.is_empty();
                    }
                    TagEnd::Item => incomplete = false,
                    TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough => {
                        formatting.pop()?;
                    }
                    TagEnd::Link => {
                        let (a, target) = link.take()?;
                        let c = b.cells.last_mut()?;
                        c.annotate(a, units(&c.s), target, false);
                    }
                    _ => (),
                }
            }
            Event::TaskListMarker(checked) => {
                let c = b.cells.last_mut()?;
                c.checked = checked;
                c.role = Some(Tasks);
            }
            Event::Rule => (),
            _ if incomplete => return None,
            Event::Text(v) => append(b.cells.last_mut()?, &v, flags),
            Event::Code(v) => append(b.cells.last_mut()?, &v, flags | 4),
            Event::SoftBreak | Event::HardBreak => append(b.cells.last_mut()?, "\n", flags),
            _ => return None,
        }
    }
    if roots == 0 && !s.trim().is_empty() {
        return None;
    }
    if matches!(b.kind, Numbers | Bullets) {
        b.kind = b.cells.first()?.role?;
        for c in &mut b.cells {
            if c.role == Some(b.kind) {
                c.role = None;
            }
        }
    }
    if b.kind == Code && b.cells[0].s.ends_with('\n') {
        b.cells[0].s.to_mut().pop();
    }
    crate::rich::valid(&b).then_some(b)
}
