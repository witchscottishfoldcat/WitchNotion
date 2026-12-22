use crate::{
    Wn,
    model::{Asset, Block, Cell, Extras, Kind},
};
use rusqlite::{Connection, params};
use std::{
    collections::VecDeque,
    ffi::c_void,
    io::{self, Cursor, Error},
    path::PathBuf,
    rc::Rc,
};
const LIMIT: usize = 32 * 1024 * 1024;
pub(crate) type Images = Rc<std::cell::RefCell<VecDeque<(String, Rc<Asset>)>>>;
#[derive(Default)]
pub(crate) struct Media {
    pub db: Option<PathBuf>,
    pub cache: Images,
    export: Vec<u8>,
    pub notice: Option<String>,
}
fn decode(bytes: &[u8]) -> io::Result<image::DynamicImage> {
    if bytes.is_empty() || bytes.len() > LIMIT {
        return Err(Error::other("图片为空或超过 32 MB"));
    }
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(96 * 1024 * 1024);
    limits.max_image_width = Some(12000);
    limits.max_image_height = Some(12000);
    reader.limits(limits);
    reader
        .decode()
        .map_err(|_| Error::other("无法解码图片或图片尺寸过大"))
}
pub(super) fn preview(bytes: &[u8]) -> io::Result<Vec<u8>> {
    let image = decode(bytes)?;
    if image.width() == 0 || image.height() == 0 {
        return Err(Error::other("图片尺寸无效"));
    }
    let thumb = if image.width() > 960 || image.height() > 960 {
        image.thumbnail(960, 960)
    } else {
        image
    };
    let mut encoded = Cursor::new(vec![]);
    thumb
        .write_to(&mut encoded, image::ImageFormat::Png)
        .map_err(Error::other)?;
    Ok(encoded.into_inner())
}
impl Media {
    fn connection(&self) -> io::Result<Connection> {
        let con = Connection::open_with_flags(
            self.db
                .as_ref()
                .ok_or_else(|| Error::other("没有打开工作空间"))?,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
        )
        .map_err(Error::other)?;
        con.execute_batch("PRAGMA cache_size=-128; PRAGMA busy_timeout=800;")
            .map_err(Error::other)?;
        Ok(con)
    }
    pub(super) fn store(&self, bytes: &[u8]) -> io::Result<String> {
        let encoded = preview(bytes)?;
        let con = self.connection()?;
        let key: String = con
            .query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))
            .map_err(Error::other)?;
        con.execute(
            "INSERT INTO media VALUES(?1,?2,?3)",
            params![key, bytes, encoded],
        )
        .map_err(Error::other)?;
        Ok(key)
    }
    pub fn trim(&mut self) {
        self.cache.borrow_mut().clear()
    }
    pub fn get(&mut self, key: &str) -> Option<Rc<Asset>> {
        if let Some((_, asset)) = self.cache.borrow().iter().find(|r| r.0 == key) {
            return Some(asset.clone());
        }
        let blob: Vec<u8> = self
            .connection()
            .ok()?
            .query_row("SELECT preview FROM media WHERE id=?1", [key], |r| r.get(0))
            .ok()?;
        let mut img = decode(&blob).ok()?.into_rgba8();
        for px in img.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
            let a = px[3] as u16;
            for c in &mut px[..3] {
                *c = (*c as u16 * a / 255) as u8;
            }
        }
        let asset = Rc::new(Asset {
            width: img.width(),
            height: img.height(),
            bgra: img.into_raw(),
        });
        let mut cache = self.cache.borrow_mut();
        while !cache.is_empty()
            && cache.iter().map(|i| i.1.bgra.len()).sum::<usize>() + asset.bgra.len()
                > 4 * 1024 * 1024
        {
            cache.pop_front();
        }
        cache.push_back((key.to_string(), asset.clone()));
        Some(asset)
    }
}
impl Wn {
    pub(crate) fn attach_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        let key = self.media.store(bytes)?;
        self.finish();
        self.menu = false;
        if matches!(
            self.d.blocks[self.d.pos.b].kind,
            Kind::Table | Kind::Columns(_)
        ) {
            self.enter_cell();
        }
        let mut block = Block::plain(Cell::default());
        block.kind = Kind::Picture;
        block.extras = Some(Box::new(Extras {
            #[cfg(feature = "mdsync")]
            language: crate::markdown::image_ext(bytes)
                .filter(|ext| *ext != "png")
                .unwrap_or("")
                .to_string(),
            asset: Some(key),
            ..Default::default()
        }));
        self.d.insert_atom(block);
        Ok(())
    }
    pub(super) fn attach_file(&mut self, path: &str) -> io::Result<()> {
        use std::io::Read;
        let file = std::fs::File::open(path)?;
        if !file.metadata()?.is_file() {
            return Err(Error::other("请选择本地图片文件"));
        }
        let mut bytes = vec![];
        file.take((LIMIT + 1) as u64).read_to_end(&mut bytes)?;
        self.attach_bytes(&bytes)
    }
}
unsafe extern "C" {
    fn wn_local_clip(e: *mut c_void, key: i32) -> i32;
    fn wn_local_drops();
    fn wn_local_take_drop(e: *mut c_void);
}
pub fn clipboard(e: &mut Wn, key: i32) -> bool {
    let ok = unsafe { wn_local_clip(std::ptr::from_mut(e).cast(), key) != 0 };
    e.media.export = Vec::new();
    ok
}
pub fn enable_drop() {
    unsafe { wn_local_drops() }
}
pub fn take_drop(e: &mut Wn) {
    unsafe { wn_local_take_drop(std::ptr::from_mut(e).cast()) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn wn_media_file(e: &mut Wn, path: *const std::ffi::c_char) {
    if path.is_null() {
        return;
    }
    let path = unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy();
    if let Err(err) = e.attach_file(&path) {
        e.media.notice = Some(err.to_string())
    }
}

// Export an interoperable image representation for a single selected picture.
// The private fragment keeps its immutable id for a same-workspace paste.
#[unsafe(no_mangle)]
unsafe extern "C" fn wn_media_png(e: &mut Wn, n: &mut usize) -> *const u8 {
    *n = 0;
    let (a, b) = e.d.bounds();
    if a.b != b.b {
        return std::ptr::null();
    }
    let block = &e.d.blocks[a.b];
    let Some(key) = block.extras.as_ref().and_then(|ex| ex.asset.as_ref()) else {
        return std::ptr::null();
    };
    let Ok(conn) = e.media.connection() else {
        return std::ptr::null();
    };
    let Ok(png) = conn.query_row("SELECT preview FROM media WHERE id=?1", [key], |r| {
        r.get::<_, Vec<u8>>(0)
    }) else {
        return std::ptr::null();
    };
    e.media.export = png;
    *n = e.media.export.len();
    e.media.export.as_ptr()
}
