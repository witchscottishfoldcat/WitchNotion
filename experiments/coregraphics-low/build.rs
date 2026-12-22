#[path = "src/fixture.rs"]
mod fixture;
use std::collections::{BTreeMap, HashMap};
fn main() {
    println!("cargo:rerun-if-changed=src/fixture.rs");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let s = fixture::document();
    let doc = serde_json::from_str::<serde_json::Value>(&s).unwrap();
    let mut unique = Vec::new();
    let mut dictionary = HashMap::new();
    let mut order = Vec::new();
    let mut highlights = BTreeMap::new();
    for node in doc["content"].as_array().unwrap() {
        let idx = *dictionary.entry(node.to_string()).or_insert_with(|| {
            let n = unique.len();
            unique.push(node);
            n
        });
        order.extend_from_slice(&(idx as u32).to_le_bytes());
        if node["type"] == "codeBlock" {
            if let (Some(lang), Some(text)) = (
                node["attrs"]["language"].as_str(),
                node["content"][0]["text"].as_str(),
            ) {
                let parts = gpdoc_plugin_code_block::highlight(Some(lang), text);
                let mut tokens = String::new();
                for t in parts {
                    tokens.push_str(&format!(
                        "({},{},SyntaxKind::{:?}),",
                        t.bytes.start, t.bytes.end, t.kind
                    ));
                }
                highlights.insert((lang, text), tokens);
            }
        }
    }
    let chunks: String = unique
        .chunks(128)
        .map(|r| format!("{}\n", serde_json::json!({"type":"doc","content":r})))
        .collect();
    let mut source = String::from("&[\n");
    for ((lang, text), tokens) in highlights {
        source.push_str(&format!("({lang:?},{text:?},&[{tokens}]),\n"));
    }
    source.push(']');
    std::fs::write(out.join("syntax.rs"), source).unwrap();
    std::fs::write(out.join("chunks.txt"), chunks).unwrap();
    std::fs::write(out.join("order.bin"), order).unwrap();
}
