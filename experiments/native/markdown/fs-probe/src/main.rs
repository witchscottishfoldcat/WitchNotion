// Only exercise disposable files created under a private test root.
// No production watcher, replacement or source writeback in M1.
use notify::{RecursiveMode, Watcher};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};

#[cfg(target_os = "macos")]
fn swap(path: &Path, pending: &Path) -> io::Result<std::path::PathBuf> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn renamex_np(old: *const i8, new: *const i8, flags: u32) -> i32;
    }
    let from = CString::new(pending.as_os_str().as_bytes())?;
    let to = CString::new(path.as_os_str().as_bytes())?;
    // RENAME_SWAP. Both complete names stay in the private directory.
    if unsafe { renamex_np(from.as_ptr(), to.as_ptr(), 2) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(pending.to_owned())
}
#[cfg(target_os = "windows")]
fn swap(path: &Path, pending: &Path) -> io::Result<std::path::PathBuf> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn ReplaceFileW(
            old: *const u16,
            new: *const u16,
            backup: *const u16,
            flags: u32,
            exclude: *mut u8,
            reserved: *mut u8,
        ) -> i32;
    }
    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain([0]).collect()
    }
    let old = path.with_extension("backup");
    if unsafe {
        ReplaceFileW(
            wide(path).as_ptr(),
            wide(pending).as_ptr(),
            wide(&old).as_ptr(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(old)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    let md = root.join("临时.md");
    let tmp = root.join("save.tmp");
    fs::write(&md, "原始")?;
    let (tx, rx) = mpsc::channel();
    let mut watch = notify::recommended_watcher(tx)?;
    watch.watch(&root, RecursiveMode::NonRecursive)?;
    let check = |scenario: &str| -> Result<(), Box<dyn std::error::Error>> {
        let start = Instant::now();
        let mut events = 0;
        while start.elapsed() < Duration::from_secs(3) {
            if let Ok(event) = rx.recv_timeout(Duration::from_millis(200)) {
                let event = event?;
                println!("{scenario} {:?}", event.kind);
                events += 1;
            } else if events > 0 {
                break;
            }
        }
        if events == 0 {
            return Err("no directory event".into());
        }
        Ok(())
    };
    let mut file = fs::File::create(&md)?;
    std::thread::sleep(Duration::from_millis(75));
    file.write_all("等长".as_bytes())?;
    file.sync_all()?;
    drop(file);
    check("truncate-rewrite")?;
    fs::write(&tmp, "替换")?;
    fs::rename(&tmp, &md)?;
    check("rename-save")?;
    for n in 0..100 {
        fs::write(&md, n.to_string())?;
    }
    check("burst")?;
    assert_eq!(fs::read_to_string(&md)?, "99");
    let base = fs::read(&md)?;
    fs::write(&tmp, "本机")?;
    // Deliberately inject another save after the last version check.
    fs::write(&md, "外部")?;
    let old = swap(&md, &tmp)?;
    assert_ne!(fs::read(&old)?, base);
    assert_eq!(fs::read_to_string(&old)?, "外部");
    assert_eq!(fs::read_to_string(&md)?, "本机");
    check("race")?;
    let exported = root.join("export.md");
    let mut copy = tempfile::NamedTempFile::new_in(&root)?;
    copy.write_all(b"new")?;
    copy.as_file().sync_all()?;
    fs::write(&exported, "external")?;
    assert!(copy.persist_noclobber(&exported).is_err());
    assert_eq!(fs::read_to_string(exported)?, "external");
    println!("PASS: coalescing, same size, racing replace with displaced version, no-clobber");
    Ok(())
}
