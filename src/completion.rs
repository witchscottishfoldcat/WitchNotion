use gpdoc_plugin_mention::Mention;
use gpdoc_plugin_slash_command::SlashCommand;

pub fn people(query: &str) -> Vec<Mention> {
    let query = query.to_lowercase();
    ["Ada", "Lin", "Sam"]
        .into_iter()
        .filter(|name| name.to_lowercase().starts_with(&query))
        .map(|name| Mention::new(name.to_lowercase(), name))
        .collect()
}

pub fn commands() -> Vec<SlashCommand> {
    use gpdoc::StoredCommand;
    use gpdoc_plugin_code_block::{self as code_block, Language};
    use gpdoc_plugin_heading::{Level, Set};

    vec![
        SlashCommand {
            id: "paragraph",
            label: "正文",
            aliases: &["text", "paragraph"],
            command: StoredCommand::new(gpdoc_plugin_paragraph::Set),
        },
        SlashCommand {
            id: "heading.h1",
            label: "标题 1",
            aliases: &["heading 1", "h1"],
            command: StoredCommand::new(Set(Level::H1)),
        },
        SlashCommand {
            id: "heading.h2",
            label: "标题 2",
            aliases: &["heading 2", "h2"],
            command: StoredCommand::new(Set(Level::H2)),
        },
        SlashCommand {
            id: "heading.h3",
            label: "标题 3",
            aliases: &["heading 3", "h3"],
            command: StoredCommand::new(Set(Level::H3)),
        },
        SlashCommand {
            id: "task-list",
            label: "待办清单",
            aliases: &["to-do list", "todo", "task"],
            command: StoredCommand::new(gpdoc_plugin_task_list::Toggle),
        },
        SlashCommand {
            id: "bullet-list",
            label: "项目列表",
            aliases: &["bulleted list", "ul"],
            command: StoredCommand::new(gpdoc_plugin_bullet_list::Wrap),
        },
        SlashCommand {
            id: "blockquote",
            label: "引用",
            aliases: &["quote", "blockquote"],
            command: StoredCommand::new(gpdoc_plugin_blockquote::Set),
        },
        SlashCommand {
            id: "code-block",
            label: "代码块",
            aliases: &["code block", "code"],
            command: StoredCommand::new(code_block::Set(Language::Keep)),
        },
        SlashCommand {
            id: "ordered-list",
            label: "有序列表",
            aliases: &["numbered list", "ol"],
            command: StoredCommand::new(gpdoc_plugin_ordered_list::Wrap::default()),
        },
        SlashCommand {
            id: "details",
            label: "折叠列表",
            aliases: &["toggle list", "details"],
            command: StoredCommand::new(gpdoc_plugin_details::Set),
        },
        SlashCommand {
            id: "horizontal-rule",
            label: "分隔线",
            aliases: &["divider", "rule"],
            command: StoredCommand::new(gpdoc_plugin_horizontal_rule::Set),
        },
        SlashCommand {
            id: "columns-2",
            label: "2 栏",
            aliases: &["2 columns", "2col", "columns"],
            command: StoredCommand::new(gpdoc_plugin_columns::Set::Two),
        },
        SlashCommand {
            id: "columns-3",
            label: "3 栏",
            aliases: &["3 columns", "3col", "columns"],
            command: StoredCommand::new(gpdoc_plugin_columns::Set::Three),
        },
        SlashCommand {
            id: "columns-4",
            label: "4 栏",
            aliases: &["4 columns", "4col", "columns"],
            command: StoredCommand::new(gpdoc_plugin_columns::Set::Four),
        },
        SlashCommand {
            id: "columns-5",
            label: "5 栏",
            aliases: &["5 columns", "5col", "columns"],
            command: StoredCommand::new(gpdoc_plugin_columns::Set::Five),
        },
        SlashCommand {
            id: "table",
            label: "表格",
            aliases: &["table", "grid"],
            command: StoredCommand::new(gpdoc_plugin_table::Insert::default()),
        },
        SlashCommand {
            id: "block-math",
            label: "数学公式",
            aliases: &["equation", "math"],
            command: StoredCommand::new(gpdoc_plugin_mathematics::InsertBlock {
                latex: "x = 1".into(),
                pos: None,
            }),
        },
        SlashCommand {
            id: "image",
            label: "图片 · 体验流程示例",
            aliases: &["image", "picture"],
            command: StoredCommand::new(gpdoc_plugin_image::Set {
                src: "session-plan.png".into(),
                alt: Some("Session plan".into()),
                width: std::num::NonZeroU32::new(560),
                height: std::num::NonZeroU32::new(82),
                ..Default::default()
            }),
        },
        SlashCommand {
            id: "heading.h4",
            label: "标题 4",
            aliases: &["heading 4", "h4"],
            command: StoredCommand::new(Set(Level::H4)),
        },
        SlashCommand {
            id: "heading.h5",
            label: "标题 5",
            aliases: &["heading 5", "h5"],
            command: StoredCommand::new(Set(Level::H5)),
        },
        SlashCommand {
            id: "heading.h6",
            label: "标题 6",
            aliases: &["heading 6", "h6"],
            command: StoredCommand::new(Set(Level::H6)),
        },
    ]
}
