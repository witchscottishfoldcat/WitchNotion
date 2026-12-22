use super::*;
use crate::store::Blocks;
use std::fs;
fn open(text: &str) -> Blocks {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("note.md");
    fs::write(&file, text).unwrap();
    let base = Base::open(&file, 4).unwrap();
    let order: Vec<_> = (0..base.len() as u32)
        .flat_map(|i| (i | TAG).to_le_bytes())
        .collect();
    Blocks::restore_inner(&order, std::iter::empty(), Some(base)).unwrap()
}
fn output(b: &Blocks) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("copy.md");
    export_copy(b, &path).unwrap();
    fs::read_to_string(path).unwrap()
}
#[test]
fn byte_preservation() {
    for s in [
        "",
        "  \t\n",
        "\u{feff}",
        "\u{feff}---\r\ntitle: 日记\r\n---\r\n\r\n# 标题\r\n\r\n🍵末尾  ",
        "a\n---\n> one\n>\n> two\n",
        "<script>nothing()</script>\n\n[外链][id]\n\n[id]: /relative\n",
        "![图片](assets/test.png)\n\n<!-- unknown -->\n",
        "    代码块\n\n~~~rust\n// hi\n\n## 内容\n~~~\n",
        "| 日期 | 进度 |\n|:---|---:|\n| 1 | 100% |\n",
        "- [ ] 一\n\n- [x] 二\n",
        "中文 **粗体** 与 _重点_\r\n\r\n最后一行",
        "<!-- wn:columns -->\n\n内文\n\n<!-- /wn:columns -->",
    ] {
        assert_eq!(output(&open(s)), s);
    }
}
#[test]
fn safe_gfm_blocks() {
    let b = open(
        "# 标题\n\n中文🌿 **粗体** 和 [资料](https://example.org/)\n\n- [x] 猫\n    - [ ] 花\n\n| 名 | 值 |\n| --- | --- |\n| A | 123 |\n\n~~~rust\n// 代码\n\n## 不是标题\n~~~\n\n> 引用\n\n---\n",
    );
    assert_eq!(
        b.iter().map(|b| b.kind).collect::<Vec<_>>(),
        [
            Kind::H1,
            Kind::P,
            Kind::Tasks,
            Kind::Table,
            Kind::Code,
            Kind::Quote,
            Kind::Rule
        ]
    );
    assert_eq!(b[1].cells[0].runs[0].a, 5);
    assert_eq!(b[1].cells[0].annotations[0].target, "https://example.org/");
    assert_eq!(b[2].cells[1].depth, 1);
    assert!(b[2].cells[0].checked);
    assert_eq!(b[3].cols(), 2);
    assert_eq!(b[4].language(), "rust");
    assert!(b[4].cells[0].s.contains("## 不是标题"));
}
#[test]
fn edit_move_undo_preserve_untouched() {
    let src = "\u{feff}标题\r\n====\r\n\r\n第一段\r\n\r\n末字";
    let mut b = open(src);
    let old = b[1].clone();
    let mut changed = old.clone();
    changed.cells[0].s = "第一段🌿中文".into();
    b.splice(1, 1, &[changed]);
    assert_eq!(output(&b), src.replace("第一段", "第一段🌿中文"));
    b.splice(1, 1, &[old]);
    assert_eq!(output(&b), src);
    b.relocate(1, 0, 1);
    assert_eq!(output(&b), "\u{feff}第一段\r\n\r\n标题\r\n====\r\n\r\n末字");
}
#[test]
fn refuses_lossy_and_existing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("note.md");
    let mut b = open("文本");
    let mut changed = b[0].clone();
    changed.cells[0].runs.push(crate::model::Run {
        a: 0,
        b: 1,
        flags: 32,
        color: 0,
    });
    b.splice(0, 1, &[changed]);
    assert!(export_copy(&b, &path).is_err());
    assert!(!path.exists());
    fs::write(&path, "外部版本").unwrap();
    assert!(export_copy(&open("app"), &path).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "外部版本");
    for bad in [vec![0xff, 0xfe], vec![b'A', 0, b'B']] {
        fs::write(&path, bad).unwrap();
        assert!(Base::open(&path, 1).is_err());
    }
}
#[test]
fn viewport_and_negative_boundaries() {
    let source =
        "## 标题\n\n段落 **重点**\n\n~~~rust\n\n## 围栏\n~~~\n\n- 一\n\n- 二\n\n".repeat(2500);
    let mut b = open(&source);
    assert_eq!(b.len(), 10000);
    assert_eq!(b.resident(), 0);
    assert_eq!(
        codec::starts(&source),
        (0..b.len())
            .map(|i| b.base.as_ref().unwrap().start(i))
            .collect::<Vec<_>>()
    );
    for i in (0..b.len()).step_by(4) {
        b.prepare(i);
        assert_eq!(b[i + 2].kind, Kind::Code);
        assert_eq!(b[i + 3].count(), 2);
    }
    assert!(b.resident() < 193);
    assert_eq!(output(&b), source);
    let suspicious = format!("[看资料][id]\n\n{source}[id]: /path\n");
    let fallback = open(&suspicious);
    assert_eq!(
        fallback.base.as_ref().unwrap().opaque_count(),
        fallback.len()
    );
    assert_eq!(output(&fallback), suspicious);
}

#[test]
fn minimal_splice_and_extension_guard() {
    let s = "## 走过_柳树_，今天 +1!  \r\n\r\n---\r\n";
    let mut b = open(s);
    let mut block = b[0].clone();
    block.cells[0].replace(0, 0, "🍀");
    b.splice(0, 1, &[block]);
    assert_eq!(output(&b), s.replacen("走过", "🍀走过", 1));
}
#[test]
fn checked_task_table_and_new_paragraph() {
    let mut b = open("- [ ] 一\n- [x] 二\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n");
    let mut task = b[0].clone();
    task.cells[0].checked = true;
    b.splice(0, 1, &[task]);
    let mut table = b[1].clone();
    table.cells[2].s = "五".into();
    b.splice(1, 1, &[table]);
    b.splice(
        2,
        0,
        &[Block::plain(Cell {
            s: "尾行".into(),
            ..Default::default()
        })],
    );
    let out = output(&b);
    assert!(out.starts_with("- [x] 一"));
    assert!(out.contains("| 五 | 2 |"));
    assert!(out.contains("尾行"));
}

#[test]
fn sparse_slots_reuse_and_eviction_match_full_document() {
    let source = (0..385)
        .map(|i| format!("第 {i} 段🌿\n\n"))
        .collect::<String>();
    let mut blocks = open(&source);
    let mut full = blocks.copy(0..blocks.len());
    for step in 0..96 {
        let i = (step * 63 + 1) % blocks.len();
        blocks.prepare(i);
        assert_eq!(blocks[i], full[i]);
        let mut edited = blocks[i].clone();
        edited.cells[0].s = format!("重写 {step}").into();
        blocks.splice(i, 1, std::slice::from_ref(&edited));
        full[i] = edited;
        let j = (i + 129) % blocks.len();
        if step % 2 == 0 {
            blocks.relocate(i, j, 1);
            let old = full.remove(i);
            full.insert(j, old);
        } else {
            let blank = Block::plain(Cell {
                s: format!("新增 {step}").into(),
                ..Default::default()
            });
            blocks.splice(i, 1, &[]);
            full.remove(i);
            blocks.splice(j, 0, std::slice::from_ref(&blank));
            full.insert(j, blank);
        }
        assert_eq!(blocks.copy(0..blocks.len()), full);
        for &pos in &[0, 63, 64, 127, 128, 384] {
            blocks.prepare(pos);
            assert_eq!(blocks[pos], full[pos]);
        }
    }
    let bytes = output(&blocks);
    let reopened = open(&bytes);
    for (i, original) in full.iter().enumerate() {
        assert_eq!(reopened[i].cells, original.cells);
    }
}

#[test]
fn private_pool_keys_cannot_be_injected_through_layout() {
    let private = 0x4000_0000u32.to_le_bytes();
    assert!(Blocks::restore(&private, std::iter::empty()).is_err());
    assert!(Blocks::restore(&u32::MAX.to_le_bytes(), std::iter::empty()).is_err());
}
