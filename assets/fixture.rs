//! Self-contained content for the built-in offline workspace. Each top-level
//! entry is one editable block, including lists, tables and image atoms.
use serde_json::{Value, json};

pub const TOTAL: usize = 10_000;

fn text(s: impl Into<String>) -> Value {
    json!({"type":"text","text":s.into()})
}
fn p(s: impl Into<String>) -> Value {
    json!({"type":"paragraph","content":[text(s)]})
}
fn heading(level: u8, s: impl Into<String>) -> Value {
    json!({"type":"heading","attrs":{"level":level},"content":[text(s)]})
}
fn marked(s: &str, style: &str) -> Value {
    json!({"type":"text","text":s,"marks":[{"type":style}]})
}
fn quote(s: &str) -> Value {
    json!({"type":"blockquote","content":[p(s)]})
}
fn list(kind: &str, items: &[&str]) -> Value {
    let rows: Vec<_> = items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            if kind == "taskList" {
                json!({"type":"taskItem","attrs":{"checked":i==0},"content":[p(*item)]})
            } else {
                json!({"type":"listItem","content":[p(*item)]})
            }
        })
        .collect();
    json!({"type":kind,"content":rows})
}
fn picture() -> Value {
    json!({"type":"image","attrs":{"src":"session-plan.png","alt":"15 分钟体验流程","width":672,"height":98}})
}
fn table() -> Value {
    let rows = [
        ["阶段", "时长", "记录重点"],
        ["准备", "3 分钟", "找到第一处想修改的文字"],
        ["写作", "8 分钟", "输入、拖动、选择和撤销"],
        ["回顾", "4 分钟", "哪些操作打断了思路？"],
    ];
    let content:Vec<_>=rows.iter().enumerate().map(|(i,row)|{
        let cells:Vec<_>=row.iter().zip([146,134,392]).map(|(s,w)|{
            json!({"type":if i==0{"tableHeader"}else{"tableCell"},"attrs":{"colwidth":[w]},"content":[p(*s)]})
        }).collect();
        json!({"type":"tableRow","content":cells})
    }).collect();
    json!({"type":"table","content":content})
}
fn code(n: usize) -> Value {
    json!({"type":"codeBlock","attrs":{"language":"rust"},"content":[text(format!("fn main() {{\n    println!(\"WitchNotion · 第 {n} 块\");\n}}"))]})
}
fn section(n: usize) -> Value {
    const TOPICS: [(&str, &str); 8] = [
        (
            "捕捉灵感",
            "记录刚刚冒出的想法，先写下关键词，再补齐因果关系。",
        ),
        (
            "整理素材",
            "把需要对照阅读的资料放在一起，为每一项补上来源。",
        ),
        (
            "拆分任务",
            "给下一次工作留下一个明确的起点，记下它的完成条件。",
        ),
        (
            "阅读与批注",
            "选出一段最值得保留的话，再用自己的语言把它复述一遍。",
        ),
        (
            "比较版本",
            "先读修改前的段落，再看删去重复说明后是否更容易理解。",
        ),
        (
            "记录决策",
            "写下选择这条路线的理由，也记下什么证据会改变判断。",
        ),
        (
            "整理会议",
            "将讨论中暂时没有答案的部分单独列出，留待下一次核对。",
        ),
        ("回顾进度", "检查今天完成的工作，把尚未解决的问题排到明天。"),
    ];
    let (topic, body) = TOPICS[(n / 32) % TOPICS.len()];
    match n {
        5000 => heading(2, "第 5,000 块 · 文档中点"),
        10000 => p("第 10,000 块 · 到达末尾。在这里继续输入，或按回车追加新块。"),
        _ => match n % 32 {
            0 => heading(2, format!("{n:05}   {topic}")),
            3 => list("taskList", &["标记需要保留的内容", "用一句话写下下一步"]),
            5 if n % 128 == 5 => picture(),
            7 => quote("先保留原始观察，再写下自己对它的解释。"),
            10 => list(
                "bulletList",
                &[
                    "对照上下文，检查是否遗漏条件。",
                    "确认标题能概括这一段的内容。",
                ],
            ),
            14 if n % 64 == 14 => table(),
            17 => code(n),
            22 => {
                json!({"type":"paragraph","content":[text(format!("{n:05}   ")),marked(topic,"bold"),text("   ·   "),marked("Field notes","italic"),text("   "),marked("待复核","highlight")]})
            }
            26 => list(
                "orderedList",
                &["在这一段加入新的观察。", "尝试调整两段文字的顺序。"],
            ),
            30 => json!({"type":"horizontalRule"}),
            _ => p(format!("{n:05}   {body}")),
        },
    }
}
pub fn document() -> String {
    let mut content = vec![
        heading(1, "写作体验研究计划"),
        json!({"type":"paragraph","content":[text("这是一份包含 "),marked("10,000 个内容块","bold"),text(" 的可编辑手记。选中文字调整样式，在空行输入 "),marked("/","code"),text(" 插入新块，或拖动左侧手柄重新排序。")]}),
        heading(2, "今天的体验清单"),
        list(
            "taskList",
            &[
                "打开这份长文档",
                "用中文写下第一条观察",
                "跳到文档中间编辑，再回来查看",
            ],
        ),
        json!({"type":"paragraph"}),
        heading(2, "15 分钟写作实验"),
        picture(),
        table(),
        quote("写一段话，跳到很远的地方，再回到这里。刚才的修改应该仍然在原处。"),
        heading(2, "代码与笔记"),
        code(11),
        json!({"type":"details","attrs":{"open":false},"content":[{"type":"detailsSummary","content":[text("展开查看操作提示")]},{"type":"detailsContent","content":[p("按住 Shift 并点击另一段可扩展选择。用系统的复制、粘贴和撤销快捷键编辑。")]}]}),
    ];
    for n in content.len() + 1..=TOTAL {
        content.push(section(n));
    }
    json!({"type":"doc","content":content}).to_string()
}
