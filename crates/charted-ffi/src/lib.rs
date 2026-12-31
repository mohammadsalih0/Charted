//! Kotlin bindings for charted-core. Only the version until Android has an engine (A3).
uniffi::setup_scaffolding!();

#[uniffi::export]
pub fn charted_core_version() -> String {
    charted_core::version().to_string()
}

/// The page in a photo as x, y of its four corners (fractions of the image,
/// clockwise from top left), or empty if none stands out. Slow: call off the UI thread.
#[uniffi::export]
pub fn find_page(image: Vec<u8>) -> Vec<f32> {
    charted_core::page::find_page(&image)
        .map(|quad| quad.iter().flat_map(|&(x, y)| [x, y]).collect())
        .unwrap_or_default()
}

/// The script of the page, or empty when it cannot be told. Needs the `osd`
/// model in `tessdata_dir`. Slow: call off the UI thread.
#[uniffi::export]
pub fn detect_script(image: Vec<u8>, tessdata_dir: String) -> Result<String, FfiError> {
    #[cfg(feature = "libtess")]
    {
        let engine = charted_engine::libtess::LibTesseract::new(&tessdata_dir).map_err(failed)?;
        let page = charted_core::decode(&image).map_err(failed)?;
        Ok(engine.detect_script(&page).map_err(failed)?.unwrap_or_default())
    }
    #[cfg(not(feature = "libtess"))]
    {
        let _ = (image, tessdata_dir);
        Err(failed("built without a text recognizer"))
    }
}

/// Languages whose models must be installed before [`detect_language`].
#[uniffi::export]
pub fn detection_models(script: String) -> Vec<String> {
    charted_engine::detect::models_for(&script).iter().map(|s| s.to_string()).collect()
}

/// The language of the page, or empty when it is not clear. Reads the page
/// once, so it is slow: call off the UI thread.
#[uniffi::export]
pub fn detect_language(image: Vec<u8>, tessdata_dir: String, script: String) -> Result<String, FfiError> {
    #[cfg(feature = "libtess")]
    {
        use charted_engine::{detect, Engine};
        let models = detect::models_for(&script);
        if models.is_empty() {
            return Ok(String::new());
        }
        let engine = charted_engine::libtess::LibTesseract::new(&tessdata_dir).map_err(failed)?;
        let page = charted_core::decode(&image).map_err(failed)?;
        let lines = engine.recognize_page(&page, models).map_err(failed)?;
        let text = lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
        Ok(detect::guess(&script, &text).unwrap_or_default().to_string())
    }
    #[cfg(not(feature = "libtess"))]
    {
        let _ = (image, tessdata_dir, script);
        Err(failed("built without a text recognizer"))
    }
}

#[derive(Debug, uniffi::Error)]
#[uniffi(flat_error)]
pub enum FfiError {
    Failed(String),
}
impl std::fmt::Display for FfiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let FfiError::Failed(m) = self;
        f.write_str(m)
    }
}
impl std::error::Error for FfiError {}
fn failed(e: impl std::fmt::Display) -> FfiError {
    FfiError::Failed(e.to_string())
}

struct Dir(std::path::PathBuf);
impl charted_core::Platform for Dir {
    fn data_dir(&self) -> std::path::PathBuf {
        self.0.clone()
    }
}

#[derive(uniffi::Record)]
pub struct ScanResult {
    pub id: String,
    pub text: String,
}

/// One row of the list: the scan and the first line of its text.
#[derive(uniffi::Record)]
pub struct ScanItem {
    pub id: String,
    /// Empty until the person names the scan.
    pub title: String,
    pub preview: String,
    /// Seconds since 1970.
    pub created: i64,
    /// Codes of the languages it was read as.
    pub languages: Vec<String>,
}

/// One recognized word and where it is in the document.
#[derive(uniffi::Record)]
pub struct WordItem {
    pub page: u32,
    pub block: u32,
    pub line: u32,
    pub word: u32,
    pub text: String,
    /// The recognizer was not sure, and nobody has corrected it.
    pub unsure: bool,
    pub right_to_left: bool,
}

/// Number of open libraries; converting waits for none.
static OPEN: std::sync::Mutex<usize> = std::sync::Mutex::new(0);

fn open_count() -> std::sync::MutexGuard<'static, usize> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

fn key32(key: Vec<u8>) -> Result<[u8; 32], FfiError> {
    key.try_into().map_err(|_| failed("the key must be 32 bytes"))
}

#[uniffi::export]
pub fn library_locked(data_dir: String) -> Result<bool, FfiError> {
    let _gate = open_count();
    charted_core::is_locked(data_dir.as_ref()).map_err(failed)
}

/// Encrypts or decrypts the whole library. Slow: call off the UI thread.
#[uniffi::export]
pub fn set_library_locked(data_dir: String, key: Vec<u8>, locked: bool) -> Result<(), FfiError> {
    let key = key32(key)?;
    let gate = open_count();
    if *gate > 0 {
        return Err(failed("the library is busy"));
    }
    charted_core::set_locked(data_dir.as_ref(), key, locked).map_err(failed)
}

impl Drop for Charted {
    fn drop(&mut self) {
        *open_count() -= 1;
    }
}

#[derive(uniffi::Object)]
pub struct Charted {
    core: charted_core::Core,
}

#[uniffi::export]
impl Charted {
    #[uniffi::constructor]
    pub fn new(data_dir: String, tessdata_dir: String, key: Option<Vec<u8>>) -> Result<std::sync::Arc<Self>, FfiError> {
        #[cfg(feature = "libtess")]
        {
            let engine = charted_engine::libtess::LibTesseract::new(&tessdata_dir).map_err(failed)?;
            let key = key.map(key32).transpose()?;
            let mut gate = open_count();
            let core = charted_core::Core::open_keyed(&Dir(data_dir.into()), Box::new(engine), key).map_err(failed)?;
            *gate += 1;
            Ok(std::sync::Arc::new(Charted { core }))
        }
        #[cfg(not(feature = "libtess"))]
        {
            let _ = (data_dir, tessdata_dir, key, Dir);
            Err(failed("built without a text recognizer"))
        }
    }

    /// Recognize one image and save it as a scan. Slow: call off the UI thread.
    pub fn import_image(&self, image: Vec<u8>, languages: Vec<String>) -> Result<ScanResult, FfiError> {
        let never = std::sync::atomic::AtomicBool::new(false);
        let languages: Vec<&str> = languages.iter().map(String::as_str).collect();
        let id = self
            .core
            .import("Scan", &[image], &languages, &never, |_, _| {})
            .map_err(failed)?;
        let text = self.core.reading_text(&id).map_err(failed)?;
        Ok(ScanResult { id, text })
    }

    /// Saved or trashed scans. A query narrows the saved ones, best match first.
    pub fn scans(&self, trashed: bool, query: String) -> Result<Vec<ScanItem>, FfiError> {
        let ids = if !trashed && !query.trim().is_empty() {
            self.core.search(&query).map_err(failed)?
        } else {
            self.core.list(trashed).map_err(failed)?.into_iter().map(|s| s.id).collect()
        };
        ids.into_iter()
            .map(|id| {
                let text = self.core.reading_text(&id).map_err(failed)?;
                let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
                let title = self.core.title(&id).map_err(failed)?;
                let title = if title == "Scan" { String::new() } else { title };
                Ok(ScanItem { preview: first.chars().take(80).collect(), title, created: self.core.created_at(&id).map_err(failed)?, languages: self.core.languages(&id).map_err(failed)?, id })
            })
            .collect()
    }

    pub fn text(&self, id: String) -> Result<String, FfiError> {
        self.core.reading_text(&id).map_err(failed)
    }

    pub fn rename(&self, id: String, title: String) -> Result<(), FfiError> {
        self.core.rename(&id, &title).map_err(failed)
    }

    /// Every word in reading order, with corrections applied.
    pub fn words(&self, id: String) -> Result<Vec<WordItem>, FfiError> {
        let doc = self.core.document(&id).map_err(failed)?;
        let mut out = vec![];
        for (p, page) in doc.pages.iter().enumerate() {
            for (b, block) in page.blocks.iter().enumerate() {
                for (l, line) in block.lines.iter().enumerate() {
                    for (w, word) in line.words.iter().enumerate() {
                        let (p, b, l, w) = (p as u32, b as u32, l as u32, w as u32);
                        let text = doc.effective_word_text(p, b, l, w).unwrap_or_default();
                        out.push(WordItem {
                            page: p,
                            block: b,
                            line: l,
                            word: w,
                            unsure: word.confidence < 0.6 && text == word.text,
                            right_to_left: format!("{:?}", line.direction) == "Rtl",
                            text,
                        });
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn correct_word(&self, id: String, page: u32, block: u32, line: u32, word: u32, text: String) -> Result<(), FfiError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(failed("a word cannot be empty"));
        }
        self.core.correct_word(&id, page, block, line, word, text).map_err(failed)
    }

    pub fn retention_days(&self) -> Result<u32, FfiError> {
        self.core.retention_days().map_err(failed)
    }

    pub fn set_retention_days(&self, days: u32) -> Result<(), FfiError> {
        self.core.set_retention_days(days).map_err(failed)
    }

    pub fn page_image(&self, id: String) -> Result<Vec<u8>, FfiError> {
        self.core.page_image(&id).map_err(failed)
    }

    pub fn trash(&self, id: String) -> Result<(), FfiError> {
        self.core.trash(&id).map_err(failed)
    }

    pub fn restore(&self, id: String) -> Result<(), FfiError> {
        self.core.restore(&id).map_err(failed)
    }

    pub fn empty_trash(&self) -> Result<(), FfiError> {
        self.core.empty_trash().map_err(failed)
    }

    /// The saved scan as a searchable PDF. Slow: call off the UI thread.
    pub fn export_pdf(&self, id: String) -> Result<Vec<u8>, FfiError> {
        self.core
            .export(&id, charted_core::ExportFormat::Pdf)
            .map_err(failed)
    }
}

#[cfg(all(test, feature = "libtess"))]
mod tests {
    #[test]
    fn imports_through_the_bindings_layer() {
        let Ok(tessdata) = std::env::var("TESSDATA_DIR") else { return };
        let data = std::env::temp_dir().join(format!("charted-ffi-{}", std::process::id()));
        let app = super::Charted::new(data.to_string_lossy().into(), tessdata, None).unwrap();
        let page = include_bytes!("../../charted-engine/tests/fixtures/eng.pgm").to_vec();
        let scan = app.import_image(page, vec!["en".into()]).unwrap();
        assert!(scan.text.contains("48213"));
        assert!(app.export_pdf(scan.id).unwrap().starts_with(b"%PDF"));
        let id = app.scans(false, "48213".into()).unwrap().remove(0).id;
        let w = app.words(id.clone()).unwrap().remove(0);
        app.correct_word(id.clone(), w.page, w.block, w.line, w.word, "Zebra".into()).unwrap();
        assert!(app.text(id.clone()).unwrap().contains("Zebra"));
        assert_eq!(app.scans(false, "zebra".into()).unwrap().len(), 1);
        app.rename(id.clone(), "Water bill".into()).unwrap();
        assert_eq!(app.scans(false, String::new()).unwrap()[0].title, "Water bill");
        assert_eq!(app.retention_days().unwrap(), 30);
        app.set_retention_days(7).unwrap();
        assert_eq!(app.retention_days().unwrap(), 7);
        assert!(app.page_image(id.clone()).unwrap().starts_with(b"P5"));
        app.trash(id.clone()).unwrap();
        assert!(app.scans(false, String::new()).unwrap().is_empty());
        assert_eq!(app.scans(true, String::new()).unwrap().len(), 1);
        app.restore(id).unwrap();
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn detects_script_and_language() {
        let Ok(tessdata) = std::env::var("TESSDATA_DIR") else { return };
        if !std::path::Path::new(&tessdata).join("osd.traineddata").exists() {
            return;
        }
        let page = include_bytes!("../../charted-engine/tests/fixtures/eng.pgm").to_vec();
        let script = super::detect_script(page.clone(), tessdata.clone()).unwrap();
        println!("script: {script:?}");
        println!("language: {:?}", super::detect_language(page, tessdata, "Latin".into()).unwrap());
    }
}
