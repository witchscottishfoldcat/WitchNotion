use super::*;
use crate::local::storage::sync::{Choice, Command};
use std::path::Path;
fn start(dir: &Temp) -> Workspace {
    let mut app = dir.open();
    app.activate(2);
    assert!(app.flush());
    dir.inspect()
        .execute("DELETE FROM sync_files WHERE page!=2", [])
        .unwrap();
    app.start_sync(Box::new(|| {}));
    app
}
fn until(a: &mut Workspace, check: impl Fn(&Workspace) -> bool) {
    let now = Instant::now();
    loop {
        a.db.poll();
        a.poll_sync();
        if check(a) {
            return;
        }
        if now.elapsed() > Duration::from_secs(9) {
            panic!(
                "timed out {:?}, issue={}, db={:?}",
                a.sync_ui.report.files, a.sync_ui.report.issue, a.db.error
            )
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
fn note(dir: &Temp) -> PathBuf {
    dir.0.join("Notes/我的第一篇笔记.md")
}
fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_default()
}
fn settle(a: &mut Workspace) {
    assert!(a.flush());
    a.check_sync();
    until(a, |app| {
        !app.sync_ui.waiting
            && !app.sync_ui.report.busy
            && !app.db.pending()
            && app
                .sync_ui
                .report
                .files
                .get(&2)
                .is_some_and(|s| s.error.is_empty())
    });
}
#[test]
fn real_watcher_two_way_undo_and_restart() {
    let dir = Temp::new();
    let mut a = start(&dir);
    let file = note(&dir);
    type_in(&mut a, "河岸🌿");
    until(&mut a, |_| read(&file) == "河岸🌿\n");
    let other = file.with_extension("tmp");
    fs::write(&other, "远山🌿\n").unwrap();
    fs::rename(&other, &file).unwrap();
    until(&mut a, |a| {
        a.editor.editor.d.blocks[0].cells[0].s == "远山🌿"
    });
    settle(&mut a);
    a.editor.editor.d.history(false);
    a.collect();
    until(&mut a, |_| read(&file) == "河岸🌿\n");
    a.editor.editor.d.history(true);
    a.collect();
    until(&mut a, |_| read(&file) == "远山🌿\n");
    drop(a);
    fs::write(&file, "桥头🌿\n").unwrap();
    let mut a = start(&dir);
    until(&mut a, |a| {
        a.editor.editor.d.blocks[0].cells[0].s == "桥头🌿"
    });
    assert!(a.flush());
    drop(a);
    let app = dir.open();
    assert_eq!(app.editor.editor.d.blocks[0].cells[0].s, "桥头🌿");
}

#[test]
fn external_create_rename_delete_recreate_and_no_loop() {
    let dir = Temp::new();
    let mut a = start(&dir);
    settle(&mut a);
    let sub = dir.0.join("Notes/日常");
    fs::create_dir(&sub).unwrap();
    let file = sub.join("新建.md");
    fs::write(&file, "# 计划\r\n\r\n午餐").unwrap();
    until(&mut a, |a| a.tree.pages.iter().any(|p| p.name == "新建"));
    settle(&mut a);
    let id = a.tree.pages.last().unwrap().id;
    let renamed = sub.join("下周.md");
    fs::rename(&file, &renamed).unwrap();
    until(&mut a, |a| a.tree.page(id).name == "下周");
    settle(&mut a);
    assert_eq!(read(&renamed), "# 计划\r\n\r\n午餐");
    let seq = dir
        .inspect()
        .query_row("SELECT revision FROM workspace", [], |r| r.get::<_, i64>(0))
        .unwrap();
    settle(&mut a);
    assert_eq!(
        seq,
        dir.inspect()
            .query_row("SELECT revision FROM workspace", [], |r| r.get::<_, i64>(0))
            .unwrap()
    );
    fs::remove_file(&renamed).unwrap();
    until(&mut a, |a| {
        a.sync_ui.report.files.get(&id).is_some_and(|s| s.missing)
    });
    assert!(!renamed.exists());
    let seen = a.sync_ui.report.files[&id].clone();
    a.send_sync(Command::Resolve(id, seen, Choice::Recreate));
    until(&mut a, |_| read(&renamed) == "# 计划\r\n\r\n午餐");
}
#[test]
fn two_writers_merge_and_same_block_conflict() {
    let dir = Temp::new();
    let mut a = start(&dir);
    let file = note(&dir);
    settle(&mut a);
    fs::write(&file, "第一段\n\n第二段\n").unwrap();
    until(&mut a, |app| app.editor.editor.d.blocks.len() == 2);
    settle(&mut a);
    a.send_sync(Command::Pause(true));
    until(&mut a, |a| a.sync_ui.report.paused);
    a.editor.editor.d.jump(0);
    type_in(&mut a, "本机");
    assert!(a.flush());
    fs::write(&file, "第一段\n\n外部第二段\n").unwrap();
    a.send_sync(Command::Pause(false));
    until(&mut a, |_| read(&file) == "本机第一段\n\n外部第二段\n");
    settle(&mut a);
    assert_eq!(a.editor.editor.d.blocks[1].cells[0].s, "外部第二段");
    a.send_sync(Command::Pause(true));
    until(&mut a, |a| a.sync_ui.report.paused);
    a.editor.editor.d.jump(0);
    type_in(&mut a, "A");
    assert!(a.flush());
    fs::write(&file, "B\n\n外部第二段\n").unwrap();
    a.send_sync(Command::Pause(false));
    until(&mut a, |a| {
        a.sync_ui.report.files.get(&2).is_some_and(|s| s.conflict)
    });
    let original = a.sync_ui.report.files[&2].clone();
    fs::write(&file, "C\n\n外部第二段\n").unwrap();
    a.send_sync(Command::Resolve(2, original, Choice::Local));
    until(&mut a, |a| {
        a.sync_ui
            .report
            .files
            .get(&2)
            .is_some_and(|s| s.conflict && s.remote_line == "C")
    });
    assert!(read(&file).starts_with("C"));
    let state = a.sync_ui.report.files[&2].clone();
    a.send_sync(Command::Resolve(2, state, Choice::Both));
    until(&mut a, |a| {
        a.tree.pages.iter().any(|p| p.name.starts_with("本机副本"))
    });
    assert!(read(&file).starts_with("C"));
    assert!(read(&dir.0.join("Notes/本机副本-我的第一篇笔记.md")).starts_with("A本机"));
}
#[test]
fn ime_postpones_external_replace_and_unsupported_stays_local() {
    let dir = Temp::new();
    let mut a = start(&dir);
    let file = note(&dir);
    type_in(&mut a, "原文");
    settle(&mut a);
    (&mut a).ime(Ime {
        text: "zhong",
        preedit: Some(5..5),
        replace: None,
    });
    fs::write(&file, "外部\n").unwrap();
    a.check_sync();
    until(&mut a, |a| a.sync_ui.report.busy);
    assert!(a.editor.editor.mark.is_some());
    assert_eq!(a.editor.editor.d.blocks[0].cells[0].s, "原文");
    (&mut a).ime(Ime {
        text: "",
        preedit: Some(0..0),
        replace: None,
    });
    until(&mut a, |a| a.editor.editor.d.blocks[0].cells[0].s == "外部");
    settle(&mut a);
    a.editor.editor.d.color_rows(0..1, 0x123456, true);
    a.collect();
    settle(&mut a);
    let raw = read(&file);
    assert!(raw.contains("~~~wn1-") && raw.contains("外部"));
    fs::write(&file, raw.replace("外部", "新🌿外部")).unwrap();
    until(&mut a, |a| a.editor.editor.d.cell().s == "新🌿外部");
    settle(&mut a);
    let runs = &a.editor.editor.d.cell().runs;
    assert_eq!((runs[0].a, runs[0].b), (3, 5));
    fs::write(&file, "外部删除结构").unwrap();
    until(&mut a, |a| {
        a.sync_ui.report.files.get(&2).is_some_and(|s| s.conflict)
    });
    assert_eq!(a.editor.editor.d.cell().s, "新🌿外部");
    assert_eq!(read(&file), "外部删除结构");
}

#[test]
fn image_and_empty_paragraph_publish_before_reference() {
    let dir = Temp::new();
    let mut a = start(&dir);
    let file = note(&dir);
    let bytes = include_bytes!("../../../../src/session-plan.png");
    a.editor.editor.attach_bytes(bytes).unwrap();
    a.collect();
    settle(&mut a);
    let s = read(&file);
    assert!(s.contains("![WitchNotion](assets/wn-"), "{s}");
    let key = s
        .split("](assets/")
        .nth(1)
        .unwrap()
        .split(')')
        .next()
        .unwrap();
    assert_eq!(
        fs::read(dir.0.join("Notes/assets").join(key)).unwrap(),
        bytes
    );
    let dest = dir.0.join("导出副本.md");
    a.db.md_job(a.tree.clone(), dest.clone(), true)
        .recv()
        .unwrap()
        .unwrap();
    assert_eq!(read(&dest), s);
    assert_eq!(fs::read(dir.0.join("assets").join(key)).unwrap(), bytes);
    fs::write(dir.0.join("Notes/assets").join(key), "被替换").unwrap();
    a.editor
        .editor
        .d
        .insert_after(a.editor.editor.d.blocks.len(), 0);
    a.collect();
    assert!(a.flush());
    a.check_sync();
    until(&mut a, |a| {
        a.sync_ui
            .report
            .files
            .get(&2)
            .is_some_and(|s| s.error.contains("图片"))
    });
    assert_eq!(read(&file), s);
}
#[test]
fn reopen_pending_work_and_keep_local_choice() {
    let dir = Temp::new();
    let mut a = start(&dir);
    let file = note(&dir);
    type_in(&mut a, "开始");
    settle(&mut a);
    a.send_sync(Command::Pause(true));
    until(&mut a, |a| a.sync_ui.report.paused);
    type_in(&mut a, "结束");
    assert!(a.flush());
    drop(a);
    let mut a = start(&dir);
    until(&mut a, |a| a.sync_ui.report.paused);
    assert_eq!(read(&file), "开始\n");
    a.send_sync(Command::Pause(false));
    until(&mut a, |_| read(&file) == "开始结束\n");
    fs::write(&file, b"").unwrap();
    until(&mut a, |a| {
        a.sync_ui.report.files.get(&2).is_some_and(|s| s.conflict)
    });
    let state = a.sync_ui.report.files[&2].clone();
    a.send_sync(Command::Resolve(2, state, Choice::Local));
    until(&mut a, |_| read(&file) == "开始结束\n");
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "explicit integration with the installed macOS Vim"]
fn vim_real_file_saves() {
    let dir = Temp::new();
    let file = note(&dir);
    let edit = |line: &str, mode: &str| {
        let status = std::process::Command::new("/usr/bin/vim")
            .current_dir(&dir.0)
            .args([
                "-Nu",
                "NONE",
                "-i",
                "NONE",
                "-n",
                "-es",
                "-c",
                "set encoding=utf-8 nomodeline writebackup nobackup",
                "-c",
            ])
            .arg(format!("set backupcopy={mode}"))
            .arg("-c")
            .arg(format!("call setline(1, '{line}')"))
            .args(["-c", "wq", "--"])
            .arg(&file)
            .status()
            .unwrap();
        assert!(status.success());
    };
    let mut a = start(&dir);
    type_in(&mut a, "春");
    settle(&mut a);
    for (s, mode) in [("春风🌿", "yes"), ("秋月🌿", "no")] {
        edit(s, mode);
        until(&mut a, |a| a.editor.editor.d.blocks[0].cells[0].s == s);
        settle(&mut a);
        assert_eq!(read(&file), format!("{s}\n"));
    }
    a.send_sync(Command::Pause(true));
    until(&mut a, |a| a.sync_ui.report.paused);
    a.editor.editor.d.jump(0);
    type_in(&mut a, "同改");
    assert!(a.flush());
    edit("外部冲突", "yes");
    a.send_sync(Command::Pause(false));
    until(&mut a, |a| {
        a.sync_ui.report.files.get(&2).is_some_and(|s| s.conflict)
    });
    let seen = a.sync_ui.report.files[&2].clone();
    a.send_sync(Command::Resolve(2, seen, Choice::Remote));
    until(&mut a, |a| {
        a.editor.editor.d.blocks[0].cells[0].s == "外部冲突"
    });
    settle(&mut a);
    drop(a);
    edit("离线更改", "no");
    let mut a = start(&dir);
    until(&mut a, |a| {
        a.editor.editor.d.blocks[0].cells[0].s == "离线更改"
    });
    settle(&mut a);
    assert_eq!(read(&file), "离线更改\n");
}

#[test]
fn title_confirm_and_symlink_protection() {
    let dir = Temp::new();
    let mut a = start(&dir);
    type_in(&mut a, "清晨");
    settle(&mut a);
    a.rename(2);
    type_in(&mut a, "中间");
    settle(&mut a);
    assert!(note(&dir).exists());
    assert!(!dir.0.join("Notes/中间.md").exists());
    type_in(&mut a, "标题");
    a.end_title(false);
    settle(&mut a);
    let final_path = dir.0.join("Notes/中间标题.md");
    until(&mut a, |_| read(&final_path) == "清晨\n");
    assert!(!note(&dir).exists());
    #[cfg(unix)]
    {
        let outside = dir.0.join("outside.md");
        fs::write(&outside, "文件夹外").unwrap();
        fs::remove_file(&final_path).unwrap();
        std::os::unix::fs::symlink(&outside, &final_path).unwrap();
        type_in(&mut a, "追加");
        assert!(a.flush());
        a.check_sync();
        until(&mut a, |a| {
            a.sync_ui
                .report
                .files
                .get(&2)
                .is_some_and(|s| !s.error.is_empty())
        });
        assert_eq!(read(&outside), "文件夹外");
        assert!(final_path.is_symlink());
    }
}

#[test]
#[ignore = "requires WN_SYNC_FIXTURES generated by markdown/fixtures.py"]
fn large_external_edits_round_trip() {
    let samples = PathBuf::from(std::env::var_os("WN_SYNC_FIXTURES").unwrap());
    for n in [10000, 50000] {
        let source = samples.join(format!("{n} 块 · 城市手记.md"));
        let raw = fs::read_to_string(&source).unwrap();
        let dir = Temp::new();
        let mut a = start(&dir);
        settle(&mut a);
        let file = note(&dir);
        let tmp = file.with_extension("tmp");
        fs::write(&tmp, &raw).unwrap();
        fs::rename(&tmp, &file).unwrap();
        until(&mut a, |a| a.editor.editor.d.blocks.len() == n);
        settle(&mut a);
        let edited = raw.replacen("第 1 站", "第 1 站🌿", 1);
        fs::write(&tmp, &edited).unwrap();
        let external = Instant::now();
        fs::rename(&tmp, &file).unwrap();
        until(&mut a, |a| {
            a.editor.editor.d.blocks[0].cells[0].s.contains("第 1 站🌿")
        });
        let incoming = external.elapsed();
        settle(&mut a);
        let e = &mut a.editor.editor;
        e.d.jump(n - 1);
        let last = e.d.blocks[n - 1].cells[0].s.to_string();
        let expected = edited.replacen(&last, &format!("本机末段{last}"), 1);
        assert_ne!(expected, edited);
        let local = Instant::now();
        type_in(&mut a, "本机末段");
        until(&mut a, |_| {
            file.metadata()
                .is_ok_and(|m| m.len() == expected.len() as u64)
        });
        let outgoing = local.elapsed();
        settle(&mut a);
        assert_eq!(
            read(&file)
                .as_bytes()
                .iter()
                .zip(expected.as_bytes())
                .position(|(l, r)| l != r),
            None
        );
        assert!(read(&file) == expected);
        println!(
            "blocks={n} external_to_model_ms={} edit_to_file_ms={}",
            incoming.as_millis(),
            outgoing.as_millis()
        );
        drop(a);
        let reopened = dir.open();
        assert_eq!(reopened.editor.editor.d.blocks.len(), n);
        assert!(
            reopened.editor.editor.d.blocks[0].cells[0]
                .s
                .contains("第 1 站🌿")
        );
        assert!(
            reopened.editor.editor.d.blocks[n - 1].cells[0]
                .s
                .starts_with("本机末段")
        );
        assert!(read(&source) == raw);
    }
}

fn rich_blocks() -> Vec<crate::model::Block> {
    use crate::model::{Annotation, Block, Extras, Kind, Run};
    let cell = |s: &str| Cell {
        s: s.to_owned().into(),
        ..Default::default()
    };
    let mut first = Block::plain(cell("日记🌿"));
    first.uid = 385;
    first.cells[0].runs.push(Run {
        a: 0,
        b: 2,
        flags: 8,
        color: 0x114422,
    });
    let mut columns = Block::plain(cell("左侧文字"));
    columns.uid = 386;
    columns.kind = Kind::Columns(2);
    columns.cells.push(Cell {
        content: Some(std::rc::Rc::new(vec![Block::plain(cell("嵌套文字"))])),
        ..Default::default()
    });
    columns.extras = Some(Box::new(Extras {
        widths: vec![0.3, 0.7],
        ..Default::default()
    }));
    let mut table = Block::plain(cell("合并"));
    table.uid = 387;
    table.kind = Kind::Table;
    table.cells.extend([cell(""), cell("链接"), cell("正文")]);
    table.cells[2].annotations.push(Annotation {
        a: 0,
        b: 2,
        target: "witchnotion://2/385".into(),
        mention: true,
    });
    table.extras = Some(Box::new(Extras {
        widths: vec![0.6, 0.4],
        merges: vec![[0, 0, 0, 1]],
        ..Default::default()
    }));
    let mut fold = Block::plain(cell("折叠"));
    fold.kind = Kind::Fold;
    fold.open = true;
    fold.uid = 388;
    let mut math = Block::plain(cell("x^2+y^2"));
    math.uid = 389;
    math.kind = Kind::Math;
    math.level = 1;
    vec![first, columns, table, fold, math]
}
#[test]
fn complex_projection_reopen_and_ambiguous_edit() {
    let dir = Temp::new();
    let mut a = start(&dir);
    let mut native = rich_blocks();
    a.install(2, Blocks::owned(native.clone()), true);
    settle(&mut a);
    let file = note(&dir);
    let contents = read(&file);
    assert_eq!(contents.matches("~~~wn1-").count(), 5);
    assert!(contents.contains("嵌套文字"));
    fs::write(&file, contents.replace("嵌套文字", "嵌套更新🌿")).unwrap();
    until(&mut a, |a| {
        a.editor.editor.d.blocks[1].cells[1]
            .content
            .as_ref()
            .unwrap()[0]
            .cells[0]
            .s
            == "嵌套更新🌿"
    });
    settle(&mut a);
    std::rc::Rc::make_mut(native[1].cells[1].content.as_mut().unwrap())[0].cells[0].s =
        "嵌套更新🌿".into();
    assert_eq!(a.editor.editor.d.blocks.copy(0..5), native);
    assert_eq!(lookup(&mut a, "嵌套更新", Some(2)).len(), 1);
    drop(a);
    let mut a = start(&dir);
    assert_eq!(a.editor.editor.d.blocks.copy(0..5), native);
    assert_eq!(a.editor.editor.d.blocks.find_link(385), Some(0));
    let disk = read(&file).replace("[3] 链接", "[4] 链接");
    fs::write(&file, &disk).unwrap();
    until(&mut a, |a| {
        a.sync_ui.report.files.get(&2).is_some_and(|s| s.conflict)
    });
    assert_eq!(a.editor.editor.d.blocks.copy(0..5), native);
    assert_eq!(read(&file), disk);
}
#[test]
fn portable_snapshot_preserves_unpublished_and_external_versions() {
    let dir = Temp::new();
    let mut a = start(&dir);
    let file = note(&dir);
    a.install(2, Blocks::owned(rich_blocks()), true);
    settle(&mut a);
    a.send_sync(Command::Pause(true));
    until(&mut a, |a| a.sync_ui.report.paused);
    type_in(&mut a, "本机待办");
    assert!(a.flush());
    fs::write(&file, "外部冲突").unwrap();
    fs::write(dir.0.join("preferences.json"), r#"{"color":2}"#).unwrap();
    fs::create_dir_all(dir.0.join("Notes/assets")).unwrap();
    fs::write(dir.0.join("Notes/assets/照片.png"), b"external asset").unwrap();
    let archive = a.db.backup().unwrap();
    let other = Temp::new();
    let mut b = other.open();
    let dest = other.0.join("Backups/new.wnbackup");
    fs::copy(&archive, &dest).unwrap();
    let (_, blocks) = b.db.recover(dest.clone()).unwrap();
    assert!(blocks[0].cells[0].s.starts_with("本机待办"));
    let live = b.db.dir.clone();
    assert_ne!(live, other.0);
    assert_eq!(read(&live.join("Notes/我的第一篇笔记.md")), "外部冲突");
    assert_eq!(read(&live.join("Notes/assets/照片.png")), "external asset");
    assert!(live.join("Notes/.witchnotion/blocks").is_dir());
    assert_eq!(settings::Preferences::load(&b.db).color, 2);
    assert!(other.0.join("workspace.sqlite3").exists());
    drop(b);
    let mut b = other.open();
    assert_eq!(b.db.dir, live);
    b.start_sync(Box::new(|| {}));
    until(&mut b, |b| b.sync_ui.report.paused);
    b.send_sync(Command::Pause(false));
    until(&mut b, |b| {
        b.sync_ui.report.files.get(&2).is_some_and(|s| s.conflict)
    });
    assert_eq!(read(&file), "外部冲突");
    let mut bytes = fs::read(&dest).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(&dest, bytes).unwrap();
    assert!(b.db.recover(dest).is_err());
    assert_eq!(b.db.dir, live);
}

#[test]
fn rebuild_catalog_migrate_copy_and_reject_changed_files() {
    let dir = Temp::new();
    let mut a = start(&dir);
    a.tree.pages.retain(|p| p.id == 2);
    a.tree.edit(2).parent = 0;
    a.tree.edit(2).icon = "🌿".into();
    a.install(2, Blocks::owned(rich_blocks()), true);
    settle(&mut a);
    let raw = read(&note(&dir));
    let catalog = dir.0.join("Notes/.witchnotion/catalog.json");
    assert!(catalog.exists());
    let target = Temp::new();
    let path = target.0.join("rebuilt");
    storage::pack::import("--rebuild-notes", &dir.0.join("Notes"), &path).unwrap();
    let (db, tree, b) = Storage::open(&path).unwrap();
    assert_eq!(tree.page(2).icon, "🌿");
    assert_eq!(b.copy(0..5), rich_blocks());
    assert_eq!(b.find_link(385), Some(0));
    drop(db);
    let path2 = target.0.join("migrated");
    assert!(storage::pack::import("--migrate-workspace", &dir.0, &path2).is_err());
    drop(a);
    dir.inspect()
        .execute_batch("DELETE FROM blocks WHERE page!=2;DELETE FROM docs WHERE page!=2")
        .unwrap();
    storage::pack::import("--migrate-workspace", &dir.0, &path2).unwrap();
    assert!(storage::pack::import("--migrate-workspace", &dir.0, &path2).is_err());
    let (_, _, b2) = Storage::open(&path2).unwrap();
    assert_eq!(b2.copy(0..5), rich_blocks());
    assert_eq!(read(&note(&dir)), raw);
    fs::write(note(&dir), "尚未核对").unwrap();
    assert!(
        storage::pack::import(
            "--rebuild-notes",
            &dir.0.join("Notes"),
            &target.0.join("partial")
        )
        .is_err()
    );
    assert!(!target.0.join("partial").exists());
}
#[test]
fn restore_missing_record_burst_and_untrusted_package() {
    let dir = Temp::new();
    let mut a = start(&dir);
    a.install(2, Blocks::owned(rich_blocks()), true);
    settle(&mut a);
    let file = note(&dir);
    let raw = read(&file);
    let key = raw.lines().next().unwrap().strip_prefix("~~~wn1-").unwrap();
    let record = dir.0.join(format!("Notes/.witchnotion/blocks/{key}.json"));
    let prior = fs::read(&record).unwrap();
    fs::remove_file(&record).unwrap();
    a.check_sync();
    until(&mut a, |_| record.is_file());
    assert_eq!(fs::read(&record).unwrap(), prior);
    for n in 0..100 {
        let temp = file.with_extension("tmp");
        fs::write(&temp, format!("{raw}\n\n外部修改第{n}次\n")).unwrap();
        fs::rename(&temp, &file).unwrap();
    }
    until(&mut a, |a| {
        a.editor.editor.d.blocks.len() == 6
            && a.editor.editor.d.blocks[5].cells[0].s == "外部修改第99次"
    });
    settle(&mut a);
    assert_eq!(a.editor.editor.d.blocks.copy(0..5), rich_blocks());
    let pack = a.db.backup().unwrap();
    let mut data = fs::read(pack).unwrap();
    let size = u64::from_le_bytes(data[8..16].try_into().unwrap()) as usize;
    let h = &mut data[48..48 + size];
    let off = h.windows(6).position(|s| s == b"Notes/").unwrap();
    h[off..off + 6].copy_from_slice(b"../xx/");
    use sha2::Digest;
    let hash = sha2::Sha256::digest(h);
    data[16..48].copy_from_slice(&hash);
    let path = dir.0.join("Backups/invalid.wnbackup");
    fs::write(&path, data).unwrap();
    assert!(a.db.recover(path).is_err());
    assert!(!dir.0.join("CURRENT").exists());
    assert_eq!(a.editor.editor.d.blocks.copy(0..5), rich_blocks());
}
