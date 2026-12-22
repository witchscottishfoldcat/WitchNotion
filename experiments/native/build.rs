#[path = "../../src/fixture.rs"]
mod fixture;
use serde_json::Value;
use std::{env, fs, path::PathBuf};
// Pack only document data, not layout output or benchmark state. Offsets
// address the read-only UTF-8 pool; styles retain native UTF-16 positions.
fn children(n: &Value) -> &[Value] {
    n["content"].as_array().map_or(&[], Vec::as_slice)
}
fn collect(n: &Value, pool: &mut String, offset: &mut u32, runs: &mut Vec<[u32; 3]>) {
    if let Some(text) = n["text"].as_str() {
        let mut flags = 0;
        for m in n["marks"].as_array().into_iter().flatten() {
            flags |= match m["type"].as_str().unwrap() {
                "bold" => 1,
                "italic" => 2,
                "code" => 4,
                "highlight" => 8,
                other => panic!("unknown mark {other}"),
            }
        }
        let end = *offset + text.encode_utf16().count() as u32;
        if flags != 0 {
            runs.push([*offset, end, flags]);
        }
        *offset = end;
        pool.push_str(text);
    } else {
        for child in children(n) {
            collect(child, pool, offset, runs)
        }
    }
}
fn pack(n: &Value, bytes: &mut Vec<u8>, pool: &mut String) {
    let kind = match n["type"].as_str().unwrap() {
        "paragraph" => 0,
        "heading" if n["attrs"]["level"] == 1 => 1,
        "heading" => 2,
        "taskList" => 3,
        "bulletList" => 4,
        "orderedList" => 5,
        "table" => 6,
        "image" => 7,
        "horizontalRule" => 8,
        "codeBlock" => 9,
        "details" => 10,
        "blockquote" => 11,
        other => panic!("unknown block {other}"),
    };
    bytes.push(kind);
    bytes.push(u8::from(n["attrs"]["open"] == true));
    let cells: Vec<&Value> = match kind {
        3..=5 | 10 => children(n).iter().collect(),
        6 => children(n).iter().flat_map(children).collect(),
        _ => vec![n],
    };
    bytes.extend_from_slice(&(cells.len() as u32).to_le_bytes());
    for cell in cells {
        let start = pool.len();
        let mut runs = vec![];
        collect(cell, pool, &mut 0, &mut runs);
        bytes.push(u8::from(cell["attrs"]["checked"] == true));
        for field in [start, pool.len(), runs.len()] {
            bytes.extend_from_slice(&u32::try_from(field).unwrap().to_le_bytes());
        }
        for field in runs.into_iter().flatten() {
            bytes.extend_from_slice(&field.to_le_bytes())
        }
    }
}

fn main() {
    println!("cargo:rustc-check-cfg=cfg(wn_type_lab)");
    println!("cargo:rustc-check-cfg=cfg(wn_render_lab)");
    println!("cargo:rerun-if-env-changed=WITCHUI_HARNESS");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos"
        && env::var_os("WITCHUI_HARNESS")
            .is_some_and(|dir| PathBuf::from(dir).join("mac/typography.inc").is_file())
    {
        println!("cargo:rustc-cfg=wn_type_lab");
        let dir = PathBuf::from(env::var_os("WITCHUI_HARNESS").unwrap());
        if dir.join("mac/render.inc").is_file() {
            println!("cargo:rustc-cfg=wn_render_lab");
            println!(
                "cargo:rustc-link-search=native={}",
                dir.parent().unwrap().display()
            );
            println!("cargo:rustc-link-lib=dylib=SkiaSharp");
            let path = if dir.ends_with("harness-test") {
                "@executable_path"
            } else {
                "@executable_path/../Frameworks"
            };
            println!("cargo:rustc-link-arg=-Wl,-rpath,{path}");
        }
    }
    if env::var_os("CARGO_FEATURE_LOCAL").is_some() {
        println!("cargo:rerun-if-changed=native.h");
        let mut b = cc::Build::new();
        if env::var_os("CARGO_FEATURE_MARKDOWN").is_some() {
            if env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos" {
                println!("cargo:rerun-if-changed=mac/markdown.m");
                b.file("mac/markdown.m");
            } else {
                println!("cargo:rerun-if-changed=windows/markdown.cpp");
                println!("cargo:rustc-link-lib=comdlg32");
                b.file("windows/markdown.cpp");
            }
        }
        if env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos" {
            println!("cargo:rerun-if-changed=mac/media.m");
            b.file("mac/media.m").flag("-fobjc-arc").compile("wn_media");
        } else {
            println!("cargo:rerun-if-changed=windows/media.cpp");
            b.cpp(true)
                .std("c++17")
                .file("windows/media.cpp")
                .compile("wn_media");
            println!("cargo:rustc-link-lib=shell32");
            println!("cargo:rustc-link-lib=comctl32");
        }
    }
    println!("cargo:rerun-if-changed=../../src/fixture.rs");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let doc: serde_json::Value = serde_json::from_str(&fixture::document()).unwrap();
    let mut s = String::new();
    let mut data = vec![];
    let mut text = String::new();
    let mut index = vec![0u8; 4];
    let mut estimates = Vec::new();
    for b in doc["content"].as_array().unwrap() {
        // Store layout hints with the source index. Actual measurements
        // replace them when a block first enters the viewport.
        let children = b["content"].as_array().map_or(0, Vec::len);
        let h: u32 = match b["type"].as_str().unwrap() {
            "heading" if b["attrs"]["level"] == 1 => 52,
            "heading" => 46,
            "taskList" | "orderedList" | "bulletList" => 30 * children as u32 + 10,
            "table" => 35 * children as u32 + 26,
            "image" => 117,
            "horizontalRule" => 28,
            "codeBlock" => {
                38 + 22
                    * b["content"][0]["text"]
                        .as_str()
                        .unwrap_or("")
                        .lines()
                        .count() as u32
            }
            _ => 40,
        };
        estimates.extend_from_slice(&h.to_le_bytes());
        s += &b.to_string();
        s.push('\n');
        pack(b, &mut data, &mut text);
        index.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
    }
    fs::write(dir.join("data"), data).unwrap();
    fs::write(dir.join("text"), text).unwrap();
    fs::write(dir.join("estimates"), estimates).unwrap();
    fs::write(dir.join("index"), index).unwrap();
    fs::write(dir.join("blocks"), s).unwrap();
    // Store just display-sized, premultiplied pixels. No runtime PNG decoding.
    pack_png(&dir, "image", "../../src/session-plan.png", (1120, 164));
    if env::var_os("CARGO_FEATURE_LOCAL").is_some() {
        pack_png(&dir, "note", "artwork/note.png", (408, 272));
    }
}
fn pack_png(dir: &std::path::Path, name: &str, source: &str, size: (u32, u32)) {
    println!("cargo:rerun-if-changed={source}");
    let mut decoder = png::Decoder::new(std::io::BufReader::new(fs::File::open(source).unwrap()));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!((info.width, info.height), size);
    let mut pixels = Vec::new();
    for p in buf[..info.buffer_size()].chunks_exact(info.color_type.samples()) {
        let a = p.get(3).copied().unwrap_or(255) as u16;
        for c in [p[2], p[1], p[0]] {
            pixels.push((c as u16 * a / 255) as u8);
        }
        pixels.push(a as u8);
    }
    fs::write(dir.join(name), pixels).unwrap();
}
