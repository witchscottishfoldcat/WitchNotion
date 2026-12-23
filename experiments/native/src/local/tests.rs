use super::*;
use rusqlite::Connection;
use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static ID: AtomicUsize = AtomicUsize::new(1);
        let p = std::env::temp_dir().join(format!(
            "wn-workspace-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn open(&self) -> Workspace {
        let (db, t, b) = Storage::open(&self.0).unwrap();
        Workspace::new(db, t, b)
    }
    fn inspect(&self) -> Connection {
        Connection::open(self.0.join("workspace.sqlite3")).unwrap()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn type_in(mut app: &mut Workspace, s: &str) {
    app.ime(Ime {
        text: s,
        preedit: None,
        replace: None,
    });
}
fn wait_for(app: &mut Workspace) {
    let t = Instant::now();
    while app.db.pending() && t.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(15));
        app.db.poll();
    }
    assert!(!app.db.pending());
}

#[test]
fn autosave_idle_and_flush_before_exit() {
    let dir = Temp::new();
    let mut app = dir.open();
    assert!(Storage::open(&dir.0).is_err());
    app.activate(2);
    type_in(&mut app, "中文📝");
    assert!(app.db.pending());
    wait_for(&mut app);
    let c = dir.inspect();
    let data: Vec<u8> = c
        .query_row("select data from blocks where page=2 and slot=0", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<crate::model::Block>(&data)
            .unwrap()
            .cells[0]
            .s,
        "中文📝"
    );
    type_in(&mut app, "再写");
    (&mut app).event(Event::Closing);
    drop(app);
    let mut app = dir.open();
    assert_eq!(app.tree.active, 2);
    type_in(&mut app, "。");
    assert_eq!(app.editor.editor.d.cell().s, "中文📝再写。");
}
#[test]
fn uninterrupted_typing_has_a_deadline() {
    let dir = Temp::new();
    let mut app = dir.open();
    let con = dir.inspect();
    for _ in 0..34 {
        type_in(&mut app, "字");
        std::thread::sleep(Duration::from_millis(100))
    }
    let revision: i64 = con
        .query_row("select revision from workspace", [], |r| r.get(0))
        .unwrap();
    assert_eq!(revision, 2);
    app.db.poll();
    assert!(app.db.pending());
    assert!(app.flush());
}
#[test]
fn tree_copy_move_fold_trash_and_reopen() {
    let dir = Temp::new();
    let mut app = dir.open();
    app.add(2, None);
    type_in(&mut app, "子页");
    app.end_title(false);
    type_in(&mut app, "子页正文");
    let child = app.tree.active;
    assert!(!app.tree.move_to(1, child, None));
    assert!(app.tree.move_to(child, 1, Some(2)));
    assert_eq!(app.tree.visible(false)[1].0, child);
    app.action(child, Action::Down);
    assert_eq!(app.tree.visible(false)[2].0, child);
    app.action(child, Action::Copy);
    let copy = app.tree.active;
    app.end_title(false);
    assert_eq!(app.editor.editor.d.cell().s, "子页正文");
    type_in(&mut app, "编辑");
    app.remove(copy);
    app.remove(1);
    assert!(app.tree.hidden(child));
    app.action(1, Action::Restore);
    assert!(!app.tree.hidden(child));
    assert!(app.tree.hidden(copy));
    app.action(1, Action::Fold);
    assert_eq!(app.rows.len(), 2);
    assert!(app.flush());
    drop(app);
    let mut app = dir.open();
    assert_eq!(app.rows.len(), 2);
    assert_eq!(app.tree.page(child).name, "子页");
    assert!(app.activate(child));
    assert_eq!(app.editor.editor.d.cell().s, "子页正文");
    app.remove(1);
    app.remove(3);
    assert!(app.tree.validate());
    assert_eq!(app.rows.len(), 1);
}
#[test]
fn failed_commit_keeps_draft_and_retries() {
    let dir = Temp::new();
    let mut app = dir.open();
    let c = dir.inspect();
    c.execute_batch("CREATE TRIGGER simulated_full BEFORE INSERT ON blocks BEGIN SELECT RAISE(ABORT,'full'); END;").unwrap();
    type_in(&mut app, "先写");
    assert!(!app.activate(2));
    assert_eq!(app.tree.active, 1);
    assert!(app.db.pending() && app.db.error.is_some());
    type_in(&mut app, "后写");
    c.execute_batch("DROP TRIGGER simulated_full").unwrap();
    assert!(app.activate(2));
    assert!(app.activate(1));
    assert!(app.editor.editor.d.cell().s.starts_with("先写后写"));
}
#[test]
fn sparse_10k_move_undo_and_nested_changes() {
    let dir = Temp::new();
    let mut app = dir.open();
    app.activate(3);
    app.editor.editor.d.jump(4999);
    type_in(&mut app, "五千");
    app.editor.editor.d.reorder(4999, 5000);
    app.collect();
    app.editor.editor.d.history(false);
    app.collect();
    app.editor.editor.d.history(true);
    app.collect();
    assert!(app.flush());
    let c = dir.inspect();
    assert_eq!(
        c.query_row("select count(*) from blocks where page=3", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        1
    );
    app.editor.editor.d.jump(7);
    assert!(app.editor.editor.enter_cell());
    type_in(&mut app, "单元格");
    assert!(app.activate(1));
    assert!(app.activate(3));
    let blocks = &app.editor.editor.d.blocks;
    assert_eq!(blocks.len(), 10000);
    assert!(blocks[5000].cells[0].s.starts_with("五千"));
    assert!(blocks[7].cells[0].s.starts_with("单元格"));
    assert!(blocks.resident() < 5);
}
#[test]
fn unknown_version_is_not_reset() {
    let dir = Temp::new();
    drop(dir.open());
    let con = dir.inspect();
    con.execute_batch("PRAGMA user_version=99").unwrap();
    assert!(Storage::open(&dir.0).is_err());
    assert_eq!(
        con.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        99
    );
}

#[test]
fn sidebar_clicks_drag_and_restore() {
    let dir = Temp::new();
    let mut app = dir.open();
    fn gesture(mut app: &mut Workspace, y: f32, to: Option<f32>) {
        for phase in [Pointer::Down, Pointer::Drag, Pointer::Up] {
            if phase == Pointer::Drag && to.is_none() {
                continue;
            }
            app.event(Event::Pointer {
                phase,
                at: Point {
                    x: 98.,
                    y: if phase == Pointer::Down {
                        y
                    } else {
                        to.unwrap_or(y)
                    },
                },
                modifiers: Modifiers::default(),
            });
        }
    }
    gesture(&mut app, 230., Some(195.));
    assert_eq!(app.tree.page(3).parent, 2);
    gesture(&mut app, 160., Some(230.));
    assert_eq!(app.tree.page(1).parent, 0);
    gesture(&mut app, 230., None);
    assert_eq!(app.tree.active, 3);
    app.remove(2);
    assert_eq!(app.tree.active, 1);
    gesture(&mut app, 755., None);
    assert!(app.trash);
    gesture(&mut app, 160., None);
    assert_eq!(app.tree.active, 2);
    assert!(!app.trash);
    assert_eq!(app.rows.len(), 3);
    assert!(app.flush());
    drop(app);
    assert_eq!(dir.open().tree.page(3).parent, 2);
}

#[test]
fn title_and_preedit_do_not_replace_body() {
    let dir = Temp::new();
    let mut app = dir.open();
    app.rename(2);
    (&mut app).ime(Ime {
        text: "待选",
        preedit: Some(2..2),
        replace: None,
    });
    assert_eq!(app.tree.page(2).title(), "我的第一篇笔记");
    type_in(&mut app, "临时标题");
    app.end_title(true);
    assert_eq!(app.tree.page(2).title(), "我的第一篇笔记");
    type_in(&mut app, "正文");
    app.rename(2);
    type_in(&mut app, "正式标题");
    app.end_title(false);
    assert!(app.flush());
    drop(app);
    let app = dir.open();
    assert_eq!(app.tree.page(2).title(), "正式标题");
    assert_eq!(app.editor.editor.d.cell().s, "正文")
}

#[test]
fn close_with_visible_composition_and_explicit_cancel() {
    for cancelled in [false, true] {
        let dir = Temp::new();
        let mut app = dir.open();
        app.activate(2);
        type_in(&mut app, "重开测试退出前输");
        (&mut app).event(Event::Compose("入"));
        if cancelled {
            (&mut app).event(Event::Compose(""));
        }
        (&mut app).event(Event::Closing);
        drop(app);
        let reopened = dir.open();
        assert_eq!(
            reopened.editor.editor.d.cell().s,
            if cancelled {
                "重开测试退出前输"
            } else {
                "重开测试退出前输入"
            }
        );
    }
}
#[test]
fn ime_title_close_is_idempotent() {
    let dir = Temp::new();
    let mut app = dir.open();
    app.rename(2);
    (&mut app).event(Event::Compose("未定稿"));
    (&mut app).event(Event::Focus(false));
    (&mut app).event(Event::Closing);
    drop(app);
    assert_eq!(dir.open().tree.page(2).name, "未定稿");
}

fn lookup(app: &mut Workspace, q: &str, scope: Option<Id>) -> Vec<storage::Match> {
    assert!(app.flush());
    app.db
        .search(
            q.into(),
            scope,
            std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1)),
            1,
        )
        .recv_timeout(Duration::from_secs(6))
        .unwrap()
        .unwrap()
}
#[test]
fn search_live_content_scope_short_words_and_trash() {
    let dir = Temp::new();
    let mut app = dir.open();
    app.activate(2);
    type_in(&mut app, "项目计划 MixedCase %_' 💬");
    for q in ["项", "项目", "项目计划", "mixedcase", "%_'", "💬"] {
        let hits = lookup(&mut app, q, Some(2));
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].slot, Some(0));
    }
    let hits = lookup(&mut app, "mixedcase", None);
    assert_eq!(hits[0].id, 2);
    assert!(
        lookup(&mut app, "写作体验研究计划", None)
            .iter()
            .any(|h| h.id == 3 && h.slot == Some(0))
    );
    app.remove(1);
    assert!(lookup(&mut app, "mixedcase", None).is_empty());
    app.action(1, Action::Restore);
    assert_eq!(lookup(&mut app, "mixedcase", None)[0].id, 2);
    app.activate(2);
    app.editor.editor.key(12, false);
    type_in(&mut app, "改名测试");
    assert!(lookup(&mut app, "mixedcase", None).is_empty());
    assert_eq!(lookup(&mut app, "改名测试", None)[0].id, 2);
}
#[test]
fn table_and_code_are_indexed() {
    let dir = Temp::new();
    let mut app = dir.open();
    app.activate(3);
    app.editor.editor.d.jump(7);
    app.editor.editor.enter_cell();
    type_in(&mut app, "嵌套检索");
    assert_eq!(lookup(&mut app, "嵌套检索", Some(3))[0].slot, Some(7));
    app.editor.editor.leave_cell();
    app.editor.editor.d.jump(10);
    type_in(&mut app, "fn needle42()");
    assert_eq!(lookup(&mut app, "needle42", Some(3))[0].slot, Some(10));
}
#[test]
fn page_link_tracks_identity_and_deleted_targets() {
    let dir = Temp::new();
    let mut app = dir.open();
    app.activate(2);
    type_in(&mut app, "@");
    assert!(app.panel.is_some());
    type_in(&mut app, "万块");
    (&mut app).event(Event::Key {
        key: Key::Enter,
        pressed: true,
        modifiers: Default::default(),
    });
    let tag = app.editor.editor.d.cell().links()[0].clone();
    assert_eq!(tag.target, "page:3");
    app.tree.edit(3).name = "重新命名".to_string();
    app.remember();
    app.editor.editor.pending_link = Some(tag.target.clone());
    app.dispatch_editor();
    assert_eq!(app.tree.active, 3);
    app.remove(3);
    app.activate(2);
    app.editor.editor.pending_link = Some(tag.target);
    app.dispatch_editor();
    assert_eq!(app.tree.active, 2);
    assert!(app.panel.is_some());
}
#[test]
fn pictures_are_offline_and_snapshot_recovery_is_reversible() {
    let dir = Temp::new();
    let mut app = dir.open();
    app.activate(2);
    let png = include_bytes!("../../../../src/session-plan.png");
    let original = dir.0.join("原图.png");
    fs::write(&original, png).unwrap();
    app.editor
        .editor
        .attach_file(original.to_str().unwrap())
        .unwrap();
    fs::remove_file(original).unwrap();
    assert!(app.editor.editor.attach_bytes(b"not an image").is_err());
    type_in(&mut app, "备份之前");
    assert!(app.flush());
    let key = app.editor.editor.d.blocks[0]
        .extras
        .as_ref()
        .unwrap()
        .asset
        .clone()
        .unwrap();
    let path = app.db.backup().unwrap();
    type_in(&mut app, "备份之后");
    assert!(app.flush());
    drop(app);
    let mut app = dir.open();
    assert!(app.editor.editor.media.get(&key).is_some());
    let (tree, blocks) = app.db.recover(path).unwrap();
    assert_eq!(tree.active, 2);
    assert_eq!(blocks[1].cells[0].s, "备份之前");
    let raw: Vec<u8> = Connection::open(app.db.dir.join("workspace.sqlite3"))
        .unwrap()
        .query_row("SELECT original FROM media WHERE id=?1", [key], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(raw, png);
    let before = app
        .db
        .backups()
        .unwrap()
        .into_iter()
        .find(|p| p.to_string_lossy().contains("before-restore"))
        .unwrap();
    let (_, blocks) = app.db.recover(before).unwrap();
    assert_eq!(blocks[1].cells[0].s, "备份之前备份之后");
}
#[test]
fn invalid_snapshot_cannot_overwrite_notes() {
    let dir = Temp::new();
    let mut app = dir.open();
    app.activate(2);
    type_in(&mut app, "必须保留");
    assert!(app.flush());
    let path = app.db.backup().unwrap();
    #[cfg(feature = "mdsync")]
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(128)
        .unwrap();
    #[cfg(not(feature = "mdsync"))]
    Connection::open(&path)
        .unwrap()
        .execute_batch("DELETE FROM blocks WHERE page=2")
        .unwrap();
    assert!(app.db.recover(path).is_err());
    drop(app);
    assert_eq!(dir.open().editor.editor.d.cell().s, "必须保留");
}

fn key(mut app: &mut Workspace, key: Key, shift: bool, command: bool) {
    app.event(Event::Key {
        key,
        pressed: true,
        modifiers: Modifiers {
            shift,
            command,
            ..Default::default()
        },
    });
}
fn pointer(mut app: &mut Workspace, phase: Pointer, x: f32, y: f32) {
    app.event(Event::Pointer {
        phase,
        at: Point { x, y },
        modifiers: Modifiers::default(),
    });
}
fn sample(rows: &[&str]) -> Doc {
    Doc::from_blocks(Blocks::owned(
        rows.iter()
            .map(|s| {
                crate::model::Block::plain(Cell {
                    s: s.to_string().into(),
                    ..Default::default()
                })
            })
            .collect(),
    ))
}
#[test]
fn continuous_edit_and_style_boundaries() {
    let dir = Temp::new();
    let mut app = dir.open();
    app.activate(2);
    for c in ["编", "辑", "👩‍💻"] {
        type_in(&mut app, c)
    }
    let undo = Key::Other(if cfg!(target_os = "macos") { 6 } else { 90 });
    let bold = Key::Other(if cfg!(target_os = "macos") { 11 } else { 66 });
    key(&mut app, undo, false, true);
    assert!(app.editor.editor.d.cell().s.is_empty());
    key(&mut app, undo, true, true);
    assert_eq!(app.editor.editor.d.cell().s, "编辑👩‍💻");
    key(&mut app, bold, false, true);
    type_in(&mut app, "AB");
    type_in(&mut app, "C");
    assert_eq!(app.editor.editor.d.cell().flags_at(8), 1);
    key(&mut app, bold, false, true);
    type_in(&mut app, "x");
    assert_eq!(app.editor.editor.d.cell().flags_at(10), 0);
    key(&mut app, Key::Backspace, false, false);
    key(&mut app, Key::Backspace, false, false);
    key(&mut app, undo, false, true);
    assert_eq!(app.editor.editor.d.cell().s, "编辑👩‍💻ABCx");
    key(&mut app, Key::Enter, true, false);
    type_in(&mut app, "软换行");
    assert_eq!(app.editor.editor.d.blocks.len(), 1);
    assert!(app.editor.editor.d.cell().s.ends_with("\n软换行"));
}
#[test]
fn block_range_duplicate_and_delete_undo() {
    let dir = Temp::new();
    let mut app = dir.open();
    let before = app.editor.editor.d.blocks.len();
    key(&mut app, Key::Escape, false, false);
    key(&mut app, Key::Down, true, false);
    assert_eq!(app.editor.editor.group(), 0..2);
    key(
        &mut app,
        Key::Other(if cfg!(target_os = "macos") { 2 } else { 68 }),
        false,
        true,
    );
    assert_eq!(app.editor.editor.group(), 2..4);
    assert_eq!(app.editor.editor.d.blocks.len(), before + 2);
    key(&mut app, Key::Backspace, false, false);
    assert_eq!(app.editor.editor.d.blocks.len(), before);
    app.editor.editor.d.history(false);
    assert_eq!(app.editor.editor.d.blocks.len(), before + 2);
    app.editor.editor.d.history(false);
    assert_eq!(app.editor.editor.d.blocks.len(), before);
}
#[test]
fn compound_column_conversion_and_subtree_undo() {
    let mut d = sample(&["一", "二", "三", "四"]);
    assert!(d.move_group(1..2, 1, 1));
    assert_eq!(d.blocks.subtree_end(0), 2);
    assert!(d.move_group(0..2, 4, 0));
    assert_eq!(d.blocks[3].cells[0].s, "二");
    d.history(false);
    assert!(d.column_drop(0..2, 3, true));
    assert_eq!(d.blocks[1].kind, crate::model::Kind::Columns(2));
    assert_eq!(d.blocks[1].cells[0].content.as_ref().unwrap().len(), 2);
    d.history(false);
    assert_eq!(d.blocks[1].level, 1);
    assert_eq!(d.blocks.len(), 4);
    d.history(true);
    d.history(false);
    assert!(d.convert(2..4, crate::model::Kind::Tasks));
    assert_eq!(d.blocks[3].kind, crate::model::Kind::Tasks);
    d.history(false);
    assert_eq!(d.blocks[2].kind, crate::model::Kind::P);
}
#[test]
fn cross_page_drag_and_undo_commit_both_pages() {
    let dir = Temp::new();
    let mut app = dir.open();
    let len = app.editor.editor.d.blocks.len();
    let first = app.editor.editor.d.cell().s.to_string();
    pointer(&mut app, Pointer::Down, 344., 184.);
    pointer(&mut app, Pointer::Drag, 90., 196.);
    pointer(&mut app, Pointer::Up, 90., 196.);
    assert!(app.flush());
    assert_eq!(app.editor.editor.d.blocks.len(), len - 1);
    assert_eq!(app.db.sync(Some(2)).unwrap().unwrap()[0].cells[0].s, first);
    let undo = Key::Other(if cfg!(target_os = "macos") { 6 } else { 90 });
    key(&mut app, undo, false, true);
    assert!(app.flush());
    assert_eq!(app.editor.editor.d.blocks.len(), len);
    assert!(
        app.db.sync(Some(2)).unwrap().unwrap()[0].cells[0]
            .s
            .is_empty()
    );
    key(&mut app, undo, true, true);
    assert!(app.flush());
    drop(app);
    let mut app = dir.open();
    assert_eq!(app.editor.editor.d.blocks.len(), len - 1);
    app.activate(2);
    assert_eq!(app.editor.editor.d.cell().s, first);
}
#[test]
fn selection_direction_and_structural_shortcuts() {
    let dir = Temp::new();
    let mut app = dir.open();
    let select = Key::Other(if cfg!(target_os = "macos") { 0 } else { 65 });
    key(&mut app, select, false, true);
    assert!(app.editor.editor.d.origin.is_none());
    assert!(!app.editor.editor.d.pos.range().is_empty());
    key(&mut app, select, false, true);
    assert_eq!(app.editor.editor.group(), 0..10);
    key(&mut app, Key::Escape, false, false);
    app.editor.editor.d.jump(0);
    key(&mut app, Key::Backspace, false, false);
    assert_eq!(app.editor.editor.d.blocks[0].kind, crate::model::Kind::P);
    let d = &mut app.editor.editor.d;
    d.mark_rows(3, 1);
    let (a, b) = d.bounds();
    assert_eq!((a.b, b.b), (1, 3));
    d.color_rows(1..4, 0x123456, true);
    assert_eq!(d.blocks[1].cells[0].runs.last().unwrap().color, 0x123456);
}
#[test]
fn block_link_survives_reorder_and_reopen() {
    let dir = Temp::new();
    let mut app = dir.open();
    let id = app.editor.editor.d.link_id(0);
    assert!(app.editor.editor.d.move_group(0..1, 4, 0));
    assert!(app.flush());
    drop(app);
    let mut app = dir.open();
    app.activate(2);
    app.editor.editor.pending_link = Some(format!("witchnotion://1/{id}"));
    app.dispatch_editor();
    assert_eq!(app.tree.active, 1);
    assert_eq!(app.editor.editor.d.pos.b, 3);
}

#[test]
fn edge_scrolling_stops_on_cancel_or_drop() {
    let dir = Temp::new();
    let mut app = dir.open();
    app.activate(3);
    pointer(&mut app, Pointer::Down, 345., 185.);
    pointer(&mut app, Pointer::Drag, 430., 744.);
    assert!(app.interaction.scrolling());
    for _ in 0..8 {
        app.edge_frame(Duration::from_millis(16));
    }
    assert!(app.editor.editor.d.scroll > 30.);
    pointer(&mut app, Pointer::Cancel, 430., 744.);
    assert!(!app.interaction.scrolling());
    assert_eq!(app.editor.editor.d.blocks.len(), 10000);
    app.editor.editor.d.jump(0);
    pointer(&mut app, Pointer::Down, 345., 185.);
    pointer(&mut app, Pointer::Drag, 345., 744.);
    pointer(&mut app, Pointer::Up, 345., 744.);
    assert!(!app.interaction.scrolling());
    assert_eq!(app.editor.editor.d.blocks.len(), 10000);
}

#[test]
fn drag_multiple_rows_into_child_then_undo() {
    let dir = Temp::new();
    let mut app = dir.open();
    pointer(&mut app, Pointer::Down, 271., 184.);
    pointer(&mut app, Pointer::Drag, 271., 234.);
    pointer(&mut app, Pointer::Up, 271., 234.);
    assert_eq!(app.editor.editor.group(), 0..2);
    let first = app.editor.editor.d.blocks[0].clone();
    let target = &app.editor.editor.d.heights;
    let y = 84. + app.editor.editor.d.inset + (target.y(3) + target.y(4)) * 0.5;
    pointer(&mut app, Pointer::Down, 345., 184.);
    pointer(&mut app, Pointer::Drag, 440., y);
    pointer(&mut app, Pointer::Up, 440., y);
    assert_eq!(app.editor.editor.d.blocks[2].level, 1);
    assert_eq!(app.editor.editor.d.blocks[3].level, 1);
    app.editor.editor.d.history(false);
    assert_eq!(app.editor.editor.d.blocks[0], first);
    assert_eq!(app.editor.editor.d.blocks[1].level, 0);
}

#[test]
fn menu_filters_and_no_match_does_not_delete() {
    let dir = Temp::new();
    let mut app = dir.open();
    pointer(&mut app, Pointer::Down, 344., 184.);
    pointer(&mut app, Pointer::Up, 344., 184.);
    assert!(app.interaction.menu());
    type_in(&mut app, "找不到的命令");
    key(&mut app, Key::Enter, false, false);
    assert!(app.interaction.menu());
    key(&mut app, Key::Escape, false, false);
    pointer(&mut app, Pointer::Down, 344., 184.);
    pointer(&mut app, Pointer::Up, 344., 184.);
    type_in(&mut app, "副本");
    key(&mut app, Key::Enter, false, false);
    assert_eq!(app.editor.editor.d.blocks.len(), 11);
    assert_eq!(app.editor.editor.d.blocks[0], app.editor.editor.d.blocks[1]);
}

#[test]
fn heading_buttons_cover_copy_and_recovery() {
    let dir = Temp::new();
    let mut app = dir.open();
    app.activate(2);
    let tap = |app: &mut Workspace, x, y| {
        pointer(app, Pointer::Down, x, y);
        pointer(app, Pointer::Up, x, y);
    };
    tap(&mut app, 385., 85.);
    tap(&mut app, 381., 167.);
    assert!(!app.tree.page(2).icon.is_empty());
    tap(&mut app, 564., 131.);
    tap(&mut app, 415., 212.);
    assert_eq!(app.tree.page(2).cover, "scene-0");
    pointer(&mut app, Pointer::Down, 681., 101.);
    pointer(&mut app, Pointer::Drag, 681., 141.);
    pointer(&mut app, Pointer::Up, 681., 141.);
    let orig = app.tree.page(2).clone();
    assert!(orig.crop < 50);
    assert_eq!(app.editor.editor.d.inset, orig.inset());
    app.add(0, Some(2));
    let copy = app.tree.active;
    assert_eq!(app.tree.page(copy).cover, orig.cover);
    app.end_title(false);
    let backup = app.db.backup().unwrap();
    drop(app);
    let mut app = dir.open();
    assert_eq!(app.tree.page(copy).crop, orig.crop);
    let (tree, _) = app.db.recover(backup).unwrap();
    assert_eq!(tree.page(copy).icon, orig.icon);
}
#[test]
fn old_tree_and_local_photo() {
    let old = r#"{"pages":[{"id":1,"parent":0,"name":"旧页面","folded":false,"deleted":false}],"active":1,"next":2}"#;
    let tree: Tree = serde_json::from_str(old).unwrap();
    assert!(tree.validate() && tree.page(1).cover.is_empty());
    let dir = Temp::new();
    let mut app = dir.open();
    let path = dir.0.join("cover.png");
    fs::write(&path, include_bytes!("../../../../src/session-plan.png")).unwrap();
    app.import_cover(path.to_str().unwrap()).unwrap();
    let id = app.tree.page(1).cover.clone();
    fs::remove_file(path).unwrap();
    let snapshot = app.db.backup().unwrap();
    drop(app);
    let mut app = dir.open();
    assert_eq!(app.tree.page(1).cover, id);
    assert!(app.editor.editor.media.get(&id).is_some());
    let (tree, _) = app.db.recover(snapshot).unwrap();
    assert_eq!(tree.page(1).cover, id);
}
fn forest() -> Doc {
    use crate::model::{Block, Kind};
    let mut list = Block::plain(Cell::default());
    list.kind = Kind::Numbers;
    list.cells = [("甲", 0), ("乙", 1), ("丙", 2), ("丁", 1), ("戊", 0)]
        .iter()
        .map(|&(s, depth)| Cell {
            s: s.into(),
            depth,
            ..Default::default()
        })
        .collect();
    Doc::from_blocks(Blocks::owned(vec![list]))
}
#[test]
fn subtree_reorder_split_exit_and_undo() {
    let mut doc = forest();
    doc.pos.c = 1;
    doc.move_item(true);
    assert_eq!(doc.blocks[0].cells[2].s, "乙");
    assert_eq!(doc.blocks[0].cells[3].s, "丙");
    doc.history(false);
    doc.drop_item(4, 1);
    assert_eq!(doc.blocks[0].cells[2].s, "乙");
    doc.history(false);
    doc.pos.u = 1;
    doc.pos.anchor = 1;
    doc.enter();
    assert_eq!(doc.pos.c, 3);
    assert_eq!(doc.blocks[0].cells[2].s, "丙");
    doc.enter();
    assert_eq!(doc.cell().depth, 0);
    doc.enter();
    assert_eq!(doc.blocks.len(), 3);
    doc.history(false);
    doc.history(false);
    doc.history(false);
    assert_eq!(doc.blocks[0].cells.len(), 5);
}
#[test]
fn reverse_span_mixed_styles_are_uniform() {
    use crate::model::Pos;
    let mut doc = sample(&["ABC", "DEF", "GHI"]);
    let a = Pos {
        u: 1,
        anchor: 1,
        ..Default::default()
    };
    let b = Pos {
        b: 2,
        u: 2,
        anchor: 2,
        ..Default::default()
    };
    doc.pos.u = 2;
    doc.format(1);
    doc.select(b, a);
    doc.format(1);
    assert_eq!(doc.selected(), "BC\nDEF\nGH");
    assert_eq!(doc.selection_flags() & 1, 1);
    doc.link_span("https://example.org");
    assert_eq!(doc.blocks[1].cells[0].links().len(), 1);
    doc.history(false);
    doc.format(1);
    assert_eq!(doc.selection_flags() & 1, 0);
    doc.history(false);
    assert_eq!(doc.selection_flags() & 1, 1);
}
#[test]
fn reverse_list_replace_and_nested_selection() {
    use crate::model::Pos;
    let mut doc = forest();
    doc.select(
        Pos {
            c: 3,
            u: 1,
            anchor: 1,
            ..Default::default()
        },
        Pos {
            c: 1,
            ..Default::default()
        },
    );
    doc.tab(true);
    assert_eq!(doc.blocks[0].cells[2].depth, 1);
    assert_eq!(doc.selected(), "乙\n丙\n丁");
    doc.history(false);
    doc.replace("替换");
    assert_eq!(doc.blocks[0].cells.len(), 3);
    assert_eq!(doc.blocks[0].cells[1].s, "替换");
    doc.history(false);
    assert_eq!(doc.selected(), "乙\n丙\n丁");
}
#[test]
fn slash_wheel_and_inline_safe_conversion() {
    let dir = Temp::new();
    let mut app = dir.open();
    app.activate(2);
    type_in(&mut app, "正文 ");
    type_in(&mut app, "/");
    let e = &mut app.editor.editor;
    e.info.x = 400.;
    e.info.y = 172.;
    e.info.h = 24.;
    assert!(e.menu);
    (&mut app).event(Event::Scroll {
        at: Point { x: 450., y: 285. },
        delta: Point { x: 0., y: 60. },
        modifiers: Default::default(),
    });
    assert_eq!(app.editor.editor.flow.start, 1);
    type_in(&mut app, "h2");
    key(&mut app, Key::Enter, false, false);
    assert_eq!(app.editor.editor.d.cell().s, "正文 ");
    assert_eq!(app.editor.editor.d.blocks[0].kind, crate::model::Kind::H2);
}

#[test]
fn chinese_preedit_replacement_cancellation_and_undo() {
    let mut e = Editor::with_doc(sample(&["甲👩‍💻旧词乙"]));
    let start = crate::model::units("甲👩‍💻") as usize;
    let initial = e.editor.d.pos;
    e.ime(Ime {
        text: "zhong",
        preedit: Some(1..4),
        replace: Some(start..start + 1),
    });
    let st = e.text_state().unwrap();
    assert_eq!(st.value, "甲👩‍💻zhong词乙");
    assert_eq!(st.selected, start + 1..start + 4);
    assert_eq!(st.marked, Some(start..start + 5));
    e.ime(Ime {
        text: "",
        preedit: Some(0..0),
        replace: None,
    });
    assert_eq!(e.editor.d.pos, initial);
    assert_eq!(e.editor.d.cell().s, "甲👩‍💻旧词乙");
    e.ime(Ime {
        text: "zhong",
        preedit: Some(5..5),
        replace: Some(start..start + 1),
    });
    e.ime(Ime {
        text: "中文",
        preedit: None,
        replace: Some(start..start + 6),
    });
    assert_eq!(e.editor.d.cell().s, "甲👩‍💻中文乙");
    e.editor.d.history(false);
    assert_eq!(e.editor.d.cell().s, "甲👩‍💻旧词乙");
}
#[test]
fn chinese_composition_reverse_selection_keeps_anchor_until_commit() {
    use crate::model::Pos;
    let mut e = Editor::with_doc(sample(&["头文字", "中间", "段尾"]));
    let a = Pos {
        u: 1,
        anchor: 1,
        ..Default::default()
    };
    let b = Pos { b: 2, ..a };
    e.editor.d.select(b, a);
    let old = e.editor.d.selected();
    e.ime(Ime {
        text: "zh",
        preedit: Some(2..2),
        replace: None,
    });
    assert_eq!(e.text_state().unwrap().value, "头zh");
    assert_eq!(e.editor.d.selected(), old);
    e.ime(Ime {
        text: "",
        preedit: Some(0..0),
        replace: None,
    });
    assert_eq!(e.editor.d.anchor(), b);
    e.ime(Ime {
        text: "zhong",
        preedit: Some(5..5),
        replace: None,
    });
    e.ime(Ime {
        text: "中",
        preedit: None,
        replace: None,
    });
    assert_eq!(e.editor.d.cell().s, "头中尾");
    e.editor.d.history(false);
    assert_eq!(e.editor.d.selected(), old);
    assert_eq!(e.editor.d.anchor(), b);
}
#[test]
fn selection_replacement_handles_graphemes_and_zero_length_ime() {
    let mut e = Editor::with_doc(sample(&["甲📝e\u{301}乙"]));
    e.editor.d.pos.u = 3;
    e.editor.d.pos.anchor = 1;
    e.ime(Ime {
        text: "pin",
        preedit: Some(3..3),
        replace: None,
    });
    assert_eq!(e.text_state().unwrap().value, "甲pine\u{301}乙");
    e.ime(Ime {
        text: "",
        preedit: None,
        replace: None,
    });
    assert_eq!(e.editor.d.selected(), "📝");
    e.ime(Ime {
        text: "字",
        preedit: None,
        replace: Some(1..4),
    });
    assert_eq!(e.editor.d.cell().s, "甲字乙");
}
#[test]
fn nested_promotion_preserves_siblings_and_subtree() {
    let mut d = forest();
    d.pos.c = 1;
    d.indent(true);
    let rows = &d.blocks[0].cells;
    assert_eq!(
        rows.iter().map(|c| (&*c.s, c.depth)).collect::<Vec<_>>(),
        [("甲", 0), ("丁", 1), ("乙", 0), ("丙", 1), ("戊", 0)]
    );
    assert_eq!(d.pos.c, 2);
    d.history(false);
    assert_eq!(d.pos.c, 1);
}
#[test]
fn move_subtree_between_lists_and_reverse() {
    use crate::model::{Kind, Pos};
    let mut d = forest();
    let mut other = d.blocks[0].clone();
    other.kind = Kind::Tasks;
    other.cells.truncate(1);
    other.cells[0].checked = true;
    d.edit(
        1,
        0,
        vec![other],
        Pos {
            c: 1,
            ..Default::default()
        },
    );
    d.transfer_item(1, 1, 1);
    assert_eq!(d.blocks[0].cells.len(), 3);
    assert_eq!(d.blocks[1].cells[1].role, Some(Kind::Numbers));
    assert_eq!(d.blocks[1].cells[2].depth, 2);
    assert!(d.blocks[1].cells[0].checked);
    d.history(false);
    assert_eq!(d.blocks[0].cells.len(), 5);
    assert_eq!(d.blocks[1].cells.len(), 1);
    d.pos.c = 0;
    d.transfer_item(1, 0, 8);
    assert_eq!(d.blocks[0].cells.len(), 5);
}
#[test]
fn cross_block_enter_and_shift_enter_are_distinct() {
    use crate::model::Pos;
    let mut d = sample(&["AB", "中间", "CD"]);
    let a = Pos {
        u: 1,
        anchor: 1,
        ..Default::default()
    };
    let b = Pos { b: 2, ..a };
    d.select(a, b);
    d.enter();
    assert_eq!(d.blocks.len(), 2);
    assert_eq!(d.blocks[0].cells[0].s, "A");
    assert_eq!(d.cell().s, "D");
    d.history(false);
    assert_eq!(d.selected(), "B\n中间\nC");
    d.replace("\n");
    assert_eq!(d.blocks.len(), 1);
    assert_eq!(d.cell().s, "A\nD");
}

#[test]
fn gap_drag_uses_nearest_visible_edge_and_scroll_delta() {
    let mut flow = edit::TextFlow::default();
    for (block, y) in [(0, 200.), (1, 240.)] {
        flow.lines.push(edit::Line {
            block,
            cell: 0,
            area: Rect::new(100., y, 400., 24.),
            line: 24.,
        });
    }
    assert_eq!(flow.drag_hit(Point { x: 200., y: 227. }, 0.).x, 499.5);
    assert_eq!(flow.drag_hit(Point { x: 200., y: 238. }, 0.).x, 100.);
    assert_eq!(flow.drag_hit(Point { x: 200., y: 228. }, 10.).x, 100.);
    assert_eq!(flow.drag_hit(Point { x: 130., y: 540. }, 0.).x, 499.5);
}
#[test]
fn long_ordered_list_geometry_and_end_key() {
    let mut list = forest().blocks[0].clone();
    list.cells.resize(1000, Cell::default());
    let mut e = Editor::with_doc(Doc::from_blocks(Blocks::owned(vec![list])));
    e.editor.gutter = SIDE;
    e.editor.local_key(
        Key::Down,
        Modifiers {
            command: true,
            ..Default::default()
        },
    );
    assert_eq!(e.editor.d.pos.c, 999);
    let b = &e.editor.d.blocks[0];
    assert!(b.marker_width(999) >= 50.);
    let mut cache = None;
    crate::model::ListRows::ensure(&mut cache, 0, b, 716.);
    let rows = cache.unwrap();
    assert_eq!(rows.heights.at(30. * 480.), 480);
    assert_eq!(rows.numbers[999], 997);
}

#[test]
fn witchcat_gallery_choice_roundtrips_and_can_be_removed() {
    let dir = Temp::new();
    let mut app = dir.open();
    let tap = |app: &mut Workspace, x, y| {
        pointer(app, Pointer::Down, x, y);
        pointer(app, Pointer::Up, x, y);
    };
    let original = app.editor.editor.d.inset;
    tap(&mut app, 490., 84.);
    assert!(app.choosing());
    tap(&mut app, 440., 365.);
    assert_eq!(app.tree.page(1).cover, "scene-6");
    assert!(app.editor.editor.d.inset > original);
    assert!(app.flush());
    drop(app);
    let mut app = dir.open();
    assert_eq!(app.tree.page(1).cover, "scene-6");
    assert_eq!(app.editor.editor.d.inset, app.tree.page(1).inset());
    tap(&mut app, 490., 236.);
    assert!(app.choosing());
    tap(&mut app, 706., 268.);
    assert!(app.tree.page(1).cover.is_empty());
    assert_eq!(app.editor.editor.d.inset, original);
}

#[test]
fn settings_reopen_and_default_cover_only_affects_new_pages() {
    let dir = Temp::new();
    let mut app = dir.open();
    let tap = |app: &mut Workspace, x, y| {
        pointer(app, Pointer::Down, x, y);
        pointer(app, Pointer::Up, x, y);
    };
    tap(&mut app, 186., 752.);
    assert!(app.settings.is_some());
    let count = app.tree.pages.len();
    key(&mut app, Key::Other(45), false, true);
    assert_eq!(app.tree.pages.len(), count);
    tap(&mut app, 643., 293.);
    tap(&mut app, 294., 301.);
    tap(&mut app, 737., 311.);
    tap(&mut app, 671., 428.);
    tap(&mut app, 290., 348.);
    tap(&mut app, 849., 303.);
    tap(&mut app, 493., 391.);
    tap(&mut app, 886., 578.);
    assert!(app.settings.is_none());
    assert_eq!(app.prefs.body(), (18., 28.));
    assert_eq!(app.prefs.max_width(), 580.);
    assert_eq!(app.prefs.color, 2);
    assert_eq!(app.prefs.default_cover(), "scene-6");
    assert!(app.tree.page(1).cover.is_empty());
    let prefs = app.prefs;
    drop(app);
    let mut app = dir.open();
    assert_eq!(app.prefs, prefs);
    assert!(app.collapsed);
    assert_eq!(app.editor.editor.prefs, prefs);
    app.add(0, None);
    assert_eq!(app.tree.page(app.tree.active).cover, "scene-6");
    app.end_title(false);
    app.add(0, Some(1));
    assert!(app.tree.page(app.tree.active).cover.is_empty());
    app.end_title(false);
    app.open_settings();
    tap(&mut app, 290., 576.);
    key(&mut app, Key::Escape, false, false);
    assert_eq!(app.prefs, settings::Preferences::default());
    assert!(app.settings.is_none());
    drop(app);
    assert_eq!(dir.open().prefs, settings::Preferences::default());
}

#[cfg(feature = "markdown")]
#[test]
fn markdown_import_edit_backup_move_reopen() {
    use super::storage::MdReply;
    let dir = Temp::new();
    let src = dir.0.join("日记.md");
    let original = "# 一\n\n正文\n\n> 引用\n";
    fs::write(&src, original).unwrap();
    let mut app = dir.open();
    let MdReply::Imported(tree, snap, raw) = app
        .db
        .md_job(app.tree.clone(), src.clone(), false)
        .recv()
        .unwrap()
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(raw, 0);
    let id = tree.pages.last().unwrap().id;
    app.tree = tree;
    app.install(id, snap.blocks().unwrap(), false);
    let uid = app.editor.editor.d.blocks[1].uid;
    app.editor.editor.d.jump(1);
    type_in(&mut app, "🌿");
    assert!(app.flush());
    let backup = app.db.backup().unwrap();
    fs::write(&src, "来自外部").unwrap();
    app.add(0, Some(id));
    let copy = app.tree.active;
    app.end_title(false);
    assert!(app.flush());
    drop(app);
    let mut app = dir.open();
    let mut b = app.db.sync(Some(copy)).unwrap().unwrap();
    assert_eq!(b.find_link(uid), Some(1));
    b.relocate(1, 0, 1);
    app.db.queue(None, Some((copy, b.snapshot(usize::MAX))));
    let b = app.db.sync(Some(copy)).unwrap().unwrap();
    assert_eq!(b.find_link(uid), Some(0));
    assert_eq!(b[0].cells[0].s, "🌿正文");
    let (tree, restored) = app.db.recover(backup).unwrap();
    assert_eq!(tree.active, id);
    assert_eq!(restored.len(), 3);
    let out = dir.0.join("copy.md");
    crate::markdown::export_copy(&restored, &out).unwrap();
    assert_eq!(
        fs::read_to_string(out).unwrap(),
        original.replace("正文", "🌿正文")
    );
    assert_eq!(fs::read_to_string(src).unwrap(), "来自外部");
}

// Produce an isolated, fully materialized control from the exact same decoder.
// No database from a live workspace is read or modified.
#[cfg(feature = "markdown")]
#[test]
#[ignore = "run after markdown/fixtures.py, for markdown/bench.py --control"]
fn markdown_materialized_controls() {
    use std::io::Write;
    let stage = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/wn-md");
    for n in [10_000, 50_000] {
        let input = stage.join(format!("samples/{n} 块 · 城市手记.md"));
        let base = crate::markdown::Base::open(&input, 1).unwrap();
        assert_eq!(base.len(), n);
        assert_eq!(base.opaque_count(), 0);
        let mut output = tempfile::NamedTempFile::new_in(&stage).unwrap();
        {
            let mut stream = std::io::BufWriter::new(&mut output);
            for i in 0..n {
                serde_json::to_writer(&mut stream, &base.decode(i)).unwrap();
                stream.write_all(b"\n").unwrap();
            }
            stream.flush().unwrap();
        }
        output
            .persist(stage.join(format!("control-{n}.jsonl")))
            .unwrap();
    }
}

#[cfg(feature = "mdsync")]
#[path = "sync_tests.rs"]
mod synced;

fn frame_requested(workspace: &mut Workspace) -> bool {
    workspace.wants_frame()
}

#[test]
fn rail_reverses_from_current_frame_and_releases_clock() {
    let dir = Temp::new();
    let mut app = dir.open();
    let tap = |a: &mut Workspace, x, y| {
        pointer(a, Pointer::Down, x, y);
        pointer(a, Pointer::Up, x, y);
    };
    tap(&mut app, 267., 24.);
    assert!(app.collapsed && frame_requested(&mut app));
    (&mut app).advance(Duration::from_millis(56), false);
    let midway = app.gutter();
    assert!(midway > 1. && midway < SIDE);
    assert_eq!(midway, app.editor.editor.gutter);
    tap(&mut app, midway + 23., 24.);
    assert!(!app.collapsed);
    assert_eq!(midway, app.gutter());
    (&mut app).advance(Duration::from_millis(300), false);
    assert_eq!(app.gutter(), SIDE);
    assert!(!frame_requested(&mut app));
    tap(&mut app, 267., 24.);
    (&mut app).advance(Duration::from_millis(1), true);
    assert_eq!(app.gutter(), 1.);
    assert!(!frame_requested(&mut app));
}
#[test]
fn motion_toggle_persists_and_editing_is_not_animated() {
    let dir = Temp::new();
    let mut a = dir.open();
    let tap = |a: &mut Workspace, x, y| {
        pointer(a, Pointer::Down, x, y);
        pointer(a, Pointer::Up, x, y);
    };
    tap(&mut a, 186., 751.);
    assert!(a.motion.running());
    (&mut a).advance(Duration::from_millis(48), false);
    assert!(a.motion.rise() > 0. && a.motion.rise() < 10.);
    tap(&mut a, 725., 495.);
    assert!(a.prefs.reduce_motion);
    assert_eq!(a.motion.rise(), 0.);
    assert!(!frame_requested(&mut a));
    key(&mut a, Key::Escape, false, false);
    tap(&mut a, 267., 24.);
    assert_eq!(a.gutter(), 1.);
    drop(a);
    let mut b = dir.open();
    assert!(b.prefs.reduce_motion);
    b.activate(2);
    type_in(&mut b, "输入🌿");
    assert!(!frame_requested(&mut b));
    assert_eq!(b.editor.editor.d.cell().s, "输入🌿");
}
#[test]
fn transient_hover_does_not_accumulate_or_resave_notes() {
    let dir = Temp::new();
    let mut a = dir.open();
    for _ in 0..50 {
        for (x, y) in [
            (120., 80.),
            (205., 28.),
            (86., 158.),
            (88., 195.),
            (180., 746.),
        ] {
            pointer(&mut a, Pointer::Move, x, y);
            (&mut a).advance(Duration::from_millis(9), false);
        }
    }
    assert!(a.motion.running());
    (&mut a).advance(Duration::from_millis(220), false);
    assert!(!frame_requested(&mut a));
    assert!(!a.db.pending());
}

#[cfg(feature = "mdsync")]
#[test]
fn update_settings_are_opt_in_and_persist() {
    let dir = Temp::new();
    let mut a = dir.open();
    assert!(!a.prefs.auto_updates);
    a.open_settings();
    pointer(&mut a, Pointer::Down, 300., 477.);
    pointer(&mut a, Pointer::Up, 300., 477.);
    assert_eq!(a.settings.as_ref().unwrap().tab, 5);
    pointer(&mut a, Pointer::Down, 810., 450.);
    pointer(&mut a, Pointer::Up, 810., 450.);
    assert!(a.prefs.auto_updates);
    drop(a);
    assert!(dir.open().prefs.auto_updates);
}
