use super::*;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Component;
pub(super) fn ignored(path: &Path) -> bool {
    path.file_name()
        .and_then(|x| x.to_str())
        .is_some_and(|n| n.starts_with('.') || n.starts_with("~$") || n.ends_with('~'))
}
pub(super) fn digest(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}
pub(super) fn regular(path: &Path) -> io::Result<fs::Metadata> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_file() || m.len() > 64 * 1024 * 1024 {
        return Err(Error::other("跳过链接、非常规文件或超过 64 MiB 的文件"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err(Error::other("跳过重解析点"));
        }
    }
    Ok(m)
}
pub(super) fn hash(path: &Path) -> io::Result<String> {
    let m = regular(path)?;
    let mut f = File::open(path)?;
    let mut buffer = [0; 32768];
    let mut h = Sha256::new();
    let mut total = 0;
    loop {
        let n = f.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > m.len() {
            return Err(Error::other("文件正在写入"));
        }
        h.update(&buffer[..n]);
    }
    if total != m.len() || m.modified()? != regular(path)?.modified()? {
        return Err(Error::other("文件正在变动"));
    }
    Ok(hex(&h.finalize()))
}
pub(in crate::local::storage) fn safe_dir(d: &Path) -> io::Result<()> {
    let m = d.symlink_metadata()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err(Error::other("不支持目录联接"));
        }
    }
    if !m.is_dir() || m.is_symlink() {
        return Err(Error::other("同步目录已移走或包含符号链接"));
    }
    Ok(())
}
pub(super) fn resolve(root: &Path, name: &str) -> io::Result<PathBuf> {
    safe_dir(root)?;
    if name.is_empty() || name.contains(['\0', ':']) {
        return Err(Error::other("无效的相对路径"));
    }
    let mut full = root.to_path_buf();
    let mut parts = Path::new(name).components().peekable();
    while let Some(c) = parts.next() {
        let Component::Normal(n) = c else {
            return Err(Error::other("目标超出同步目录"));
        };
        full.push(n);
        if parts.peek().is_some() {
            safe_dir(&full)?
        }
    }
    if full.parent().is_none() || !full.parent().unwrap().canonicalize()?.starts_with(root) {
        return Err(Error::other("目标超出同步目录"));
    }
    Ok(full)
}
pub(super) fn scan(root: &Path) -> io::Result<HashMap<String, (u64, SystemTime)>> {
    let mut out = HashMap::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        safe_dir(&dir)?;
        for item in fs::read_dir(&dir)? {
            let item = item?;
            let path = item.path();
            if ignored(&path) {
                continue;
            }
            let ty = item.file_type()?;
            if ty.is_symlink() {
                continue;
            }
            if ty.is_dir() {
                if path != root.join("assets") && safe_dir(&path).is_ok() {
                    todo.push(path)
                }
            } else if ty.is_file()
                && path.extension().is_some_and(|e| {
                    e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown")
                })
            {
                let Some(name) = path.strip_prefix(root).unwrap().to_str() else {
                    continue;
                };
                if !name.contains(':') {
                    let m = path.symlink_metadata()?;
                    out.insert(name.to_owned(), (m.len(), m.modified()?));
                }
            }
        }
    }
    Ok(out)
}
pub(super) fn filename(label: &str, id: i64) -> String {
    let mut n: String = label
        .chars()
        .take(54)
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    n = n.trim_matches([' ', '.', '~']).to_owned();
    if n.is_empty() {
        n = format!("未命名-{id}");
    }
    let first = n.split('.').next().unwrap().to_ascii_uppercase();
    if matches!(first.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || first.starts_with("COM")
        || first.starts_with("LPT")
    {
        n.insert(0, '_');
    }
    format!("{n}.md")
}
pub(in crate::local::storage) fn sync_dir(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(path)?.sync_all()?;
    #[cfg(windows)]
    let _ = path;
    Ok(())
}
pub(super) fn retain(history: &Path, source: &Path, key: &str) -> io::Result<()> {
    safe_dir(history)?;
    let dest = history.join(format!("{key}.md"));
    if dest.try_exists()? {
        if hash(&dest)? != key {
            return Err(Error::other("恢复快照校验失败"));
        }
        return Ok(());
    }
    let mut f = tempfile::NamedTempFile::new_in(history)?;
    io::copy(&mut File::open(source)?.take(64 * 1024 * 1024 + 1), &mut f)?;
    f.as_file().sync_all()?;
    if hash(f.path())? != key {
        return Err(Error::other("文件已改变，稍后重试"));
    }
    f.persist_noclobber(dest).map_err(|e| e.error)?;
    sync_dir(history)
}
pub(super) fn historical(dir: &Path, key: &str) -> io::Result<PathBuf> {
    if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::other("没有可信的共同版本"));
    }
    let p = dir.join(format!("{key}.md"));
    if hash(&p)? != key {
        return Err(Error::other("历史快照不完整"));
    }
    Ok(p)
}
pub(super) fn fresh(dir: &Path) -> io::Result<PathBuf> {
    let tmp = tempfile::Builder::new()
        .prefix(".wn-")
        .suffix(".tmp")
        .tempfile_in(dir)?;
    let path = tmp.path().to_owned();
    tmp.close()?;
    Ok(path)
}
pub(super) fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap().to_str().unwrap().to_owned()
}

#[cfg(target_os = "macos")]
pub(super) fn rename(from: &Path, to: &Path, flags: u32) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    unsafe extern "C" {
        fn renamex_np(from: *const i8, to: *const i8, flags: u32) -> i32;
    }
    let a = CString::new(from.as_os_str().as_bytes())?;
    let b = CString::new(to.as_os_str().as_bytes())?;
    // macOS RENAME_SWAP and RENAME_EXCL. No unlink/overwrite fallback.
    if unsafe { renamex_np(a.as_ptr(), b.as_ptr(), flags) } != 0 {
        return Err(Error::last_os_error());
    }
    Ok(())
}
pub(in crate::local::storage) fn exclusive(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    return rename(from, to, 4);
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn MoveFileW(a: *const u16, b: *const u16) -> i32;
        }
        let a = from
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>();
        let b = to.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
        if unsafe { MoveFileW(a.as_ptr(), b.as_ptr()) } == 0 {
            return Err(Error::last_os_error());
        }
        Ok(())
    }
}
pub(super) fn exchange(from: &Path, to: &Path, old: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        debug_assert_eq!(from, old);
        rename(from, to, 2)
    }
    #[cfg(windows)]
    {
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
        if unsafe {
            ReplaceFileW(
                wide(to).as_ptr(),
                wide(from).as_ptr(),
                wide(old).as_ptr(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(Error::last_os_error());
        }
        Ok(())
    }
}

fn hex(data: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut s = String::with_capacity(64);
    for b in data {
        write!(s, "{b:02x}").unwrap();
    }
    s
}

pub(super) fn has_marker(path: &Path) -> io::Result<bool> {
    let mut input = File::open(path)?;
    let mut buf = [0; 32768];
    let mut carry = 0;
    loop {
        let n = input.read(&mut buf[carry..])?;
        if n == 0 {
            return Ok(false);
        }
        let end = n + carry;
        if buf[..end].windows(7).any(|w| w == b"~~~wn1-") {
            return Ok(true);
        }
        carry = end.min(6);
        buf.copy_within(end - carry..end, 0);
    }
}
