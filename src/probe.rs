//! Opt-in native-window verification. Never run in the packaged application.
use gpdoc::{DocPos, EditorView};
use gpui::{App, Entity, EntityInputHandler, Window, px};
use std::time::Instant;
const TARGETS: [usize; 5] = [1, 5000, 10000, 1000, 1];
pub fn start(view: Entity<EditorView>, w: &mut Window) {
    w.on_next_frame(move |w, c| go(view, w, c, 0));
}
fn go(view: Entity<EditorView>, w: &mut Window, c: &mut App, round: usize) {
    if round == TARGETS.len() {
        let d = view.read(c).editor().document();
        assert_eq!(d.blocks().len(), 10000);
        for i in [0, 4999, 9999, 999] {
            assert!(
                d.blocks()[i]
                    .text_content()
                    .starts_with(&"测".repeat(if i == 0 { 60 } else { 30 }))
            );
        }
        println!("OK,{}", crate::chrome::memory());
        c.quit();
        return;
    }
    crate::chrome::jump(&view, TARGETS[round], w, c);
    settle(view, w, round, 6)
}
fn settle(view: Entity<EditorView>, w: &mut Window, round: usize, left: usize) {
    w.on_next_frame(move |w, c| {
        if left > 0 {
            settle(view, w, round, left - 1);
            return;
        }
        let i = TARGETS[round] - 1;
        view.update(c, |e, _| {
            let pos = e.editor().document().blocks()[..i]
                .iter()
                .map(|n| n.size())
                .sum();
            let bounds = e
                .child_bounds(DocPos(pos), w)
                .expect("jump target not in layout");
            println!("JUMP,{},{:?},{:?}", i + 1, e.viewport_info(), bounds);
            assert!(bounds.bottom() > px(49.) && bounds.top() < w.viewport_size().height - px(34.));
            assert!(e.viewport_info().1 < 150);
        });
        step(view, w, c, round, 0)
    });
}
fn step(view: Entity<EditorView>, w: &mut Window, c: &mut App, round: usize, k: usize) {
    let now = Instant::now();
    view.update(c, |v, c| v.replace_text_in_range(None, "测", w, c));
    w.on_next_frame(move |w, c| {
        let ms = now.elapsed().as_secs_f64() * 1000.;
        let i = TARGETS[round] - 1;
        let text = view.read(c).editor().document().blocks()[i].text_content();
        assert!(text.starts_with(&"测".repeat(k + 1 + if round == 4 { 30 } else { 0 })));
        println!("EDIT,{round},{k},{ms:.3}");
        if k < 29 {
            step(view, w, c, round, k + 1)
        } else {
            go(view, w, c, round + 1)
        }
    });
}
