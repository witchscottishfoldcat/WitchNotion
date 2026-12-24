use super::*;
use Kind::*;
fn type_text(e: &mut Wn, s: &str) {
    e.input(s, 0, -1, 0, 0)
}
#[test]
fn fixture_structure() {
    let e = Wn::new();
    assert_eq!(e.d.blocks.len(), 10000);
    assert_eq!(e.d.blocks.iter().filter(|v| v.kind == Code).count(), 313);
    assert_eq!(e.d.blocks[7].cells.len(), 12);
    assert_eq!(e.d.blocks[1].cells[0].runs.len(), 2);
    assert!(e.d.blocks[3].cells[0].checked);
    assert_eq!(e.d.blocks[11].count(), 1);
    assert_eq!(e.d.blocks[11].cells.len(), 2);
}
#[test]
fn ui_edit_and_check_10000() {
    for (case, targets) in [
        [1, 5000, 10000, 1000, 1],
        [11, 5000, 10000, 1000, 11],
        [11, 5009, 9969, 1009, 11],
    ]
    .iter()
    .enumerate()
    {
        let mut e = Wn::new();
        for &i in targets {
            wn_jump(&mut e, i);
            for _ in 0..30 {
                type_text(&mut e, "测")
            }
        }
        assert_eq!(wn_check(&e, case as i32), 1);
        for _ in 0..129 {
            e.key(10, false)
        }
        assert!(
            e.d.blocks[targets[0] - 1].cells[0]
                .s
                .starts_with(&"测".repeat(22))
        );
        for _ in 0..128 {
            e.key(11, false)
        }
        assert_eq!(wn_check(&e, case as i32), 1);
    }
}
#[test]
fn emoji_and_preedit() {
    let mut e = Wn::new();
    wn_jump(&mut e, 5);
    for s in ["c", "ce", "ceshi"] {
        e.input(s, 1, -1, 0, s.len() as i32);
        assert!(e.d.cell().s.is_empty());
        assert_eq!(wn_info(&e).marked, 0);
    }
    type_text(&mut e, "测试🧑‍💻e\u{301}");
    e.key(8, false);
    assert_eq!(e.d.cell().s, "测试🧑‍💻");
    e.key(8, false);
    assert_eq!(e.d.cell().s, "测试");
    e.key(10, false);
    e.key(10, false);
    e.key(10, false);
    assert!(e.d.cell().s.is_empty());
    e.input("c", 1, -1, 0, 1);
    e.key(16, false);
    assert!(e.mark.is_none());
    assert!(e.d.cell().s.is_empty());
}
#[test]
fn split_merge_format_history() {
    let mut e = Wn::new();
    wn_jump(&mut e, 5);
    type_text(&mut e, "abc中文");
    e.key(1, true);
    e.key(1, true);
    e.key(13, false);
    assert_eq!(e.d.cell().runs[0].a, 3);
    e.key(1, false);
    e.key(7, false);
    assert_eq!(e.d.blocks.len(), 10001);
    assert_eq!(e.d.cell().s, "中文");
    assert_eq!(e.d.cell().runs[0].a, 0);
    e.key(8, false);
    assert_eq!(e.d.cell().s, "abc中文");
    assert_eq!(e.d.blocks.len(), 10000);
    e.key(10, false);
    e.key(10, false);
    assert_eq!(e.d.cell().s, "abc中文");
}
#[test]
fn slash_table_and_fold() {
    let mut e = Wn::new();
    wn_jump(&mut e, 5);
    type_text(&mut e, "/");
    e.key(3, false);
    e.key(7, false);
    assert_eq!(e.d.blocks[4].kind, Table);
    e.key(17, false);
    type_text(&mut e, "name");
    assert_eq!(e.d.blocks[4].cells[1].s, "name");
    e.key(10, false);
    e.key(10, false);
    assert_eq!(e.d.blocks[4].kind, P);
    e.d.toggle(11, 0);
    assert_eq!(e.d.blocks[11].count(), 2);
    e.d.toggle(3, 0);
    assert!(!e.d.blocks[3].cells[0].checked);
    assert!(e.d.move_group(3..4, 8000, 0));
    assert_eq!(e.d.blocks[7999].kind, Tasks);
    e.key(10, false);
    assert_eq!(e.d.blocks[3].kind, Tasks);
    e.key(10, false);
    assert!(e.d.blocks[3].cells[0].checked);
}
#[test]
fn height_index() {
    let mut d = Doc::new();
    let mut y = 0.;
    for i in 0..10000 {
        let h = 20. + (i % 30) as f32;
        d.heights.set(i, h);
        assert_eq!(d.heights.y(i), y);
        assert_eq!(d.heights.at(y), i);
        assert_eq!(d.heights.at(y + h - 1.), i);
        y += h;
    }
    assert_eq!(d.heights.at(y + 100.), 9999);
}
#[test]
fn code_line_cursor() {
    let mut e = Wn::new();
    wn_jump(&mut e, 11);
    e.key(2, false);
    e.key(4, false);
    assert_eq!(e.d.pos.b, 10);
    assert_eq!(e.d.pos.u, 13);
    e.key(3, false);
    assert_eq!(e.d.pos.u, 1);
    e.key(7, false);
    assert_eq!(e.d.blocks.len(), 10000);
}

#[test]
fn selection_across_cells_copy_format_replace_reverse_undo() {
    let mut e = Wn::new();
    let a = Pos {
        b: 0,
        c: 0,
        u: 2,
        anchor: 2,
    };
    let b = Pos {
        b: 1,
        c: 0,
        u: 3,
        anchor: 3,
    };
    e.d.select(b, a);
    let text = e.d.selected();
    assert!(text.contains("体验研究计划\n这是一"));
    e.key(19, false);
    assert!(
        e.d.blocks[0].cells[0]
            .runs
            .iter()
            .any(|r| r.flags & 32 != 0)
    );
    e.key(10, false);
    assert_eq!(e.d.selected(), text);
    type_text(&mut e, "变更");
    assert_eq!(e.d.blocks.len(), 9999);
    assert!(e.d.cell().s.starts_with("写作变更份"));
    e.key(10, false);
    assert_eq!(e.d.selected(), text);
    e.key(12, false);
    let full = e.d.selected();
    assert!(full.contains("文档中点") && full.contains("到达末尾"));
    type_text(&mut e, "保留");
    assert_eq!(e.d.blocks.len(), 1);
    e.key(10, false);
    assert_eq!(e.d.selected(), full);
}
#[test]
fn filter_commands_and_grid() {
    let mut e = Wn::new();
    wn_jump(&mut e, 5);
    type_text(&mut e, "/");
    assert_eq!(e.options().len(), 21);
    for t in ["t", "a", "b", "l", "e"] {
        type_text(&mut e, t);
    }
    assert_eq!(e.options(), [(Table, "表格")]);
    e.key(7, false);
    type_text(&mut e, "A");
    e.key(17, false);
    type_text(&mut e, "B");
    e.key(24, false);
    assert_eq!(e.d.blocks[4].cols(), 4);
    e.key(22, false);
    assert_eq!(e.d.blocks[4].cells.len(), 16);
    e.key(23, false);
    e.key(25, false);
    assert_eq!(e.d.blocks[4].cols(), 3);
    assert_eq!(e.d.blocks[4].cells[1].s, "B");
    e.key(10, false);
    assert_eq!(e.d.blocks[4].cols(), 4);
}
#[test]
fn mixed_styles_and_lists() {
    let mut e = Wn::new();
    wn_jump(&mut e, 4);
    e.key(4, false);
    e.key(17, false);
    assert_eq!(e.d.cell().depth, 1);
    e.key(17, true);
    assert_eq!(e.d.cell().depth, 0);
    wn_jump(&mut e, 5);
    type_text(&mut e, "@");
    type_text(&mut e, "li");
    e.key(7, false);
    assert_eq!(e.d.cell().s, "@Lin ");
    for _ in 0..4 {
        e.key(1, true)
    }
    for k in [13, 14, 15, 19, 20, 21] {
        e.key(k, false)
    }
    assert_eq!(e.d.cell().runs[0].flags, 63);
}
#[test]
fn attachment_and_recovery() {
    let mut e = Wn::new();
    wn_jump(&mut e, 5);
    let bytes = include_bytes!("../assets/session-plan.png");
    unsafe {
        assert_eq!(actions::wn_attach(&mut e, bytes.as_ptr(), 8), 0);
        assert_eq!(actions::wn_attach(&mut e, bytes.as_ptr(), bytes.len()), 1);
    }
    assert_eq!(e.d.blocks[4].kind, Picture);
    assert_eq!(
        e.d.blocks[4]
            .extras
            .as_ref()
            .unwrap()
            .image
            .as_ref()
            .unwrap()
            .width,
        1120
    );
    e.key(10, false);
    assert_eq!(e.d.blocks.len(), 10000);
    e.key(11, false);
    assert_eq!(e.d.blocks.len(), 10001);
}
#[test]
fn highlight_multiline_and_unicode() {
    for (lang, src) in [
        ("rust", "fn test(){/*跨\n行*/ let a=\"🦀\";}"),
        ("python", "def test():\n    return '中文'"),
        ("javascript", "function a(){ return 42; }"),
    ] {
        let runs = syntax::highlight(lang, src);
        assert!(runs.iter().any(|r| r.color == 0xcf222e), "{lang}");
        assert_eq!(runs.last().unwrap().b, units(src));
        assert!(runs.windows(2).all(|p| p[0].b == p[1].a));
    }
}

#[test]
fn reverse_rectangle_merge_split_and_resize() {
    let mut d = Doc::new();
    let index = 7;
    let original = d.blocks[index].clone();
    let cell = |c| Pos {
        b: index,
        c,
        ..Default::default()
    };
    d.select(cell(2), cell(4));
    assert_eq!(d.rect(), Some([0, 1, 1, 2]));
    assert_eq!(
        d.selected(),
        "时长\t记录重点\n3 分钟\t找到第一处想修改的文字"
    );
    let fragment = d.copy_json();
    d.merge();
    assert_eq!(d.blocks[index].master(5), 1);
    assert!(d.cell().s.contains("记录重点"));
    d.merge();
    assert!(d.blocks[index].merged().is_empty());
    d.history(false);
    d.history(false);
    assert_eq!(d.blocks[index], original);
    d.select(cell(0), cell(0));
    assert!(d.paste_json(&fragment));
    assert_eq!(d.blocks[index].cells[3].s, "3 分钟");
    d.history(false);
    d.select(cell(0), cell(4));
    d.merge();
    d.grid(2);
    assert_eq!(d.blocks[index].cols(), 4);
    assert_eq!(d.blocks[index].master(6), 0);
}
#[test]
fn marked_clipboard_links_and_mentions() {
    let mut e = Wn::new();
    wn_jump(&mut e, 5);
    type_text(&mut e, "/");
    type_text(&mut e, "text");
    e.key(7, false);
    type_text(&mut e, "文🧑‍💻本");
    e.d.pos.anchor = 0;
    e.key(13, false);
    e.key(27, false);
    type_text(&mut e, "https://example.org/笔记");
    e.key(7, false);
    let first = e.d.cell().clone();
    assert_eq!(first.links()[0].b, units(&first.s));
    e.d.pos.anchor = 0;
    let saved = e.d.copy_json();
    let mut n = 0;
    rich::wn_rtf(&mut e, &mut n);
    assert!(e.buffer.starts_with("{\\rtf1") && e.buffer.contains("\\b "));
    e.d.pos.anchor = e.d.pos.u;
    e.key(7, false);
    assert!(e.d.paste_json(&saved));
    assert_eq!(e.d.cell(), &first);
    e.key(10, false);
    assert!(e.d.cell().s.is_empty());
    type_text(&mut e, "@");
    type_text(&mut e, "ad");
    e.key(7, false);
    assert!(e.d.cell().links()[0].mention);
    assert_eq!(e.d.cell().links()[0].target, "ada");
    let mut invalid: serde_json::Value = serde_json::from_str(&saved).unwrap();
    invalid["blocks"][0]["cells"][0]["runs"][0]["b"] = 9999.into();
    assert!(!e.d.paste_json(&invalid.to_string()));
    assert!(!rich::safe_url("file:///tmp"));
}
#[test]
fn virtual_blocks_survive_eviction_and_order_changes() {
    let mut d = Doc::new();
    d.jump(10);
    d.replace("可恢复");
    let changed = d.blocks[10].clone();
    assert!(d.move_group(10..11, 9988, 0));
    for i in (0..9990).step_by(15) {
        d.blocks.prepare(i);
        let _ = &d.blocks[i];
    }
    d.blocks.prepare(0);
    assert_eq!(d.blocks[9987], changed);
    d.history(false);
    assert_eq!(d.blocks[10], changed);
    d.history(false);
    assert_eq!(d.blocks[10], Block::parse(SOURCE.lines().nth(10).unwrap()));
}
#[test]
fn math_svg_and_all_toolbar_icons() {
    let mut f = formula::Formulas::default();
    let a = f.get(r"\frac{x^2}{\sqrt{1+y}}").unwrap();
    assert!(a.width > 10 && a.height > 20 && a.bgra.iter().any(|p| *p != 0));
    f.begin();
    assert!(f.get(r"\nosuchmathcommand").is_none());
    for i in 0..26 {
        assert!(icons::themed(i, false, 0).bgra.iter().any(|v| *v > 0));
    }
}
#[test]
fn nested_tasks_inside_fold_and_undo() {
    let mut e = Wn::new();
    wn_jump(&mut e, 5);
    type_text(&mut e, "/");
    type_text(&mut e, "details");
    e.key(7, false);
    type_text(&mut e, "下周");
    e.key(7, false);
    type_text(&mut e, "/");
    type_text(&mut e, "todo");
    e.key(7, false);
    type_text(&mut e, "写作");
    e.key(7, false);
    e.key(17, false);
    type_text(&mut e, "提纲");
    assert_eq!(e.d.cell().role, Some(Tasks));
    assert_eq!(e.d.cell().depth, 1);
    e.d.toggle(4, 2);
    assert!(e.d.cell().checked);
    e.d.toggle(4, 0);
    assert_eq!(e.d.blocks[4].count(), 1);
    e.key(10, false);
    assert_eq!(e.d.blocks[4].cells[2].s, "提纲");
}
#[test]
fn cold_index_matches_live_geometry_hints() {
    let blocks = crate::store::Blocks::open();
    for (i, b) in blocks.iter().enumerate() {
        assert_eq!(blocks.estimate(i), b.estimate(), "hint mismatch {i}");
    }
}
#[test]
fn select_all_does_not_materialize_document() {
    let mut e = Wn::new();
    e.key(12, false);
    let before = e.d.blocks.resident();
    let s = e.d.selected();
    assert!(s.contains("第 10,000 块"));
    assert!(e.d.blocks.resident() <= before + 2);
}
#[test]
fn mention_is_one_edit_unit() {
    let mut e = Wn::new();
    wn_jump(&mut e, 5);
    type_text(&mut e, "@");
    type_text(&mut e, "ad");
    e.key(7, false);
    e.key(8, false);
    assert_eq!(e.d.cell().s, "@Ada");
    e.key(8, false);
    assert_eq!(e.d.cell().s, "");
    e.key(10, false);
    assert_eq!(e.d.cell().links()[0].target, "ada");
}

#[test]
fn automatic_block_types_and_history() {
    for (marker, k) in [
        ("# ", H1),
        ("### ", Heading(3)),
        ("> ", Quote),
        ("- ", Bullets),
        ("[x] ", Tasks),
        ("```rust ", Code),
        ("1. ", Numbers),
        ("---", Rule),
    ] {
        let mut e = Wn::new();
        wn_jump(&mut e, 5);
        for ch in marker.chars() {
            type_text(&mut e, &ch.to_string());
        }
        assert_eq!(e.d.blocks[4].kind, k);
        e.key(10, false);
        assert_eq!(e.d.cell().s, marker[..marker.len() - 1]);
    }
    let mut e = Wn::new();
    wn_jump(&mut e, 5);
    for c in "**中文**".chars() {
        type_text(&mut e, &c.to_string())
    }
    assert_eq!(e.d.cell().s, "中文");
    assert_eq!(e.d.cell().runs[0].flags, 1);
}
#[test]
fn formula_modes_are_unicode_safe() {
    let mut e = Wn::new();
    wn_jump(&mut e, 5);
    type_text(&mut e, "$$$\\frac{a}{b}$$$");
    assert_eq!(e.d.blocks[4].kind, Math);
    assert_eq!(e.d.cell().s, r"\frac{a}{b}");
    e.key(10, false);
    assert_eq!(e.d.blocks[4].kind, P);
    assert_eq!(formula::ranges("🦀中$$x$$ + $$a+b$$"), [3..8, 11..18]);
    assert!(formula::ranges("$$$x$$$").is_empty());
    assert!(e.formulas.inline(r"x^2").unwrap().width > 0);
}
#[test]
fn structured_clipboard_is_inert_and_round_trips() {
    let f=html::read(r#"<h2>标题</h2><p><b>你好</b><a href="https://example.org/">文档</a><script>bad</script></p><ul><li>first<ul><li>child</li></ul></li></ul><table><tr><td>A</td><td>B</td></tr></table>"#).unwrap();
    assert_eq!(f.blocks[0].kind, H2);
    assert_eq!(f.blocks[1].cells[0].s, "你好文档");
    assert_eq!(f.blocks[1].cells[0].runs[0].flags, 1);
    assert_eq!(f.blocks[1].cells[0].links()[0].a, 2);
    assert_eq!(f.blocks[3].level, 1);
    assert_eq!(f.blocks[4].cols(), 2);
    let round = html::read(&html::write(&f)).unwrap();
    assert_eq!(round.blocks[1].cells[0], f.blocks[1].cells[0]);
    let t = html::read(r#"<a href="file:///tmp">hello</a><img src="https://example.org/image">"#)
        .unwrap();
    assert!(t.blocks[0].cells[0].links().is_empty());
    let mut e = Wn::new();
    wn_jump(&mut e, 5);
    assert!(e.d.paste_fragment(f));
    assert_eq!(e.d.blocks.len(), 10004);
    e.key(10, false);
    assert_eq!(e.d.blocks.len(), 10000)
}
#[test]
fn branch_fold_reorder_roundtrip() {
    let mut e = Wn::new();
    wn_jump(&mut e, 12);
    e.key(30, false);
    type_text(&mut e, "/");
    type_text(&mut e, "table");
    e.key(7, false);
    assert_eq!(e.d.blocks[12].kind, Table);
    assert_eq!(e.d.blocks[12].level, 1);
    e.key(30, false);
    type_text(&mut e, "孙节点");
    assert_eq!(e.d.blocks[13].level, 2);
    e.d.toggle(11, 0);
    assert!(e.d.heights.hidden(12) && e.d.heights.hidden(13));
    assert!(e.d.move_group(11..14, 23, 0));
    assert_eq!(e.d.blocks[20].kind, Fold);
    assert_eq!(e.d.blocks[22].cells[0].s, "孙节点");
    e.key(10, false);
    e.key(10, false);
    assert_eq!(e.d.blocks[13].level, 2);
    assert!(!e.d.heights.hidden(13));
    wn_jump(&mut e, 14);
    e.key(31, false);
    assert_eq!(e.d.blocks[13].level, 1);
    e.key(32, false);
    assert_eq!(e.d.blocks[13].level, 2);
}
#[test]
fn windows_rtf_fallback_and_unicode() {
    let data = br"{\rtf1\ansi\uc1{\fonttbl{\f0 Arial;}}{\b Hello} \u20013?\u25991?\par {\i End}}";
    let mut e = Wn::new();
    wn_jump(&mut e, 5);
    assert_eq!(
        unsafe { rich::wn_paste(&mut e, data.as_ptr(), data.len(), 3) },
        1
    );
    let a = &e.d.blocks[4].cells[0];
    assert_eq!(a.s, "Hello 中文");
    assert_eq!(a.runs[0].flags, 1);
    let b = &e.d.blocks[5].cells[0];
    assert_eq!(b.s, "End");
    assert_eq!(b.runs[0].flags, 2);
    e.key(10, false);
    assert_eq!(e.d.blocks.len(), 10000);
}
#[test]
fn packed_document_roundtrip() {
    let b = crate::store::Blocks::open();
    for (i, line) in SOURCE.lines().enumerate() {
        assert_eq!(b.read(i).as_ref(), &Block::parse(line), "block {i}");
    }
}
#[test]
fn nested_cells_keep_structure_and_undo() {
    let mut e = Wn::new();
    wn_jump(&mut e, 8);
    let prior = e.d.blocks[7].clone();
    e.key(36, false);
    assert_eq!(e.parents.len(), 1);
    e.key(6, false);
    e.key(7, false);
    type_text(&mut e, "/");
    type_text(&mut e, "2col");
    e.key(7, false);
    assert_eq!(e.d.blocks[1].kind, Columns(2));
    e.key(36, false);
    type_text(&mut e, "/");
    type_text(&mut e, "todo");
    e.key(7, false);
    type_text(&mut e, "跟踪进展");
    e.key(16, false);
    e.key(16, false);
    assert!(e.parents.is_empty());
    assert!(e.d.cell().s.contains("跟踪进展"));
    let original = e.d.cell().clone();
    e.key(10, false);
    assert_eq!(e.d.blocks[7], prior);
    e.key(11, false);
    assert_eq!(e.d.cell(), &original);
    e.key(36, false);
    assert_eq!(e.d.blocks[1].kind, Columns(2));
    assert_eq!(
        e.d.blocks[1].cells[0].content.as_ref().unwrap()[0].kind,
        Tasks
    );
}
#[test]
fn merged_html_keeps_nested_contents_and_spans() {
    let s = r#"<table><tr><th colspan="2">标题</th><td rowspan="2"><p>第一个</p><ul><li>子项</li></ul></td></tr><tr><td>A</td><td>B</td></tr></table>"#;
    let f = html::read(s).unwrap();
    let b = &f.blocks[0];
    assert_eq!(b.cols(), 3);
    assert_eq!(b.master(1), 0);
    assert_eq!(b.master(5), 2);
    assert_eq!(b.cells[2].content.as_ref().unwrap()[1].kind, Bullets);
    let g = html::read(&html::write(&f)).unwrap();
    assert_eq!(b, &g.blocks[0]);
}
