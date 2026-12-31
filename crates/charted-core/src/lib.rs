//! The one interface the user interfaces (Android, later Linux) talk to.
//! Scans are named by opaque ids; callers never see paths inside the library.

pub mod page;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use charted_doc::{ChartedDoc, ProcessingMode};
use charted_engine::{to_doc_page, Engine, GrayImage};
use charted_library::{FileKind, Library, ListFilter, NewFile, NewScan, ScanId};

/// What the host system supplies. Kept thin until more is needed.
pub trait Platform: Send + Sync {
    /// Private directory for the library.
    fn data_dir(&self) -> PathBuf;
}

#[derive(Debug)]
pub enum CoreError {
    BadImage(String),
    Recognition(String),
    Storage(String),
    Cancelled,
    Invalid(String),
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for CoreError {}

pub type Result<T> = std::result::Result<T, CoreError>;

fn storage(e: impl std::fmt::Display) -> CoreError {
    CoreError::Storage(e.to_string())
}

#[derive(Debug, Clone, Copy)]
pub enum ExportFormat {
    Text,
    Markdown,
    Docx,
    /// Page images with an invisible text layer.
    Pdf,
}

#[derive(Debug, Clone)]
pub struct Summary {
    pub id: String,
    pub title: String,
    pub pages: u32,
}

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub struct Core {
    library: Mutex<Library>,
    engine: Box<dyn Engine + Send + Sync>,
}

/// Whether the library in `dir` is locked.
pub fn is_locked(dir: &std::path::Path) -> Result<bool> {
    charted_library::is_encrypted(dir).map_err(storage)
}

/// Encrypts the library with `key`, or decrypts it. Nothing may have it open.
pub fn set_locked(dir: &std::path::Path, key: [u8; 32], locked: bool) -> Result<()> {
    if is_locked(dir)? == locked {
        return Ok(());
    }
    let (from, to) = if locked { (None, Some(key)) } else { (Some(key), None) };
    charted_library::convert(dir, from, to).map_err(storage)
}

impl Core {
    pub fn open(platform: &dyn Platform, engine: Box<dyn Engine + Send + Sync>) -> Result<Core> {
        Self::open_keyed(platform, engine, None)
    }

    /// `key` is used only if the library on disk is locked.
    pub fn open_keyed(platform: &dyn Platform, engine: Box<dyn Engine + Send + Sync>, key: Option<[u8; 32]>) -> Result<Core> {
        let dir = platform.data_dir();
        let key = if charted_library::is_encrypted(&dir).map_err(storage)? { key } else { None };
        let mut library = Library::open_keyed(&dir, Default::default(), key).map_err(storage)?;
        // Scans left in the trash past the retention period go for good.
        library.purge_expired().map_err(storage)?;
        Ok(Core { library: Mutex::new(library), engine })
    }

    fn lib(&self) -> MutexGuard<'_, Library> {
        // SQLite transactions roll back on panic, so a poisoned lock is still usable.
        self.library.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Recognize PNG, JPEG or PGM pages and save them as one scan.
    /// `progress(done, total)` runs after each page; `cancel` is checked between pages.
    /// Note: the original bytes are stored unchanged under `original/`.
    pub fn import(
        &self,
        title: &str,
        images: &[Vec<u8>],
        languages: &[&str],
        cancel: &AtomicBool,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<String> {
        if images.is_empty() {
            return Err(CoreError::Invalid("no pages".into()));
        }
        let engine = self.engine.info().name.to_string();
        let mut doc = ChartedDoc::new("pending", ProcessingMode::Best, "unmeasured");
        doc.detected_languages = languages.iter().map(|s| s.to_string()).collect();
        for (i, bytes) in images.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err(CoreError::Cancelled);
            }
            let page = decode(bytes)?;
            // Blank pages never reach an engine (it would invent text).
            let lines = if page.is_blank() {
                vec![]
            } else {
                self.engine
                    .recognize_page(&page, languages)
                    .map_err(|e| CoreError::Recognition(e.to_string()))?
            };
            doc.pages.push(to_doc_page(&engine, i as u32, page.width, page.height, &lines));
            progress(i + 1, images.len());
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(CoreError::Cancelled);
        }
        let names: Vec<String> = (1..=images.len()).map(|n| format!("page-{n}")).collect();
        let files = names
            .iter()
            .zip(images)
            .map(|(name, bytes)| NewFile { kind: FileKind::Original, name, bytes })
            .collect();
        let mut lib = self.lib();
        let id = lib.create_scan(NewScan { title, doc: &doc, files }).map_err(storage)?;
        doc.id = id.0.clone();
        lib.update_doc(&id, &doc).map_err(storage)?;
        Ok(id.0)
    }

    pub fn list(&self, trashed: bool) -> Result<Vec<Summary>> {
        let filter = if trashed { ListFilter::Trashed } else { ListFilter::Active };
        let scans = self.lib().list(filter).map_err(storage)?;
        Ok(scans
            .into_iter()
            .map(|s| Summary { id: s.id.0, title: s.title, pages: s.page_count })
            .collect())
    }

    /// Ids of matching scans, best first, without repeats.
    pub fn search(&self, query: &str) -> Result<Vec<String>> {
        let mut ids: Vec<String> = vec![];
        for hit in self.lib().search(query, 100).map_err(storage)? {
            if !ids.contains(&hit.scan_id.0) {
                ids.push(hit.scan_id.0);
            }
        }
        Ok(ids)
    }

    pub fn document(&self, id: &str) -> Result<ChartedDoc> {
        self.lib().load_doc(&ScanId(id.into())).map_err(storage)
    }

    pub fn correct_word(&self, id: &str, page: u32, block: u32, line: u32, word: u32, text: &str) -> Result<()> {
        let id = ScanId(id.into());
        let mut lib = self.lib(); // held across load and save so no edit is lost
        let mut doc = lib.load_doc(&id).map_err(storage)?;
        doc.correct_word(page, block, line, word, text)
            .map_err(|e| CoreError::Invalid(e.to_string()))?;
        lib.update_doc(&id, &doc).map_err(storage)
    }

    /// Recognized text with lines joined into paragraphs, for the screen and clipboard.
    pub fn reading_text(&self, id: &str) -> Result<String> {
        Ok(charted_export::to_reading_text(&self.document(id)?))
    }

    /// PDF decodes every stored page at once; long scans need streaming later.
    pub fn export(&self, id: &str, format: ExportFormat) -> Result<Vec<u8>> {
        let doc = self.document(id)?;
        Ok(match format {
            ExportFormat::Text => charted_export::to_txt(&doc).into(),
            ExportFormat::Markdown => charted_export::to_markdown(&doc).into(),
            ExportFormat::Pdf => {
                let pages = (1..=doc.pages.len())
                    .map(|n| {
                        let name = format!("page-{n}");
                        let bytes = self.lib().read_file(&ScanId(id.into()), FileKind::Original, &name).map_err(storage)?;
                        decode(&bytes)
                    })
                    .collect::<Result<Vec<_>>>()?;
                charted_export::to_pdf(&doc, &pages, &Default::default()).map_err(storage)?
            }
            ExportFormat::Docx => charted_export::to_docx(&doc, "Scan").map_err(storage)?,
        })
    }

    /// An empty title goes back to the default.
    pub fn rename(&self, id: &str, title: &str) -> Result<()> {
        let title = title.trim();
        let title = if title.is_empty() { "Scan" } else { title };
        self.lib().rename(&ScanId(id.into()), title).map_err(storage)
    }

    pub fn languages(&self, id: &str) -> Result<Vec<String>> {
        Ok(self.lib().get(&ScanId(id.into())).map_err(storage)?.languages)
    }

    /// Seconds since 1970.
    pub fn created_at(&self, id: &str) -> Result<i64> {
        Ok(self.lib().get(&ScanId(id.into())).map_err(storage)?.created_at)
    }

    pub fn title(&self, id: &str) -> Result<String> {
        Ok(self.lib().get(&ScanId(id.into())).map_err(storage)?.title)
    }

    pub fn retention_days(&self) -> Result<u32> {
        Ok(self.lib().retention_days().map_err(storage)? as u32)
    }

    /// Takes effect the next time the library opens.
    pub fn set_retention_days(&self, days: u32) -> Result<()> {
        self.lib().set_setting("retention_days", &days.to_string()).map_err(storage)
    }

    /// The first page's picture as it was imported.
    pub fn page_image(&self, id: &str) -> Result<Vec<u8>> {
        self.lib().read_file(&ScanId(id.into()), FileKind::Original, "page-1").map_err(storage)
    }

    pub fn trash(&self, id: &str) -> Result<()> {
        self.lib().trash(&ScanId(id.into())).map_err(storage)
    }

    pub fn empty_trash(&self) -> Result<()> {
        self.lib().empty_trash().map(|_| ()).map_err(storage)
    }

    pub fn restore(&self, id: &str) -> Result<()> {
        self.lib().restore(&ScanId(id.into())).map_err(storage)
    }
}

pub fn decode(bytes: &[u8]) -> Result<GrayImage> {
    let bad = |e: &dyn std::fmt::Display| CoreError::BadImage(e.to_string());
    if bytes.starts_with(b"P5") {
        return GrayImage::from_pgm(bytes).map_err(|e| bad(&e));
    }
    let img = image::load_from_memory(bytes).map_err(|e| bad(&e))?.to_luma8();
    let (w, h) = img.dimensions();
    GrayImage::new(w, h, img.into_raw()).map_err(|e| bad(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use charted_engine::{EngineError, EngineInfo, EngineLine};

    struct Dir(PathBuf);
    impl Platform for Dir {
        fn data_dir(&self) -> PathBuf {
            self.0.clone()
        }
    }
    struct Silent;
    impl Engine for Silent {
        fn info(&self) -> EngineInfo {
            charted_engine::tesseract::Tesseract::new("unused").info()
        }
        fn languages(&self) -> std::result::Result<Vec<String>, EngineError> {
            Ok(vec![])
        }
        fn recognize_page(&self, _: &GrayImage, _: &[&str]) -> std::result::Result<Vec<EngineLine>, EngineError> {
            Ok(vec![])
        }
    }

    #[test]
    fn import_list_trash_and_cancel() {
        let tmp = tempfile::tempdir().unwrap();
        let core = Core::open(&Dir(tmp.path().into()), Box::new(Silent)).unwrap();
        let page = vec![b"P5\n2 2\n255\n\x00\xff\x00\xff".to_vec()];
        let go = AtomicBool::new(false);
        let id = core.import("A", &page, &["en"], &go, |_, _| {}).unwrap();
        assert_eq!(core.document(&id).unwrap().id, id);
        assert_eq!(core.list(false).unwrap().len(), 1);
        core.trash(&id).unwrap();
        assert_eq!(core.list(true).unwrap().len(), 1);
        core.restore(&id).unwrap();
        assert!(core.export(&id, ExportFormat::Pdf).unwrap().starts_with(b"%PDF"));
        go.store(true, Ordering::Relaxed);
        assert!(matches!(core.import("B", &page, &["en"], &go, |_, _| {}), Err(CoreError::Cancelled)));
        assert_eq!(core.list(false).unwrap().len(), 1);
    }
}
