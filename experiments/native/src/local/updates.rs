// GitHub is the release authority. Never execute server-supplied commands,
// URLs or filenames. The user decides when to run the verified installer.
use super::*;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Error, Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

pub(super) const CURRENT: &str = env!("CARGO_PKG_VERSION");
const WEBSITE: &str = "https://github.com/witchscottishfoldcat/WitchNotion/releases";
const LATEST: &str =
    "https://api.github.com/repos/witchscottishfoldcat/WitchNotion/releases/latest";
const LIMIT: u64 = 256 * 1024 * 1024;
const PLATFORM: &str = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    "macOS-arm64.dmg"
} else if cfg!(all(windows, target_arch = "x86_64")) {
    "Windows-x64-Setup.exe"
} else {
    ""
};

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
    state: String,
}
struct Package {
    version: Version,
    name: String,
    size: u64,
    sha: String,
}
#[derive(Default)]
enum State {
    #[default]
    Idle,
    Checking,
    Current,
    Available(Package),
    Downloading,
    Ready(PathBuf),
    Failed(String),
}
#[derive(Default)]
pub(super) struct Updates {
    state: State,
    rx: Option<Receiver<io::Result<State>>>,
}

fn package(data: &[u8], current: &str, platform: &str) -> io::Result<Option<Package>> {
    let release: Release =
        serde_json::from_slice(data).map_err(|_| Error::other("无法读取版本信息"))?;
    let version = release
        .tag_name
        .strip_prefix('v')
        .and_then(|s| Version::parse(s).ok())
        .ok_or_else(|| Error::other("无效版本号"))?;
    if release.draft || release.prerelease || !version.pre.is_empty() || !version.build.is_empty() {
        return Err(Error::other("此版本不在稳定发布通道"));
    }
    if version <= Version::parse(current).map_err(Error::other)? {
        return Ok(None);
    }
    if platform.is_empty() {
        return Err(Error::other("此设备暂不支持直接下载，请查看发布页"));
    }
    let name = format!("WitchNotion-{version}-{platform}");
    let a = release
        .assets
        .into_iter()
        .find(|a| a.name == name && a.state == "uploaded")
        .ok_or_else(|| Error::other("未找到此平台的安装包"))?;
    let sha = a
        .digest
        .as_deref()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| Error::other("缺少有效的 SHA-256 校验值"))?
        .to_ascii_lowercase();
    if !(1..=LIMIT).contains(&a.size) {
        return Err(Error::other("安装包大小异常"));
    }
    Ok(Some(Package {
        version,
        name,
        size: a.size,
        sha,
    }))
}
fn fetch(url: &str, limit: u64, output: &mut impl Write) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut c = Command::new("/usr/bin/curl");
    #[cfg(windows)]
    let mut c = {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(
            PathBuf::from(
                std::env::var_os("SystemRoot")
                    .ok_or_else(|| Error::other("找不到 Windows 系统目录"))?,
            )
            .join("System32/curl.exe"),
        );
        cmd.creation_flags(0x08000000);
        cmd
    };
    let mut child = c
        .args([
            "-q",
            "--fail",
            "--silent",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-redirs",
            "5",
            "--connect-timeout",
            "10",
            "--max-time",
            if url == LATEST { "25" } else { "300" },
            "--user-agent",
            concat!("WitchNotion/", env!("CARGO_PKG_VERSION")),
            "--url",
            url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Error::other("无法启动系统 curl，请使用发布页"))?;
    let bytes = io::copy(&mut child.stdout.take().unwrap().take(limit + 1), output);
    if !matches!(&bytes, Ok(n) if *n<=limit) {
        let _ = child.kill();
    }
    let status = child.wait()?;
    if bytes? > limit || !status.success() {
        return Err(Error::other("GitHub 请求失败，请检查网络或稍后重试"));
    }
    Ok(())
}
fn check() -> io::Result<State> {
    let mut data = vec![];
    fetch(LATEST, 1024 * 1024, &mut data)?;
    Ok(package(&data, CURRENT, PLATFORM)?.map_or(State::Current, State::Available))
}
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(64);
    for b in bytes {
        write!(&mut s, "{b:02x}").unwrap();
    }
    s
}
fn verify(path: &Path, p: &Package) -> io::Result<()> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() != p.size {
        return Err(Error::other("安装包长度校验失败"));
    }
    let mut file = File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = [0; 32768];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    if hex(&h.finalize()) != p.sha {
        return Err(Error::other("安装包 SHA-256 不匹配，已停止更新"));
    }
    Ok(())
}
fn download(home: &Path, p: Package) -> io::Result<State> {
    let dir = home.join("Updates");
    fs::create_dir_all(&dir)?;
    if !dir.symlink_metadata()?.is_dir() {
        return Err(Error::other("更新目录不可用"));
    }
    let dest = dir.join(&p.name);
    if dest.try_exists()? {
        verify(&dest, &p)?;
    } else {
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
        let url = format!("{WEBSITE}/download/v{}/{}", p.version, p.name);
        fetch(&url, p.size, &mut tmp)?;
        tmp.as_file().sync_all()?;
        verify(tmp.path(), &p)?;
        #[cfg(windows)]
        {
            let mut zone = tmp.path().as_os_str().to_owned();
            zone.push(":Zone.Identifier");
            fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n")?;
        }
        #[cfg(target_os = "macos")]
        {
            let timestamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            if !Command::new("/usr/bin/xattr")
                .args([
                    "-w",
                    "com.apple.quarantine",
                    &format!("0081;{timestamp:x};WitchNotion;"),
                ])
                .arg(tmp.path())
                .status()?
                .success()
            {
                return Err(Error::other("无法写入系统下载标记"));
            }
        }
        tmp.persist_noclobber(dest).map_err(|e| e.error)?;
    }
    Ok(State::Ready(dir))
}
impl Updates {
    pub fn text(&self) -> String {
        match &self.state {
            State::Idle => "从 GitHub Releases 获取正式版".into(),
            State::Checking => "正在检查新版本…".into(),
            State::Current => "已是最新版本".into(),
            State::Available(p) => format!(
                "发现新版本 v{}  ·  {:.1} MB",
                p.version,
                p.size as f64 / 1e6
            ),
            State::Downloading => "正在下载并校验安装包…".into(),
            State::Ready(_) => "校验成功。请退出应用后手动安装。".into(),
            State::Failed(s) => s.chars().take(32).collect(),
        }
    }
    pub fn label(&self) -> &'static str {
        match self.state {
            State::Available(_) => "下载更新",
            State::Ready(_) => "打开安装包目录",
            State::Checking | State::Downloading => "请稍候",
            State::Failed(_) => "重新检查",
            _ => "检查更新",
        }
    }
    pub fn badge(&self) -> bool {
        matches!(self.state, State::Available(_) | State::Ready(_))
    }
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else { return false };
        let result = match rx.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Err(_) => State::Failed("更新任务中止".into()),
            Ok(Err(e)) => State::Failed(e.to_string()),
            Ok(Ok(s)) => s,
        };
        self.state = result;
        self.rx = None;
        true
    }
    pub fn start(&mut self, id: WindowId, home: PathBuf, automatic: bool) {
        if self.rx.is_some() {
            return;
        }
        let stamp = home.join("last-update-check");
        if automatic
            && (!matches!(self.state, State::Idle)
                || stamp
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|m| m.elapsed().ok())
                    .is_some_and(|d| d < Duration::from_secs(86400)))
        {
            return;
        }
        if let State::Ready(dir) = &self.state {
            if let Err(e) = sync_ui::reveal(dir) {
                self.state = State::Failed(e.to_string())
            }
            return;
        }
        let prior = std::mem::replace(&mut self.state, State::Checking);
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        if matches!(prior, State::Available(_)) {
            self.state = State::Downloading;
        }
        let wake = id.notifier();
        if std::thread::Builder::new()
            .name("release-check".into())
            .spawn(move || {
                let result = if let State::Available(p) = prior {
                    download(&home, p)
                } else {
                    if let Ok(file) = tempfile::NamedTempFile::new_in(&home) {
                        let _ = file.persist(stamp);
                    }
                    check()
                };
                if tx.send(result).is_ok() {
                    wake();
                }
            })
            .is_err()
        {
            self.state = State::Failed("无法启动更新任务".into());
            self.rx = None;
        }
    }
}
pub(super) fn releases() -> io::Result<()> {
    #[cfg(target_os = "macos")]
    let cmd = "/usr/bin/open";
    #[cfg(windows)]
    let cmd = "explorer.exe";
    Command::new(cmd).arg(WEBSITE).spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn feed(tag: &str, sha: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({"draft":false,"prerelease":false,"tag_name":tag,"assets":[{"name":format!("WitchNotion-{}-test",tag.trim_start_matches('v')),"state":"uploaded","size":4,"digest":format!("sha256:{sha}")}]})).unwrap()
    }
    #[test]
    fn release_selection_and_integrity() {
        let digest = hex(&Sha256::digest(b"okay"));
        let json = feed("v1.10.0", &digest);
        let p = package(&json, "1.9.9", "test").unwrap().unwrap();
        assert!(package(&json, "1.10.0", "test").unwrap().is_none());
        assert!(package(&json, "2.0.0", "test").unwrap().is_none());
        assert!(package(&json, "1.9.0", "other").is_err());
        for tag in ["v2.0.0-beta", "v2.0.0+build", "v2.0.0/../bad", "2.0.0"] {
            assert!(package(&feed(tag, &digest), "1.0.0", "test").is_err());
        }
        assert!(package(&feed("v2.0.0", "invalid"), "1.0.0", "test").is_err());
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(b"okay").unwrap();
        verify(f.path(), &p).unwrap();
        fs::write(f.path(), "oops").unwrap();
        assert!(verify(f.path(), &p).is_err());
        fs::write(f.path(), "ok").unwrap();
        assert!(verify(f.path(), &p).is_err());
    }

    #[test]
    #[ignore = "requires a published release and GitHub network access"]
    fn live_release_download() {
        let mut data = vec![];
        fetch(LATEST, 1024 * 1024, &mut data).unwrap();
        let p = package(&data, "0.0.0", PLATFORM).unwrap().unwrap();
        let dir = tempfile::tempdir().unwrap();
        println!("checking {} ({} bytes)", p.name, p.size);
        assert!(matches!(download(dir.path(), p).unwrap(), State::Ready(_)));
    }
}
