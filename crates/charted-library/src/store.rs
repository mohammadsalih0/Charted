use crate::files::{check_name, secure_remove_dir, write_atomic};
use crate::vault::{self, Key};
use crate::{Error, Result};
use charted_doc::ChartedDoc;
use rusqlite::{params, Connection, OptionalExtension};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const DEFAULT_RETENTION_DAYS: i64 = 30;
const DB_VERSION: i64 = 2;
const SECONDS_PER_DAY: i64 = 86_400;

/// Opaque handle for a scan. The UI never sees file paths.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScanId(pub String);

impl std::fmt::Display for ScanId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;
pub type IdGenerator = Arc<dyn Fn() -> Result<String> + Send + Sync>;

pub struct Options {
    /// Seconds since the Unix epoch. Injected so tests are deterministic.
    pub clock: Clock,
    pub id_generator: IdGenerator,
    pub retention_days: i64,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            clock: Arc::new(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0)
            }),
            id_generator: Arc::new(random_uuid),
            retention_days: DEFAULT_RETENTION_DAYS,
        }
    }
}

fn random_uuid() -> Result<String> {
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b).map_err(|e| Error::Random(e.to_string()))?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Original,
    Page,
    Export,
}

impl FileKind {
    fn dir(self) -> &'static str {
        match self {
            FileKind::Original => "original",
            FileKind::Page => "pages",
            FileKind::Export => "exports",
        }
    }
}

pub struct NewFile<'a> {
    pub kind: FileKind,
    pub name: &'a str,
    pub bytes: &'a [u8],
}

pub struct NewScan<'a> {
    pub title: &'a str,
    pub doc: &'a ChartedDoc,
    pub files: Vec<NewFile<'a>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScanInfo {
    pub id: ScanId,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub page_count: u32,
    pub languages: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListFilter {
    Active,
    Trashed,
}

pub struct Library {
    conn: Connection,
    key: Option<Key>,
    root: PathBuf,
    opts: Options,
}

const SCHEMA_V1: &str = "
CREATE TABLE scans (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    page_count INTEGER NOT NULL,
    languages TEXT NOT NULL
);
CREATE INDEX scans_deleted ON scans(deleted_at, updated_at);
CREATE TABLE pages (
    id INTEGER PRIMARY KEY,
    scan_id TEXT NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
    page INTEGER NOT NULL,
    text TEXT NOT NULL,
    UNIQUE (scan_id, page)
);
CREATE TABLE exports (
    scan_id TEXT NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    format TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (scan_id, name)
);
CREATE TABLE tags (
    scan_id TEXT NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
    tag TEXT NOT NULL,
    PRIMARY KEY (scan_id, tag)
);
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE VIRTUAL TABLE page_fts USING fts5(
    text, content='pages', content_rowid='id', tokenize='unicode61 remove_diacritics 0');
CREATE VIRTUAL TABLE page_tri USING fts5(
    text, content='pages', content_rowid='id', tokenize='trigram');

CREATE TRIGGER pages_ai AFTER INSERT ON pages BEGIN
    INSERT INTO page_fts(rowid, text) VALUES (new.id, new.text);
    INSERT INTO page_tri(rowid, text) VALUES (new.id, new.text);
END;
CREATE TRIGGER pages_ad AFTER DELETE ON pages BEGIN
    INSERT INTO page_fts(page_fts, rowid, text) VALUES ('delete', old.id, old.text);
    INSERT INTO page_tri(page_tri, rowid, text) VALUES ('delete', old.id, old.text);
END;
";

/// Version 2: word search ignores accents on Latin letters ("ano" finds "año").
/// The stored text is unchanged; only the index is rebuilt.
const SCHEMA_V2: &str = "
DROP TABLE page_fts;
CREATE VIRTUAL TABLE page_fts USING fts5(
    text, content='pages', content_rowid='id', tokenize='unicode61 remove_diacritics 2');
INSERT INTO page_fts(page_fts) VALUES ('rebuild');
";

impl Library {
    pub fn open(root: &Path) -> Result<Library> {
        Self::open_with(root, Options::default())
    }

    pub fn open_with(root: &Path, opts: Options) -> Result<Library> {
        Self::open_keyed(root, opts, None)
    }

    /// With a key, the database and every file are encrypted. The key must match
    /// what [`crate::convert`] last set.
    pub fn open_keyed(root: &Path, opts: Options, key: Option<Key>) -> Result<Library> {
        vault::recover(root)?;
        fs::create_dir_all(root.join("scans"))?;
        let conn = Connection::open(root.join("library.db"))?;
        if let Some(key) = &key {
            conn.pragma_update(None, "key", vault::sql_key(key))?;
        }
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > DB_VERSION {
            return Err(Error::FutureSchema(version));
        }
        if version < 1 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(SCHEMA_V1)?;
            tx.pragma_update(None, "user_version", 1)?;
            tx.commit()?;
        }
        if version < 2 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(SCHEMA_V2)?;
            tx.pragma_update(None, "user_version", 2)?;
            tx.commit()?;
        }
        Ok(Library {
            conn,
            key,
            root: root.to_path_buf(),
            opts,
        })
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    fn now(&self) -> i64 {
        (self.opts.clock)()
    }

    fn save(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        match &self.key {
            Some(key) => write_atomic(path, &vault::seal(key, bytes)?),
            None => write_atomic(path, bytes),
        }
    }

    fn load(&self, path: &Path) -> Result<Vec<u8>> {
        let bytes = fs::read(path)?;
        match &self.key {
            Some(key) => vault::unseal(key, &bytes),
            None => Ok(bytes),
        }
    }

    fn scan_dir(&self, id: &ScanId) -> PathBuf {
        self.root.join("scans").join(&id.0)
    }

    /// Create a scan: files first, then one database transaction. If the
    /// transaction fails the folder is removed again.
    pub fn create_scan(&mut self, new: NewScan<'_>) -> Result<ScanId> {
        new.doc.validate()?;
        for f in &new.files {
            check_name(f.name)?;
        }
        let id = ScanId((self.opts.id_generator)()?);
        check_name(&id.0)?;
        let dir = self.scan_dir(&id);
        if dir.exists() {
            // Never touch (or clean up) a folder this call did not create.
            return Err(Error::Io(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!("scan folder {} already exists", id.0),
            )));
        }
        let result = (|| -> Result<()> {
            for sub in ["original", "pages", "exports"] {
                fs::create_dir_all(dir.join(sub))?;
            }
            for f in &new.files {
                self.save(&dir.join(f.kind.dir()).join(f.name), f.bytes)?;
            }
            self.save(&dir.join("doc.json"), new.doc.to_json().as_bytes())?;
            let now = self.now();
            let tx = self.conn.unchecked_transaction()?;
            tx.execute(
                "INSERT INTO scans (id, title, created_at, updated_at, deleted_at, page_count, languages)
                 VALUES (?1, ?2, ?3, ?3, NULL, ?4, ?5)",
                params![id.0, new.title, now, new.doc.pages.len() as i64, new.doc.detected_languages.join(",")],
            )?;
            index_pages(&tx, &id, new.doc)?;
            for f in new.files.iter().filter(|f| f.kind == FileKind::Export) {
                tx.execute(
                    "INSERT INTO exports (scan_id, name, format, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![id.0, f.name, extension(f.name), now],
                )?;
            }
            tx.commit()?;
            Ok(())
        })();
        if let Err(e) = result {
            let _ = fs::remove_dir_all(&dir);
            return Err(e);
        }
        Ok(id)
    }

    pub fn get(&self, id: &ScanId) -> Result<ScanInfo> {
        self.conn
            .query_row(
                "SELECT id, title, created_at, updated_at, deleted_at, page_count, languages FROM scans WHERE id = ?1",
                params![id.0],
                row_to_info,
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(id.0.clone()))
    }

    /// Newest first (most recently updated).
    pub fn list(&self, filter: ListFilter) -> Result<Vec<ScanInfo>> {
        let cond = match filter {
            ListFilter::Active => "deleted_at IS NULL",
            ListFilter::Trashed => "deleted_at IS NOT NULL",
        };
        let sql = format!(
            "SELECT id, title, created_at, updated_at, deleted_at, page_count, languages
             FROM scans WHERE {cond} ORDER BY updated_at DESC, id"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], row_to_info)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn load_doc(&self, id: &ScanId) -> Result<ChartedDoc> {
        self.get(id)?;
        let bytes = self.load(&self.scan_dir(id).join("doc.json"))?;
        let text = String::from_utf8(bytes).map_err(|_| vault::unreadable())?;
        Ok(ChartedDoc::from_json(&text)?)
    }

    /// Save an edited document (for example after corrections) and refresh the search index.
    pub fn update_doc(&mut self, id: &ScanId, doc: &ChartedDoc) -> Result<()> {
        self.get(id)?;
        doc.validate()?;
        self.save(
            &self.scan_dir(id).join("doc.json"),
            doc.to_json().as_bytes(),
        )?;
        let now = self.now();
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM pages WHERE scan_id = ?1", params![id.0])?;
        index_pages(&tx, id, doc)?;
        tx.execute(
            "UPDATE scans SET updated_at = ?2, page_count = ?3, languages = ?4 WHERE id = ?1",
            params![
                id.0,
                now,
                doc.pages.len() as i64,
                doc.detected_languages.join(",")
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn rename(&mut self, id: &ScanId, title: &str) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE scans SET title = ?2, updated_at = ?3 WHERE id = ?1",
            params![id.0, title, self.now()],
        )?;
        if n == 0 {
            return Err(Error::NotFound(id.0.clone()));
        }
        Ok(())
    }

    pub fn read_file(&self, id: &ScanId, kind: FileKind, name: &str) -> Result<Vec<u8>> {
        check_name(name)?;
        self.get(id)?;
        self.load(&self.scan_dir(id).join(kind.dir()).join(name))
    }

    /// Store a generated export next to the scan and record it.
    pub fn add_export(&mut self, id: &ScanId, name: &str, bytes: &[u8]) -> Result<()> {
        check_name(name)?;
        self.get(id)?;
        self.save(&self.scan_dir(id).join("exports").join(name), bytes)?;
        self.conn.execute(
            "INSERT INTO exports (scan_id, name, format, created_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(scan_id, name) DO UPDATE SET created_at = excluded.created_at",
            params![id.0, name, extension(name), self.now()],
        )?;
        Ok(())
    }

    pub fn list_exports(&self, id: &ScanId) -> Result<Vec<String>> {
        self.get(id)?;
        let mut stmt = self
            .conn
            .prepare("SELECT name FROM exports WHERE scan_id = ?1 ORDER BY created_at, name")?;
        let rows = stmt.query_map(params![id.0], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn set_tags(&mut self, id: &ScanId, tags: &[&str]) -> Result<()> {
        self.get(id)?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM tags WHERE scan_id = ?1", params![id.0])?;
        for t in tags {
            tx.execute(
                "INSERT OR IGNORE INTO tags (scan_id, tag) VALUES (?1, ?2)",
                params![id.0, t],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn tags(&self, id: &ScanId) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT tag FROM tags WHERE scan_id = ?1 ORDER BY tag")?;
        let rows = stmt.query_map(params![id.0], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn set_setting(&mut self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Move to Recently deleted. Files stay until purge.
    pub fn trash(&mut self, id: &ScanId) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE scans SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
            params![id.0, self.now()],
        )?;
        if n == 0 {
            self.get(id)?; // NotFound if missing; already trashed is a no-op
        }
        Ok(())
    }

    pub fn restore(&mut self, id: &ScanId) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE scans SET deleted_at = NULL WHERE id = ?1",
            params![id.0],
        )?;
        if n == 0 {
            return Err(Error::NotFound(id.0.clone()));
        }
        Ok(())
    }

    /// Permanently remove one scan (database rows, then files, overwritten first).
    pub fn delete_permanently(&mut self, id: &ScanId) -> Result<()> {
        self.get(id)?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM pages WHERE scan_id = ?1", params![id.0])?;
        tx.execute("DELETE FROM scans WHERE id = ?1", params![id.0])?;
        tx.commit()?;
        secure_remove_dir(&self.scan_dir(id))
    }

    /// The person's choice, never longer than the default.
    pub fn retention_days(&self) -> Result<i64> {
        Ok(self
            .setting("retention_days")?
            .and_then(|v| v.parse().ok())
            .filter(|d| (1..=self.opts.retention_days).contains(d))
            .unwrap_or(self.opts.retention_days))
    }

    /// Purge scans that have been in the trash longer than the retention period.
    pub fn purge_expired(&mut self) -> Result<usize> {
        let cutoff = self.now() - self.retention_days()? * SECONDS_PER_DAY;
        let ids = self.trashed_ids(Some(cutoff))?;
        for id in &ids {
            self.delete_permanently(id)?;
        }
        Ok(ids.len())
    }

    pub fn empty_trash(&mut self) -> Result<usize> {
        let ids = self.trashed_ids(None)?;
        for id in &ids {
            self.delete_permanently(id)?;
        }
        Ok(ids.len())
    }

    fn trashed_ids(&self, deleted_at_or_before: Option<i64>) -> Result<Vec<ScanId>> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM scans WHERE deleted_at IS NOT NULL AND deleted_at <= ?1 ORDER BY id",
        )?;
        let rows = stmt.query_map(params![deleted_at_or_before.unwrap_or(i64::MAX)], |r| {
            Ok(ScanId(r.get(0)?))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

fn row_to_info(r: &rusqlite::Row<'_>) -> rusqlite::Result<ScanInfo> {
    let langs: String = r.get(6)?;
    Ok(ScanInfo {
        id: ScanId(r.get(0)?),
        title: r.get(1)?,
        created_at: r.get(2)?,
        updated_at: r.get(3)?,
        deleted_at: r.get(4)?,
        page_count: r.get::<_, i64>(5)? as u32,
        languages: langs
            .split(',')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect(),
    })
}

fn index_pages(tx: &rusqlite::Transaction<'_>, id: &ScanId, doc: &ChartedDoc) -> Result<()> {
    for i in 0..doc.pages.len() as u32 {
        let text = doc.page_text(i).unwrap_or_default();
        tx.execute(
            "INSERT INTO pages (scan_id, page, text) VALUES (?1, ?2, ?3)",
            params![id.0, i as i64, text],
        )?;
    }
    Ok(())
}

fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

#[cfg(test)]
impl Library {
    /// Test hook: make the next generated id a fixed value.
    pub(crate) fn opts_id_generator_for_test(&mut self, id: &str) {
        let id = id.to_string();
        self.opts.id_generator = Arc::new(move || Ok(id.clone()));
    }
}
