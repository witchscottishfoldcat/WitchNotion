// Rust uses Tree-sitter. Other languages use CG’s Syntect engine. Positions are
// cell-local UTF-16 rather than retaining a second document projection.
use crate::{Run, units};
use std::{cell::RefCell, collections::VecDeque, rc::Rc, sync::LazyLock};
use syntect::{
    easy::ScopeRangeIterator,
    parsing::{ParseState, Scope, ScopeStack, SyntaxSet},
    util::LinesWithEndings,
};
static SET: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
static PALETTE: LazyLock<Vec<(Scope, u32)>> = LazyLock::new(|| {
    [
        ("comment", 0x57606a),
        ("keyword", 0xcf222e),
        ("storage", 0xcf222e),
        ("string", 0x0a3069),
        ("constant", 0x0550ae),
        ("entity.name.function", 0x8250df),
        ("support.function", 0x8250df),
        ("variable.function", 0x8250df),
        ("entity.name.type", 0x953800),
        ("support.type", 0x953800),
        ("support.class", 0x953800),
    ]
    .map(|(n, c)| (Scope::new(n).unwrap(), c))
    .into()
});
fn parse(lang: &str, text: &str) -> Vec<Run> {
    let alias = match lang {
        "typescript" => "ts",
        "javascript" => "js",
        "shell" => "sh",
        v => v,
    };
    let Some(grammar) = SET
        .find_syntax_by_token(alias)
        .or_else(|| SET.find_syntax_by_token(lang))
    else {
        return vec![];
    };
    let mut parser = ParseState::new(grammar);
    let mut stack = ScopeStack::new();
    let mut out: Vec<Run> = vec![];
    let mut u = 0;
    for line in LinesWithEndings::from(text) {
        let Ok(ops) = parser.parse_line(line, &SET) else {
            return vec![];
        };
        for (r, op) in ScopeRangeIterator::new(&ops, line) {
            if stack.apply(op).is_err() {
                return vec![];
            }
            if r.is_empty() {
                continue;
            }
            let color = stack
                .as_slice()
                .iter()
                .rev()
                .find_map(|s| {
                    PALETTE
                        .iter()
                        .find_map(|(prefix, c)| prefix.is_prefix_of(*s).then_some(*c))
                })
                .unwrap_or(0x24292f);
            let b = u + units(&line[r]);
            if let Some(last) = out.last_mut()
                && last.color == color
            {
                last.b = b
            } else {
                out.push(Run {
                    a: u,
                    b,
                    flags: 0,
                    color,
                })
            }
            u = b;
        }
    }
    out
}
struct Entry {
    lang: String,
    s: String,
    runs: Rc<Vec<Run>>,
}
thread_local! {static CACHE:RefCell<VecDeque<Entry>>=const{RefCell::new(VecDeque::new())};}
pub fn highlight(lang: &str, s: &str) -> Rc<Vec<Run>> {
    CACHE.with_borrow_mut(|cache| {
        if let Some(e) = cache.iter().rev().find(|e| e.lang == lang && e.s == s) {
            return e.runs.clone();
        }
        let runs = Rc::new(if lang.eq_ignore_ascii_case("rust") {
            rust_runs(s).unwrap_or_else(|| parse(lang, s))
        } else {
            parse(lang, s)
        });
        if s.len() + runs.len() * 16 < 8192 {
            if cache.len() == 24 {
                cache.pop_front();
            }
            cache.push_back(Entry {
                lang: lang.into(),
                s: s.into(),
                runs: runs.clone(),
            });
        }
        runs
    })
}

// Keep one reusable native grammar for Rust. Walk leaf ranges without
// allocating a syntax set, theme, or highlight query on each keystroke.
thread_local! {
    static RUST: RefCell<Option<tree_sitter::Parser>>=RefCell::new({
        let mut parser=tree_sitter::Parser::new();
        parser.set_language(&tree_sitter_rust::LANGUAGE.into()).ok().map(|_|parser)
    });
}
fn rust_runs(text: &str) -> Option<Vec<Run>> {
    RUST.with_borrow_mut(|slot| {
        let parser = slot.as_mut()?;
        let tree = parser.parse(text, None)?;
        let mut cursor = tree.walk();
        let mut out: Vec<Run> = Vec::new();
        let (mut byte, mut offset) = (0, 0);
        let mut emit = |end: usize, color: u32| {
            if end <= byte {
                return;
            }
            let b = offset + units(&text[byte..end]);
            if let Some(last) = out.last_mut()
                && last.color == color
            {
                last.b = b
            } else {
                out.push(Run {
                    a: offset,
                    b,
                    flags: 0,
                    color,
                })
            }
            offset = b;
            byte = end;
        };
        const BASE: u32 = 0x24292f;
        'walk: loop {
            let n = cursor.node();
            let color = match n.kind() {
                "line_comment" | "block_comment" => 0x57606a,
                "string_literal" | "raw_string_literal" | "char_literal" => 0x0a3069,
                "integer_literal" | "float_literal" | "boolean_literal" => 0x0550ae,
                "type_identifier" | "primitive_type" => 0x953800,
                "identifier"
                    if n.parent().is_some_and(|v| {
                        matches!(v.kind(), "function_item" | "function_signature_item")
                            && v.child_by_field_name("name") == Some(n)
                    }) =>
                {
                    0x8250df
                }
                "fn" | "const" | "as" | "use" | "struct" | "enum" | "trait" | "impl" | "mut"
                | "let" | "return" | "loop" | "pub" | "mod" | "in" | "move" | "type" | "async"
                | "await" | "unsafe" | "break" | "continue" | "for" | "while" | "if" | "else"
                | "match" | "ref" | "where" | "static" | "dyn" | "extern" | "mutable_specifier" => {
                    0xcf222e
                }
                _ if cursor.goto_first_child() => continue,
                _ => BASE,
            };
            emit(n.start_byte(), BASE);
            emit(n.end_byte(), color);
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    break 'walk;
                }
            }
        }
        emit(text.len(), BASE);
        Some(out)
    })
}
#[test]
fn sample_colors_agree_with_original_grammar() {
    for text in crate::model::SOURCE
        .lines()
        .filter(|s| s.contains("codeBlock"))
    {
        let b = crate::model::Block::parse(text);
        let t = &b.cells[0].s;
        assert_eq!(rust_runs(t).unwrap(), parse("rust", t));
    }
}
