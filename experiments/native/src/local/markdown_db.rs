// Part -1 is the packed span table. Other parts are the original bytes.
// Bases are immutable and may be shared by pages duplicated inside WitchNotion.
const MARKDOWN_SCHEMA:&str="CREATE TABLE md_source(root INTEGER NOT NULL,part INTEGER NOT NULL,bytes BLOB NOT NULL,PRIMARY KEY(root,part)) WITHOUT ROWID;
CREATE TABLE md_pages(page INTEGER PRIMARY KEY REFERENCES docs(page) ON DELETE CASCADE,root INTEGER NOT NULL);";
const PART: usize = 65536;
fn put_source(tx: &rusqlite::Transaction<'_>, base: &Base) -> io::Result<()> {
    #[cfg(feature = "mdsync")]
    if !base.ids.is_empty() {
        let data: Vec<u8> = base.ids.iter().flat_map(|id| id.to_le_bytes()).collect();
        tx.execute("INSERT INTO sync_ids VALUES(?1,?2)", params![base.id, data])
            .map_err(Error::other)?;
    }
    let mut insert = tx
        .prepare("INSERT INTO md_source VALUES(?1,?2,?3)")
        .map_err(Error::other)?;
    insert
        .execute(params![base.id, -1, base.index()])
        .map_err(Error::other)?;
    for (i, bytes) in base.bytes().chunks(PART).enumerate() {
        insert
            .execute(params![base.id, i, bytes])
            .map_err(Error::other)?;
    }
    Ok(())
}
fn put_md(tx: &rusqlite::Transaction<'_>, base: &Base) -> io::Result<()> {
    put_source(tx, base)?;
    let layout: Vec<u8> = (0..base.len() as u32)
        .flat_map(|i| (i | TAG).to_le_bytes())
        .collect();
    tx.execute("INSERT INTO docs VALUES(?1,?2)", params![base.id, layout])
        .map_err(Error::other)?;
    #[cfg(feature = "mdsync")]
    sync::outbox(tx, base.id, None)?;
    tx.execute("INSERT INTO md_pages VALUES(?1,?1)", [base.id])
        .map_err(Error::other)?;
    Ok(())
}
impl Database {
    fn md_base(con: &Connection, page: Id) -> io::Result<Option<Arc<Base>>> {
        let Some(id) = con
            .query_row("SELECT root FROM md_pages WHERE page=?1", [page], |r| {
                r.get::<_, Id>(0)
            })
            .optional()
            .map_err(Error::other)?
        else {
            return Ok(None);
        };
        let index: Vec<u8> = con
            .query_row(
                "SELECT bytes FROM md_source WHERE root=?1 AND part=-1 AND length(bytes)<=2400000",
                [id],
                |r| r.get(0),
            )
            .map_err(Error::other)?;
        let mut file = tempfile::tempfile()?;
        file.write_all(&[0])?;
        let mut stmt = con
            .prepare("SELECT part,bytes FROM md_source WHERE root=?1 AND part>=0 ORDER BY part")
            .map_err(Error::other)?;
        let mut rows = stmt.query([id]).map_err(Error::other)?;
        let mut n = 0;
        while let Some(row) = rows.next().map_err(Error::other)? {
            let bytes = row
                .get_ref(1)
                .map_err(Error::other)?
                .as_blob()
                .map_err(Error::other)?;
            if row.get::<_, usize>(0).map_err(Error::other)? != n || bytes.len() > PART || n >= 1024
            {
                return Err(Error::other("Markdown 快照分片异常"));
            }
            file.write_all(bytes)?;
            n += 1;
        }
        let base = Base::stored(file, id, index)?;
        #[cfg(feature = "mdsync")]
        if let Some(data) = con
            .query_row("SELECT data FROM sync_ids WHERE root=?1", [id], |r| {
                r.get::<_, Vec<u8>>(0)
            })
            .optional()
            .map_err(Error::other)?
        {
            if data.len() != base.len() * 8 {
                return Err(Error::other("同步块标识表损坏"));
            }
            let mut base = base;
            Arc::get_mut(&mut base).unwrap().ids = data
                .as_chunks::<8>()
                .0
                .iter()
                .map(|&x| u64::from_le_bytes(x))
                .collect();
            return Ok(Some(base));
        }
        Ok(Some(base))
    }
    fn write_md_tree(tx: &rusqlite::Transaction<'_>, tree: &Tree, version: i64) -> io::Result<()> {
        if !tree.validate()
            || tx
                .execute(
                    "UPDATE workspace SET revision=revision+1,tree=?1 WHERE id=1 AND revision=?2",
                    params![serde_json::to_vec(tree)?, version],
                )
                .map_err(Error::other)?
                != 1
        {
            return Err(Error::other("工作空间版本不匹配"));
        }
        Ok(())
    }
    fn seed_markdown(&mut self, files: Vec<PathBuf>) -> io::Result<Tree> {
        let mut tree = Tree::empty();
        let tx = self.con.transaction().map_err(Error::other)?;
        for path in files {
            #[cfg(feature = "mdsync")]
            if path.extension().is_some_and(|x| x == "wnsample") {
                let rows: Vec<Block> = serde_json::from_reader(File::open(&path)?)?;
                if rows.is_empty() || !rows.iter().all(crate::rich::valid) {
                    return Err(Error::other("示例结构错误"));
                }
                let id = tree.add(0, path.file_stem().unwrap().to_string_lossy().into_owned());
                tree.edit(id).icon = "🌿".into();
                let order = vec![255u8; rows.len() * 4];
                tx.execute("INSERT INTO docs VALUES(?,?)", params![id, order])
                    .map_err(Error::other)?;
                for (slot, row) in rows.iter().enumerate() {
                    tx.execute(
                        "INSERT INTO blocks VALUES(?,?,?)",
                        params![id, slot, serde_json::to_vec(row)?],
                    )
                    .map_err(Error::other)?;
                }
                sync::outbox(&tx, id, None)?;
                continue;
            }
            let id = tree.add(0, super::md::title(&path)?);
            let base = Base::open(&path, id)?;
            put_md(&tx, &base)?;
        }
        Self::write_md_tree(&tx, &tree, self.version)?;
        tx.commit().map_err(Error::other)?;
        self.version += 1;
        Ok(tree)
    }
    fn import_md(&mut self, mut tree: Tree, path: PathBuf) -> io::Result<(Tree, Snapshot, usize)> {
        let id = tree.add(0, super::md::title(&path)?);
        let base = Base::open(&path, id)?;
        let count = base.opaque_count();
        #[cfg(feature = "mdsync")]
        let rows = sync::rich::read(path.parent().unwrap_or(Path::new(".")), &base)?
            .0
            .into_iter()
            .collect::<Vec<_>>();
        #[cfg(not(feature = "mdsync"))]
        let rows: Vec<(usize, Vec<u8>)> = vec![];
        // Commit the new page atomically. The prior active page stays current
        // until the UI accepts the result, including if the app closes early.
        let tx = self.con.transaction().map_err(Error::other)?;
        put_md(&tx, &base)?;
        for (slot, bytes) in &rows {
            tx.execute("INSERT INTO blocks VALUES(?,?,?)", params![id, slot, bytes])
                .map_err(Error::other)?;
        }
        Self::write_md_tree(&tx, &tree, self.version)?;
        tx.commit().map_err(Error::other)?;
        self.version += 1;
        let order = (0..base.len() as u32)
            .flat_map(|i| (i | TAG).to_le_bytes())
            .collect();
        Ok((
            tree,
            Snapshot {
                order,
                rows,
                base: Some(base),
            },
            count,
        ))
    }
}
pub(super) enum MdReply {
    Imported(Tree, Snapshot, usize),
    Exported(PathBuf),
}
impl Storage {
    pub(super) fn md_job(
        &self,
        tree: Tree,
        path: PathBuf,
        export: bool,
    ) -> Receiver<io::Result<MdReply>> {
        self.job(move |db| {
            if export {
                let blocks = db.load(tree.active)?.blocks()?;
                #[cfg(feature = "mdsync")]
                sync::export_assets(&db.con, &blocks, &path)?;
                #[cfg(feature = "mdsync")]
                sync::rich::publish(
                    &mut { blocks },
                    &path,
                    path.parent().unwrap_or(Path::new(".")),
                )?;
                #[cfg(not(feature = "mdsync"))]
                markdown::export_copy(&blocks, &path)?;
                Ok(MdReply::Exported(path))
            } else {
                let (tree, snapshot, raw) = db.import_md(tree, path)?;
                Ok(MdReply::Imported(tree, snapshot, raw))
            }
        })
    }
}
