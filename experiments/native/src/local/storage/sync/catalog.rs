// Portable, derivable page metadata. IDs are run-length encoded so a clean
// fifty-thousand-block source needs a single range, not fifty thousand rows.
use super::*;
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize)]
struct PageIndex {
    path: String,
    hash: String,
    starts: Vec<(usize, u64)>,
}
#[derive(Serialize, Deserialize)]
struct Catalog {
    version: u32,
    tree: Tree,
    pages: BTreeMap<Id, PageIndex>,
    media: BTreeMap<String, (String, String)>,
}
fn invalid() -> Error {
    Error::new(
        io::ErrorKind::InvalidData,
        "笔记目录和页面索引不匹配，请先完成同步或使用完整备份",
    )
}
fn db_err(e: rusqlite::Error) -> Error {
    Error::other(e)
}
fn referenced(b: &Block, keys: &mut HashSet<String>) {
    if let Some(k) = b.extras.as_ref().and_then(|x| x.asset.as_ref()) {
        keys.insert(k.clone());
    }
    for cell in &b.cells {
        if let Some(children) = &cell.content {
            for item in children.iter() {
                referenced(item, keys)
            }
        }
    }
}
fn ids(con: &Connection, id: Id, keys: &mut HashSet<String>) -> io::Result<Vec<(usize, u64)>> {
    let (order,base,data):(Vec<u8>,Option<Id>,Option<Vec<u8>>)=con.query_row(
        "SELECT layout,m.root,s.data FROM docs d LEFT JOIN md_pages m ON m.page=d.page LEFT JOIN sync_ids s ON m.root=s.root WHERE d.page=?",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(db_err)?;
    let mut q = con
        .prepare("SELECT slot,data FROM blocks WHERE page=? ORDER BY slot")
        .map_err(db_err)?;
    let mut rows = q.query([id]).map_err(db_err)?;
    let mut row = rows.next().map_err(db_err)?;
    let mut starts = vec![];
    let mut next = None;
    for (i, slot) in order.as_chunks::<4>().0.iter().enumerate() {
        let uid = if row.is_some_and(|r| r.get::<_, usize>(0).ok() == Some(i)) {
            let v: Block = serde_json::from_slice(
                row.unwrap()
                    .get_ref(1)
                    .map_err(db_err)?
                    .as_blob()
                    .map_err(Error::other)?,
            )?;
            referenced(&v, keys);
            row = rows.next().map_err(db_err)?;
            v.uid
        } else if let Some(root) = base {
            let at = (u32::from_le_bytes(*slot) & !TAG) as usize;
            if let Some(bytes) = &data {
                u64::from_le_bytes(
                    bytes
                        .get(at * 8..at * 8 + 8)
                        .ok_or_else(invalid)?
                        .try_into()
                        .unwrap(),
                )
            } else {
                (1 << 63) | ((root as u64) << 32) | (at as u64 + 1)
            }
        } else {
            0
        };
        if Some(uid) != next {
            starts.push((i, uid))
        }
        next = Some(if uid == 0 { 0 } else { uid.wrapping_add(1) });
    }
    Ok(starts)
}
pub(super) fn write(con: &Connection, dir: &Path, tree: Tree, rev: i64) -> io::Result<()> {
    let tx = con.unchecked_transaction().map_err(db_err)?;
    let latest: i64 = con
        .query_row("SELECT revision FROM workspace WHERE id=1", [], |r| {
            r.get(0)
        })
        .map_err(db_err)?;
    if rev != latest {
        return Ok(());
    }
    let mut pages = BTreeMap::new();
    let mut keys: HashSet<_> = tree
        .pages
        .iter()
        .filter(|page| !tree.hidden(page.id) && markdown::asset_key(&page.cover))
        .map(|page| page.cover.clone())
        .collect();
    let live: HashSet<_> = tree
        .pages
        .iter()
        .filter(|page| !tree.hidden(page.id))
        .map(|p| p.id)
        .collect();
    let mut q=con.prepare("SELECT page,path,hash FROM sync_files WHERE path IS NOT NULL AND hash!='' AND dirty=0 AND hold=''").map_err(db_err)?;
    let mut rows = q.query([]).map_err(db_err)?;
    while let Some(r) = rows.next().map_err(db_err)? {
        let id = r.get(0).map_err(db_err)?;
        if !live.contains(&id) {
            continue;
        }
        pages.insert(
            id,
            PageIndex {
                path: r
                    .get::<_, String>(1)
                    .map_err(db_err)?
                    .replace(std::path::MAIN_SEPARATOR, "/"),
                hash: r.get(2).map_err(db_err)?,
                starts: ids(con, id, &mut keys)?,
            },
        );
    }
    let mut media = BTreeMap::new();
    // Only export referenced originals. The media table can contain unused
    // images left by canceled pastes and deleted pages.
    let folder = dir.join("assets");
    if folder.try_exists()? {
        safe_dir(&folder)?;
        for entry in fs::read_dir(&folder)? {
            let path = entry?.path();
            if let Some(key) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.strip_prefix("wn-"))
                .filter(|k| markdown::asset_key(k))
            {
                keys.insert(key.to_string());
            }
        }
    }
    let mut assets = con.prepare("SELECT id FROM media").map_err(db_err)?;
    let mut file_rows = assets.query([]).map_err(db_err)?;
    while let Some(r) = file_rows.next().map_err(db_err)? {
        let key: String = r.get(0).map_err(db_err)?;
        if !markdown::asset_key(&key) {
            return Err(invalid());
        }
        if !keys.contains(&key) {
            continue;
        }
        let mut q = con
            .prepare("SELECT original FROM media WHERE id=?")
            .map_err(db_err)?;
        let mut stream = q.query([&key]).map_err(db_err)?;
        let bytes = stream
            .next()
            .map_err(db_err)?
            .ok_or_else(invalid)?
            .get_ref(0)
            .map_err(db_err)?
            .as_blob()
            .map_err(Error::other)?;
        let ext = markdown::image_ext(bytes).ok_or_else(invalid)?;
        let folder = rich::folder(dir, "assets")?;
        let path = folder.join(format!("wn-{key}.{ext}"));
        let sha = digest(bytes);
        if path.try_exists()? {
            if hash(&path)? != sha {
                return Err(Error::other("外部图片已修改，保留原件"));
            }
        } else {
            let mut tmp = tempfile::NamedTempFile::new_in(&folder)?;
            tmp.write_all(bytes)?;
            tmp.as_file().sync_all()?;
            tmp.persist_noclobber(&path).map_err(|e| e.error)?;
            sync_dir(&folder)?;
        }
        media.insert(key, (ext.into(), sha));
    }
    drop(tx);
    let mut tree = tree;
    tree.pages.retain(|p| live.contains(&p.id));
    let data = serde_json::to_vec(&Catalog {
        version: 1,
        tree,
        pages,
        media,
    })?;
    let folder = rich::folder(dir, ".witchnotion")?;
    let dest = folder.join("catalog.json");
    if dest.try_exists()? && hash(&dest)? == digest(&data) {
        return Ok(());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(&folder)?;
    tmp.write_all(&data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(&dest).map_err(|e| e.error)?;
    sync_dir(&folder)
}
pub(in crate::local::storage) fn rebuild(dir: &Path) -> io::Result<()> {
    let root = dir.join("Notes").canonicalize()?;
    let meta = root.join(".witchnotion");
    safe_dir(&meta)?;
    let path = meta.join("catalog.json");
    regular(&path)?;
    let manifest: Catalog = serde_json::from_reader(io::BufReader::new(File::open(path)?))?;
    if manifest.version != 1 || !manifest.tree.validate() {
        return Err(invalid());
    }
    let (mut db, _) = Database::open_mode(dir, false)?;
    let tx = db.con.transaction().map_err(db_err)?;
    tx.execute_batch("DELETE FROM sync_files; DELETE FROM blocks; DELETE FROM docs;DELETE FROM md_pages;DELETE FROM md_source; DELETE FROM sync_ids;").map_err(db_err)?;
    for (key, (ext, sha)) in manifest.media {
        if !markdown::asset_key(&key) || !markdown::safe_ext(&ext) {
            return Err(invalid());
        }
        let path = resolve(&root, &format!("assets/wn-{key}.{ext}"))?;
        if hash(&path)? != sha {
            return Err(invalid());
        }
        let original = fs::read(path)?;
        let preview = crate::local::media::preview(&original)?;
        tx.execute(
            "INSERT INTO media VALUES(?,?,?)",
            params![key, original, preview],
        )
        .map_err(db_err)?;
    }
    let history = rich::folder(dir, "SyncHistory")?;
    for page in &manifest.tree.pages {
        let entry = manifest.pages.get(&page.id).ok_or_else(invalid)?;
        let path = resolve(&root, &entry.path)?;
        if hash(&path)? != entry.hash {
            return Err(invalid());
        }
        let mut base = Base::open(&path, page.id)?;
        let (overlay, changed) = rich::read(&root, &base)?;
        if changed {
            return Err(invalid());
        }
        let mut out = Vec::with_capacity(base.len());
        let mut starts = entry.starts.iter().peekable();
        let mut next = 0;
        for i in 0..base.len() {
            if let Some((_, id)) = starts.next_if(|(n, _)| *n == i) {
                next = *id
            }
            out.push(if next == 0 { base.uid(i) } else { next });
            if next > 0 {
                next = next.wrapping_add(1)
            }
        }
        if starts.next().is_some() {
            return Err(invalid());
        }
        Arc::get_mut(&mut base).unwrap().ids = out;
        put_md(&tx, &base)?;
        for (slot, data) in overlay {
            tx.execute(
                "INSERT INTO blocks VALUES(?,?,?)",
                params![page.id, slot, data],
            )
            .map_err(db_err)?;
        }
        let name = entry.path.replace('/', std::path::MAIN_SEPARATOR_STR);
        tx.execute(
            "UPDATE sync_files SET path=?,hash=?,title=?,dirty=0 WHERE page=?",
            params![name, entry.hash, page.name, page.id],
        )
        .map_err(db_err)?;
        retain(&history, &path, &entry.hash)?;
    }
    Database::write_md_tree(&tx, &manifest.tree, db.version)?;
    tx.commit().map_err(db_err)
}
