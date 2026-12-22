#[path = "block_views.rs"]
pub(crate) mod block_views;
#[path = "completion.rs"]
mod completion;
#[path = "completion_views.rs"]
pub(crate) mod completion_views;

#[path = "format_menu.rs"]
pub(crate) mod format_menu;
#[path = "menu_icons.rs"]
mod menu_icons;

pub(crate) struct DocumentSurface(pub(crate) gpui::Entity<gpdoc::EditorView>);

impl gpui::Render for DocumentSurface {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::{div, prelude::*, px, rgb};
        gpdoc::EditorSurface::new(&self.0)
            .size_full()
            .font_family(if cfg!(target_os = "macos") {
                ".SystemUIFont"
            } else {
                "Segoe UI"
            })
            .bg(rgb(0xffffff))
            .text_color(rgb(0x2c2c2c))
            .text_size(px(16.))
            .line_height(px(24.))
            .layout(|document| {
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    // The block handle occupies the other 20 px of the left margin.
                    .pl(px(4.))
                    .pr(px(24.))
                    .pt(px(34.))
                    .pb(px(96.))
                    .child(document.max_w(px(736.)))
            })
    }
}

pub(crate) struct DemoAssets;

impl gpui::AssetSource for DemoAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        if let Some(bytes) = crate::attachments::load(path) {
            return Ok(Some(bytes.into()));
        }
        let bytes = match path {
            "session-plan.png" => Some(include_bytes!("session-plan.png").as_slice()),
            id => menu_icons::ICONS
                .iter()
                .find(|(key, _)| *key == id)
                .map(|(_, icon)| icon.svg_bytes()),
        };
        Ok(bytes.map(std::borrow::Cow::Borrowed))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<gpui::SharedString>> {
        Ok(if path.is_empty() {
            std::iter::once("session-plan.png")
                .chain(menu_icons::ICONS.iter().map(|(key, _)| *key))
                .map(Into::into)
                .collect()
        } else {
            vec![]
        })
    }
}

pub(crate) fn editor_config() -> gpdoc::EditorConfig {
    use gpdoc::PluginViewExt;
    use gpdoc_plugin_mention::mention;
    use gpdoc_plugin_placeholder::placeholder;
    use gpdoc_plugin_slash_command::slash_commands;

    gpdoc::EditorConfig::builder()
        .plugin(gpdoc_plugin_paragraph::paragraph())
        .plugin(gpdoc_plugin_bold::bold())
        .plugin(gpdoc_plugin_italic::italic())
        .plugin(gpdoc_plugin_underline::underline())
        .plugin(gpdoc_plugin_strike::strike())
        .plugin(gpdoc_plugin_hard_break::hard_break())
        .plugin(gpdoc_plugin_bullet_list::bullet_list())
        .plugin(gpdoc_plugin_ordered_list::ordered_list())
        .plugin(gpdoc_plugin_list_keymap::list_keymap())
        .plugin(gpdoc_plugin_horizontal_rule::horizontal_rule())
        .plugin(gpdoc_plugin_subscript::subscript())
        .plugin(gpdoc_plugin_superscript::superscript())
        .plugin(gpdoc_plugin_task_list::task_list())
        .plugin(gpdoc_plugin_image::image())
        .plugin(gpdoc_plugin_file_handler::file_handler(
            crate::attachments::receive,
        ))
        .plugin(gpdoc_plugin_mathematics::mathematics().with_view(|| {
            gpdoc_plugin_mathematics::formula_content().node_format("blockMath", |_, format| {
                format.alignment = gpdoc_core::TextAlignment::Center;
            })
        }))
        .plugin(gpdoc_plugin_inline_code::inline_code().with_view(|| {
            gpdoc::ViewPlugin::named("inlineCode").mark_format("code", |_, style| {
                style.font_family = Some(block_views::MONOSPACE.into());
                style.font_size = Some(gpdoc_core::TextLength::Em(0.875));
                style.color = Some([199, 63, 58, 255]);
                style.background = Some([245, 244, 242, 255]);
            })
        }))
        .plugin(gpdoc_plugin_task_list::task_item().with_view(block_views::tasks))
        .plugin(
            gpdoc_plugin_details::details_with_persistence(true).with_view(block_views::details),
        )
        .plugin(gpdoc_plugin_columns::columns().with_view(block_views::columns))
        .plugin(gpdoc_plugin_table::table().with_view(|| {
            gpdoc_plugin_table::table_grid(
                block_views::table_cell,
                gpdoc_plugin_table::default_resize_guide,
            )
        }))
        .plugin(gpdoc_plugin_link::link(Default::default()).with_view(|| {
            [
                gpdoc_plugin_link::link_format(),
                gpdoc_plugin_link::link_activation(),
            ]
        }))
        .plugin(gpdoc_plugin_heading::heading().with_view(block_views::heading))
        .plugin(gpdoc_plugin_blockquote::blockquote().with_view(block_views::quote))
        .plugin(gpdoc_plugin_code_block::code_block().with_view(block_views::code))
        .plugin(gpdoc_plugin_list_item::list_item().with_view(block_views::list_item))
        .plugin(
            gpdoc_plugin_highlight::highlight()
                .with_view(|| gpdoc_plugin_highlight::highlight_format([250, 243, 227])),
        )
        .plugin(placeholder("写点什么，或输入 / 插入内容块…"))
        .plugin(gpdoc_plugin_box_selection::box_selection())
        .plugin(gpdoc_plugin_node_range::node_range())
        .plugin(gpdoc_plugin_gap_cursor::gap_cursor())
        .plugin(
            gpdoc_plugin_drop_cursor::drop_cursor().with_view(|bounds, window, _| {
                window.paint_quad(gpui::fill(bounds, gpui::rgb(0x2c2c2c)))
            }),
        )
        .plugin(mention().with_view(completion_views::mention_menu))
        .plugin(slash_commands(completion::commands()).with_view(completion_views::slash_menu))
        .plugin(format_menu::format_menu())
        .plugin(block_views::block_spacing())
        .plugin(gpdoc_plugin_drag_handle::drag_handle())
        .build()
        .expect("configure demo editor")
}

pub fn run(app: gpui::Application, setup: impl FnOnce(&mut gpui::App) + 'static) {
    use gpdoc::DocumentSource;
    #[cfg(not(target_family = "wasm"))]
    use gpui::TaskExt;
    use gpui::{
        AppContext, Bounds, Focusable, TitlebarOptions, WindowBounds, WindowOptions, px, size,
    };

    app.with_assets(DemoAssets).run(move |cx| {
        setup(cx);
        let config = editor_config();
        let bounds = Bounds::centered(None, size(px(1040.), px(816.)), cx);
        let editor = config
            .open(DocumentSource::Json(&crate::fixture::document()), cx)
            .expect("open demo document");
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(710.), px(480.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("WitchNotion".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                window.focus(&editor.read(cx).focus_handle(cx), cx);
                window.defer(cx, |_, cx| cx.activate(true));
                #[cfg(feature = "probe")]
                crate::probe::start(editor.clone(), window);
                let surface = cx.new(|_| DocumentSurface(editor.clone()));
                let status = cx.new(|cx| crate::chrome::Status::new(editor.clone(), cx));
                cx.new(|_| crate::chrome::Shell {
                    editor,
                    surface,
                    status,
                })
            },
        );
        #[cfg(target_family = "wasm")]
        window.expect("open editor window");
        #[cfg(not(target_family = "wasm"))]
        window.detach_and_log_err(cx);
    });
}
