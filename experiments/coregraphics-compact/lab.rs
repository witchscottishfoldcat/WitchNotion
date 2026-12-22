#[cfg(feature = "probe")]
mod counters {
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use std::time::Instant;
    pub static START: OnceLock<Instant> = OnceLock::new();
    #[repr(C)]
    #[derive(Default)]
    struct Stats {
        blocks: u32,
        used: usize,
        max: usize,
        allocated: usize,
    }
    unsafe extern "C" {
        fn malloc_zone_statistics(zone: *mut c_void, s: *mut Stats);

        fn proc_pid_rusage(pid: i32, version: i32, buf: *mut u64) -> i32;
        fn clock_gettime_nsec_np(clock: u32) -> u64;
    }
    const M: f64 = 1048576.;
    pub fn snap(label: &str) {
        let mut r = [0u64; 64];
        let mut s = Stats::default();
        let cpu = unsafe {
            malloc_zone_statistics(std::ptr::null_mut(), &mut s);
            assert_eq!(
                proc_pid_rusage(std::process::id() as i32, 4, r.as_mut_ptr()),
                0
            );
            clock_gettime_nsec_np(12)
        };
        println!(
            "STAT,{label},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{}",
            START.get().unwrap().elapsed().as_secs_f64() * 1000.,
            cpu as f64 / 1e6,
            r[9] as f64 / M,
            r[30] as f64 / M,
            s.used as f64 / M,
            s.allocated as f64 / M,
            s.blocks
        );
    }
}
#[cfg(feature = "probe")]
pub use counters::*;
pub fn open(config: &gpdoc::EditorConfig, cx: &mut gpui::App) -> gpui::Entity<gpdoc::EditorView> {
    let mut unique = Vec::new();
    for line in include_str!(concat!(env!("OUT_DIR"), "/chunks.txt")).lines() {
        let doc = config
            .schema()
            .document_from_json(line)
            .expect("parse embedded blocks");
        unique.extend_from_slice(doc.blocks());
    }
    let nodes: Vec<_> = include_bytes!(concat!(env!("OUT_DIR"), "/order.bin"))
        .chunks_exact(4)
        .map(|id| unique[u32::from_le_bytes(id.try_into().unwrap()) as usize].clone())
        .collect();
    assert_eq!(nodes.len(), 10000);
    config
        .open(gpdoc::DocumentSource::Blocks(nodes), cx)
        .expect("load editor")
}

// Cache the initial document by exact source, never by row number or prefix.
// On edits and for imported code, run the same highlighter used by the build.
pub fn syntax(lang: Option<&str>, text: &str) -> Vec<gpdoc_core::SyntaxToken> {
    use gpdoc_core::{SyntaxKind, SyntaxToken};
    type Entry = (
        &'static str,
        &'static str,
        &'static [(usize, usize, SyntaxKind)],
    );
    static CACHE: &[Entry] = include!(concat!(env!("OUT_DIR"), "/syntax.rs"));
    if let Some(language) = lang
        && let Ok(i) = CACHE.binary_search_by_key(&(language, text), |r| (r.0, r.1))
    {
        CACHE[i]
            .2
            .iter()
            .map(|&(a, b, kind)| SyntaxToken { bytes: a..b, kind })
            .collect()
    } else {
        gpdoc_plugin_code_block::highlight(lang, text)
    }
}
