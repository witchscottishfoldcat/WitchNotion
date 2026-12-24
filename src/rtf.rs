// Clipboard fallback for Windows. Do not interpret pictures, external
// objects, fields or embedded destinations. Fall back to Unicode plaintext
// when the document uses an unsupported code page or binary payload.
use crate::{model::*, rich::Fragment};
#[derive(Clone, Copy)]
struct Style {
    marks: u32,
    skip: bool,
    uc: usize,
}
pub fn read(bytes: &[u8]) -> Option<Fragment> {
    let s = bytes.strip_prefix(b"{\\rtf1")?;
    let mut stack = Vec::new();
    let mut state = Style {
        marks: 0,
        skip: false,
        uc: 1,
    };
    let mut lines = vec![Vec::new()];
    let mut marks = vec![Vec::new()];
    let mut skip = 0usize;
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        i += 1;
        let mut escape = false;
        let u = match c {
            b'{' => {
                stack.push(state);
                continue;
            }
            b'}' => {
                let Some(st) = stack.pop() else { break };
                state = st;
                continue;
            }
            b'\r' | b'\n' | 0 => continue,
            b'\\' => {
                let b = *s.get(i)?;
                i += 1;
                match b {
                    b'\\' | b'{' | b'}' => b as u16,
                    b'~' => 160,
                    b'*' => {
                        state.skip = true;
                        continue;
                    }
                    b'\'' => {
                        let hex = std::str::from_utf8(s.get(i..i + 2)?).ok()?;
                        i += 2;
                        let u = u16::from_str_radix(hex, 16).ok()?;
                        if u >= 128 {
                            return None;
                        }
                        u
                    }
                    b if b.is_ascii_alphabetic() => {
                        let start = i - 1;
                        while s.get(i).is_some_and(u8::is_ascii_alphabetic) {
                            i += 1
                        }
                        let word = &s[start..i];
                        let a = i;
                        if s.get(i) == Some(&b'-') {
                            i += 1
                        }
                        while s.get(i).is_some_and(u8::is_ascii_digit) {
                            i += 1
                        }
                        let value = if i > a {
                            std::str::from_utf8(&s[a..i]).ok()?.parse::<i32>().ok()?
                        } else {
                            1
                        };
                        if s.get(i) == Some(&b' ') {
                            i += 1
                        }
                        if word == b"bin" {
                            return None;
                        }
                        if state.skip {
                            continue;
                        }
                        match word {
                            b"fonttbl" | b"colortbl" | b"stylesheet" | b"pict" | b"info"
                            | b"object" | b"fldinst" | b"header" | b"footer" | b"listtable" => {
                                state.skip = true;
                                continue;
                            }
                            b"plain" => {
                                state.marks = 0;
                                continue;
                            }
                            b"uc" => {
                                state.uc = usize::try_from(value).ok()?;
                                continue;
                            }
                            b"u" => {
                                skip = state.uc;
                                escape = true;
                                value as u16
                            }
                            b"tab" => 9,
                            b"line" => 10,
                            b"par" => {
                                lines.push(Vec::new());
                                marks.push(Vec::new());
                                continue;
                            }
                            _ => {
                                let f = match word {
                                    b"b" => 1,
                                    b"i" => 2,
                                    b"ul" | b"ulnone" => 32,
                                    b"strike" => 16,
                                    b"super" => 256,
                                    b"sub" => 512,
                                    b"nosupersub" => 768,
                                    b"highlight" => 8,
                                    _ => 0,
                                };
                                if value == 0 || matches!(word, b"ulnone" | b"nosupersub") {
                                    state.marks &= !f
                                } else {
                                    state.marks |= f
                                }
                                continue;
                            }
                        }
                    }
                    _ => continue,
                }
            }
            b => {
                if !state.skip && b >= 128 {
                    return None;
                }
                b as u16
            }
        };
        if state.skip {
            continue;
        }
        if !escape && skip > 0 {
            skip -= 1;
            continue;
        }
        lines.last_mut()?.push(u);
        marks.last_mut()?.push(state.marks);
    }
    let mut blocks = Vec::new();
    for (text, flags) in lines.iter().zip(&marks) {
        let mut cell = Cell {
            s: String::from_utf16(text).ok()?.into(),
            ..Default::default()
        };
        let mut i = 0;
        while i < flags.len() {
            let start = i;
            let f = flags[i];
            i += 1;
            while i < flags.len() && flags[i] == f {
                i += 1
            }
            if f != 0 {
                cell.runs.push(Run {
                    a: start as u32,
                    b: i as u32,
                    flags: f,
                    color: 0,
                })
            }
        }
        blocks.push(Block::plain(cell));
    }
    if blocks.iter().all(|b| b.cells[0].s.is_empty()) {
        return None;
    }
    Some(Fragment {
        version: 1,
        inline: blocks.len() == 1,
        blocks,
    })
}
