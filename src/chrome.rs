use gpdoc::{DocPos, EditorView, Selection};
use gpui::{App, Context, Entity, FontWeight, Window, div, prelude::*, px, rgb};
use std::time::Duration;

#[cfg(target_os = "macos")]
pub(crate) fn memory() -> String {
    // macOS rusage_info_v4. ri_phys_footprint / ri_lifetime_max_phys_footprint.
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, data: *mut u64) -> i32;
    }
    let mut r = [0u64; 64];
    if unsafe { proc_pid_rusage(std::process::id() as i32, 4, r.as_mut_ptr()) } != 0 {
        return String::from("内存 —");
    }
    format!(
        "内存  {:.1} MiB    峰值  {:.1} MiB",
        r[9] as f64 / 1048576.,
        r[30] as f64 / 1048576.
    )
}
#[cfg(not(target_os = "macos"))]
pub(crate) fn memory() -> String {
    String::new()
}

pub struct Shell {
    pub editor: Entity<EditorView>,
    pub surface: Entity<super::demo::DocumentSurface>,
    pub status: Entity<Status>,
}

pub struct Status {
    editor: Entity<EditorView>,
    memory: String,
}

impl Status {
    pub fn new(editor: Entity<EditorView>, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(800))
                    .await;
                if weak
                    .update(cx, |status, cx| {
                        status.memory = memory();
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            editor,
            memory: memory(),
        }
    }
}
impl Render for Status {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = self.editor.read(cx);
        let (at, mounted, time) = editor.viewport_info();
        let count = editor.editor().document().blocks().len();
        let latency = time.map_or_else(
            || "编辑绘制  —".to_owned(),
            |ms| format!("编辑绘制  {ms:.1} ms"),
        );
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(px(35.))
            .px(px(21.))
            .border_t_1()
            .border_color(rgb(0xeaeae6))
            .bg(rgb(0xfafbf9))
            .text_size(px(12.))
            .text_color(rgb(0x626b69))
            .child(format!(
                "约第 {} / {} 块     ·     排版 {} 块",
                (at + 1).min(count),
                count,
                mounted
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(19.))
                    .child(latency)
                    .child(div().text_color(rgb(0x167564)).child(self.memory.clone())),
            )
    }
}

pub fn jump(editor: &Entity<EditorView>, number: usize, window: &mut Window, cx: &mut App) {
    editor.update(cx, |e, cx| {
        if e.is_composing() {
            return;
        }
        let doc = e.editor().document();
        let index = number
            .saturating_sub(1)
            .min(doc.blocks().len().saturating_sub(1));
        if let Some(node) = doc.blocks().get(index) {
            let pos = doc.blocks()[..index]
                .iter()
                .map(|n| n.size())
                .sum::<usize>();
            let sel = if matches!(node.kind(), "heading" | "paragraph" | "codeBlock") {
                Selection::caret(DocPos(pos + 1))
            } else {
                Selection::Node {
                    before: DocPos(pos),
                }
            };
            let _ = e.select_document_in_place(sel, window, cx);
        }
        e.jump_to(index, cx);
        e.focus_in(window, cx);
    });
}

fn button(
    label: &'static str,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(label)
        .flex()
        .items_center()
        .justify_center()
        .h(px(28.))
        .px(px(10.))
        .rounded(px(6.))
        .cursor_pointer()
        .text_color(rgb(0x46534f))
        .hover(|s| s.bg(rgb(0xe8f3ef)).text_color(rgb(0x147964)))
        .on_click(move |_, w, cx| action(w, cx))
        .child(label)
}
fn separator() -> impl IntoElement {
    div().mx(px(6.)).h(px(16.)).w(px(1.)).bg(rgb(0xe1e5e3))
}
impl Render for Shell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let nav = |name, idx| {
            let e = self.editor.clone();
            button(name, move |w, cx| jump(&e, idx, w, cx))
        };
        let history = |name, redo| {
            let e = self.editor.clone();
            button(name, move |w, cx| {
                e.update(cx, |editor, cx| {
                    if !editor.is_composing() {
                        editor.apply_history(redo, w, cx);
                        editor.focus_in(w, cx);
                    }
                })
            })
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0xffffff))
            .text_color(rgb(0x222b29))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .h(px(50.))
                    .px(px(18.))
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(rgb(0xeceeea))
                    .text_size(px(13.))
                    .child(
                        div()
                            .flex()
                            .gap(px(10.))
                            .items_center()
                            .child(
                                div()
                                    .size(px(25.))
                                    .rounded(px(7.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(rgb(0x155f53))
                                    .text_color(rgb(0xffffff))
                                    .font_weight(FontWeight::BOLD)
                                    .child("W"),
                            )
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(15.))
                                    .child("WitchNotion"),
                            )
                            .child(
                                div()
                                    .text_color(rgb(0x838b87))
                                    .child("体验文档 · 关闭后不保存"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(history("撤销", false))
                            .child(history("重做", true))
                            .child(separator())
                            .child(nav("开头", 1))
                            .child(nav("1,000", 1000))
                            .child(nav("5,000", 5000))
                            .child(nav("末尾", usize::MAX)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.surface.clone()),
            )
            .child(self.status.clone())
    }
}
