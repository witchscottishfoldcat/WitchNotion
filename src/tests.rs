use super::{
    chrome,
    demo::{DocumentSurface, editor_config},
    fixture::document,
};
use gpdoc::{DocPos, DocumentSource, EditorView, Selection};
use gpui::{
    EntityInputHandler, Focusable, MouseButton, TestAppContext, VisualTestContext, point, px,
};

fn start(e: &EditorView, i: usize) -> DocPos {
    DocPos(
        e.editor().document().blocks()[..i]
            .iter()
            .map(|b| b.size())
            .sum(),
    )
}
#[test]
fn mixed_document_and_shared_history() {
    let mut app = TestAppContext::single();
    let editor = app.update(|cx| {
        editor_config()
            .open(DocumentSource::Json(&document()), cx)
            .unwrap()
    });
    let win = app.add_window(|_, _| DocumentSurface(editor.clone()));
    let cx = VisualTestContext::from_window(*win, &app).into_mut();
    cx.run_until_parked();
    for i in [0, 4999, 9999, 0] {
        cx.update(|w, c| chrome::jump(&editor, i + 1, w, c));
        cx.run_until_parked();
        cx.update(|w, c| {
            editor.update(c, |e, c| {
                assert_eq!(e.editor().document().blocks().len(), 10000);
                let origin = start(e, i);
                let (first, num, _) = e.viewport_info();
                assert!(num > 0 && num < 150, "{first} {num}");
                assert!(
                    e.child_bounds(origin, w).is_some(),
                    "missing {i}, first {first}"
                );
                let previous = e.editor().document().blocks()[i].text_content();
                if i == 0 && previous.starts_with("中文") {
                    return;
                }
                e.replace_and_mark_text_in_range(None, "zhong", Some(5..5), w, c);
                assert!(e.is_composing());
                e.replace_text_in_range(None, "中文", w, c);
                assert_eq!(
                    e.editor().document().blocks()[i].text_content(),
                    format!("中文{previous}")
                );
            })
        });
        cx.run_until_parked();
    }
    cx.update(|w, c| {
        editor.update(c, |e, c| {
            assert!(
                e.editor().document().blocks()[0]
                    .text_content()
                    .starts_with("中文")
            );
            e.apply_history(false, w, c);
            assert!(
                !e.editor().document().blocks()[9999]
                    .text_content()
                    .starts_with("中文")
            );
            e.apply_history(true, w, c);
            assert!(
                e.editor().document().blocks()[9999]
                    .text_content()
                    .starts_with("中文")
            );
            let a = DocPos(start(e, 62).0 + 1);
            let b = DocPos(start(e, 64).0 + 2);
            e.select_document(Selection::Text { anchor: a, head: b }, w, c)
                .unwrap();
            e.run(gpdoc_plugin_bold::Toggle, w, c).unwrap();
            assert!(e.editor().mark_active("bold").unwrap());
        })
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("secondary-c");
    cx.update(|_, c| {
        assert!(
            c.read_from_clipboard()
                .unwrap()
                .text()
                .unwrap()
                .contains('\n')
        )
    });
}

#[test]
fn slash_command_and_table() {
    let mut app = TestAppContext::single();
    let editor = app.update(|c| editor_config().open(DocumentSource::Empty, c).unwrap());
    let win = app.add_window(|_, _| DocumentSurface(editor.clone()));
    let cx = VisualTestContext::from_window(*win, &app).into_mut();
    cx.update(|w, c| w.focus(&editor.read(c).focus_handle(c), c));
    cx.simulate_input("/table");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.update(|_, c| {
        assert_eq!(
            editor.read(c).editor().document().blocks()[0].kind(),
            "table"
        )
    });
}

#[test]
fn reorder_with_handle() {
    let mut app = TestAppContext::single();
    let nodes = (0..150)
        .map(|i| gpdoc::Node::textblock("paragraph", format!("item {i}")))
        .collect();
    let editor = app.update(|c| {
        editor_config()
            .open(DocumentSource::Blocks(nodes), c)
            .unwrap()
    });
    let win = app.add_window(|_, _| DocumentSurface(editor.clone()));
    let cx = VisualTestContext::from_window(*win, &app).into_mut();
    cx.run_until_parked();
    let [a, b] = [0, 2].map(|i| {
        cx.update(|w, c| editor.update(c, |e, _| e.child_bounds(start(e, i), w).unwrap()))
    });
    cx.simulate_mouse_move(
        point(a.left() + px(1.), a.top() + px(2.)),
        None,
        Default::default(),
    );
    cx.run_until_parked();
    let grip = point(a.left() + px(10.), a.top() + px(12.));
    let end = point(b.right() - px(4.), b.bottom() - px(1.));
    cx.simulate_mouse_move(grip, None, Default::default());
    cx.simulate_mouse_down(grip, MouseButton::Left, Default::default());
    cx.simulate_mouse_move(
        point(grip.x + px(8.), grip.y),
        MouseButton::Left,
        Default::default(),
    );
    cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
    cx.run_until_parked();
    cx.update(|_, c| {
        assert_eq!(
            editor.read(c).editor().document().blocks()[2].text_content(),
            "item 0"
        )
    });
}

#[test]
fn scroll_recycles_blocks_and_preserves_selection() {
    let mut app = TestAppContext::single();
    let editor = app.update(|cx| {
        editor_config()
            .open(DocumentSource::Json(&document()), cx)
            .unwrap()
    });
    let win = app.add_window(|_, _| DocumentSurface(editor.clone()));
    let cx = VisualTestContext::from_window(*win, &app).into_mut();
    cx.run_until_parked();
    cx.update(|w, c| chrome::jump(&editor, 1, w, c));
    for distance in [
        -280., -360., -460., -590., -600., -480., -520., -590., -560., -780., -1200., -1300.,
        -1070., -600., -640., -500.,
    ] {
        cx.simulate_event(gpui::ScrollEvent {
            position: point(px(350.), px(180.)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(distance))),
            modifiers: Default::default(),
            touch_phase: gpui::TouchPhase::Moved,
            source: gpui::ScrollSource::Pointer,
        });
        cx.run_until_parked();
        cx.update(|w, c| {
            editor.update(c, |e, _| {
                let (at, count, _) = e.viewport_info();
                assert!(count < 140);
                assert!(e.child_bounds(start(e, at), w).is_some());
            })
        });
    }
    cx.update(|w, c| {
        editor.update(c, |e, c| {
            let (at, _, _) = e.viewport_info();
            assert!(at > 64, "scroll stopped at {at}");
            assert!(e.child_bounds(DocPos(0), w).is_none());
            let head = DocPos(start(e, 9999).0 + 5);
            e.select_document(
                Selection::Text {
                    anchor: DocPos(1),
                    head,
                },
                w,
                c,
            )
            .unwrap();
        })
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("secondary-c");
    cx.update(|_, c| {
        let s = c.read_from_clipboard().unwrap().text().unwrap();
        assert!(s.contains("写作体验研究计划") && s.contains("文档中点"));
    });
}

#[test]
fn image_and_unicode_roundtrip() {
    let mut app = TestAppContext::single();
    let editor = app.update(|cx| {
        editor_config()
            .open(DocumentSource::Json(&document()), cx)
            .unwrap()
    });
    let win = app.add_window(|_, _| DocumentSurface(editor.clone()));
    let cx = VisualTestContext::from_window(*win, &app).into_mut();
    cx.run_until_parked();
    cx.update(|w, c| {
        editor.update(c, |e, c| {
            let original = e.editor().document().clone();
            for i in [0, 4999, 9999] {
                let pos = DocPos(start(e, i).0 + 1);
                e.select_document(Selection::caret(pos), w, c).unwrap();
                e.replace_text_in_range(None, "长文🪶", w, c);
                assert!(
                    e.editor().document().blocks()[i]
                        .text_content()
                        .starts_with("长文🪶")
                );
            }
            for _ in 0..3 {
                e.apply_history(false, w, c);
            }
            assert_eq!(&original, e.editor().document());
            let origin = DocPos(start(e, 4).0 + 1);
            assert!(crate::attachments::insert(
                e,
                include_bytes!("session-plan.png"),
                Some(origin),
                w,
                c
            ));
            assert!(
                e.editor()
                    .document()
                    .blocks()
                    .iter()
                    .any(|b| b.kind() == "image"
                        && b.attrs["src"].as_str().unwrap().starts_with("pasted-"))
            );
            e.apply_history(false, w, c);
            assert_eq!(&original, e.editor().document());
        })
    });
}
