// The marker and the resulting edit share one history transaction.
use crate::model::*;
use Kind::*;
pub fn apply(b: &mut Block, p: &mut Pos, input: &str) -> bool {
    if b.kind != P || p.c != 0 || p.u != units(&b.cells[0].s) {
        return false;
    }
    let s = b.cells[0].s.as_ref();
    if input.ends_with(' ') && s.len() <= 48 {
        let marker = s.strip_suffix(' ').unwrap_or("");
        let mut checked = false;
        let kind = match marker {
            ">" => Quote,
            "-" | "+" | "*" => Bullets,
            "1." | "1)" => Numbers,
            "[ ]" | "[]" => Tasks,
            "[x]" | "[X]" => {
                checked = true;
                Tasks
            }
            "#" => H1,
            "##" => H2,
            "###" | "####" | "#####" | "######" => Heading(marker.len() as u8),
            t if t.starts_with("```") || t.starts_with("~~~") => {
                let lang = &t[3..];
                if !lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '+') {
                    return false;
                }
                b.extras = Some(Box::new(Extras {
                    language: if lang.is_empty() { "plain text" } else { lang }.to_owned(),
                    ..Default::default()
                }));
                Code
            }
            _ => return false,
        };
        b.kind = kind;
        b.cells[0] = Cell {
            checked,
            ..Default::default()
        };
        p.u = 0;
        p.anchor = 0;
        return true;
    }
    if !input.ends_with(['*', '~', '`', '_', '=']) {
        return false;
    }
    for (mark, style) in [
        ("**", 1),
        ("__", 1),
        ("~~", 16),
        ("==", 8),
        ("`", 4),
        ("*", 2),
        ("_", 2),
    ] {
        let Some(body) = s.strip_suffix(mark) else {
            continue;
        };
        let Some((prefix, word)) = body.rsplit_once(mark) else {
            continue;
        };
        if word.is_empty() || word.trim() != word || word.contains('\n') || prefix.ends_with(mark) {
            continue;
        }
        if mark.len() == 1 && s.ends_with(&mark.repeat(2)) {
            continue;
        }
        let start = units(prefix);
        let mut next = b.cells[0].slice(0, start);
        let mut word_cell = b.cells[0].slice(start + units(mark), units(body));
        word_cell.format(0, units(word), style);
        next.append(&word_cell);
        p.u = units(&next.s);
        p.anchor = p.u;
        b.cells[0] = next;
        return true;
    }
    false
}
