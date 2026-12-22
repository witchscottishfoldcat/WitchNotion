#[path = "src/fixture.rs"]
mod fixture;
fn main() {
    println!("cargo:rerun-if-changed=src/fixture.rs");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let s = fixture::document();
    let json = serde_json::from_str::<serde_json::Value>(&s).unwrap();

    let chunks: String = json["content"]
        .as_array()
        .unwrap()
        .chunks(128)
        .map(|r| format!("{}\n", serde_json::json!({"type":"doc","content":r})))
        .collect();
    std::fs::write(out.join("chunks.txt"), chunks).unwrap();
}
