use gpdoc::ViewPlugin;
use gpui::{FontWeight, div, prelude::*, px, rgb};

pub const MONOSPACE: &str = if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "monospace"
};

pub fn block_spacing() -> ViewPlugin {
    ViewPlugin::named("blockSpacing").wrap_blocks(|slot, body, _, _| {
        let kind = slot.node.kind.as_str();
        let (top, bottom) = match kind {
            "heading" => (16.5, 3.),
            "paragraph" => (13.5, 3.),
            "blockquote" => (14., 16.),
            "bulletList" | "orderedList" => (7.5, 16.),
            "taskList" => (10.5, 16.5),
            "table" => (22., 3.),
            "horizontalRule" => (2., 3.),
            _ => (10., 3.),
        };
        let block = div()
            .pb(px(bottom))
            .when(slot.before.0 != 0, |el| el.pt(px(top)));
        match kind {
            "horizontalRule" => block.opacity(0.26).child(body),
            "orderedList" | "bulletList" => block.ml(-px(2.)).child(body),
            "table" => block.pl(px(6.)).child(body),
            "image" => {
                let width = slot.node.attrs.get("width").and_then(|v| v.as_u64());
                block.child(
                    div()
                        .mx_auto()
                        .w_full()
                        .when_some(width, |el, w| el.max_w(px(w as f32)))
                        .child(body),
                )
            }
            _ => block.child(body),
        }
    })
}

pub fn columns() -> ViewPlugin {
    gpdoc_plugin_columns::column_layout(|track, _, _| {
        track.divider(div().border_r_1().border_color(rgb(0xd4d4d4)))
    })
}

pub fn heading() -> ViewPlugin {
    gpdoc_plugin_heading::heading_block(|block, _, _| {
        let level = block
            .node
            .attrs
            .get("level")
            .and_then(|value| value.as_u64());
        let size = match level {
            Some(1) => 30.,
            Some(2) => 24.,
            _ => 20.,
        };
        div()
            .text_size(px(size))
            .line_height(px(size * 1.25))
            .font_weight(FontWeight::SEMIBOLD)
            .child(block.content)
    })
}

pub fn quote() -> ViewPlugin {
    gpdoc_plugin_blockquote::quote_block(|block, _, _| {
        div()
            .pl(px(22.))
            .pr(px(24.))
            .border_l(px(3.))
            .border_color(rgb(0x406259))
            .child(block.content)
    })
}

pub fn code() -> ViewPlugin {
    gpdoc_plugin_code_block::code_block_body(|block, _, _| {
        div()
            .px(px(24.))
            .py(px(36.))
            .rounded(px(8.))
            .bg(rgb(0xf5f7f6))
            .text_size(px(14.))
            .line_height(px(20.))
            .font_family(MONOSPACE)
            .child(block.content)
    })
    .node_format("codeBlock", |_, style| {
        style.syntax_palette = Some(gpdoc::SyntaxPalette::Light)
    })
}

pub fn list_item() -> ViewPlugin {
    gpdoc_plugin_list_item::list_item_body(|row, _, _| {
        div()
            .flex()
            .items_start()
            .child(
                div()
                    .min_w(px(32.))
                    .flex_none()
                    .pl(px(9.))
                    .child(row.marker),
            )
            .child(div().flex_1().min_w_0().child(row.content))
            .pt(px(6.))
    })
}

pub fn tasks() -> ViewPlugin {
    gpdoc_plugin_task_list::task_rows(|task, _, _| {
        let indicator = div()
            .size(px(16.))
            .rounded(px(2.))
            .border_2()
            .border_color(rgb(0x406259))
            .when(task.checked, |el| {
                el.flex()
                    .items_center()
                    .justify_center()
                    .bg(rgb(0x18796b))
                    .border_color(rgb(0x18796b))
                    .text_color(rgb(0xffffff))
                    .text_size(px(13.))
                    .line_height(px(14.))
                    .font_weight(FontWeight::BOLD)
                    .child("✓")
            });
        let checkbox = task
            .checkbox
            .flex_none()
            .w(px(24.))
            .h(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(3.))
            .hover(|el| el.bg(rgb(0xf1f1ef)))
            .child(indicator);
        div()
            .flex()
            .items_start()
            .py(px(3.))
            .gap(px(6.))
            .child(checkbox)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(task.checked, |el| {
                        el.text_color(rgb(0x787774)).line_through()
                    })
                    .child(task.content),
            )
    })
}

pub fn table_cell(
    mut cell: gpdoc_plugin_table::TableCell,
    _: &mut gpui::Window,
    _: &mut gpui::App,
) -> gpdoc_plugin_table::TableCell {
    let background = div()
        .border_1()
        .border_color(rgb(0xe0e6e2))
        .when(cell.is_header(), |el| el.bg(rgb(0xf2f6f4)));
    cell = cell.layer(background);
    if cell.selected {
        cell = cell.layer(div().bg(gpui::rgba(0x337ea933)));
    }
    let header = cell.is_header();
    cell.content(
        div()
            .pl(px(10.))
            .pr(px(8.))
            .py(px(6.))
            .text_size(px(14.))
            .line_height(px(23.))
            .when(header, |el| el.font_weight(FontWeight::SEMIBOLD)),
    )
}

pub fn details() -> ViewPlugin {
    gpdoc_plugin_details::disclosure(|header, _, _| {
        div()
            .flex()
            .items_start()
            .gap(px(8.))
            .child(
                header
                    .trigger
                    .flex_none()
                    .w(px(24.))
                    .text_center()
                    .text_size(px(12.))
                    .child(if header.open { "▾" } else { "▸" }),
            )
            .child(div().flex_1().min_w_0().child(header.content))
    })
    .wrap_node("detailsContent", |_, content, _, _| {
        div().pl(px(32.)).child(content)
    })
}
