//! Tesseract through its C API, for systems that cannot start the program.
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_uchar, c_void};

use crate::tesseract::{arabic_only, parse_tsv, restore_arabic};
use crate::{lang, Engine, EngineError, EngineInfo, EngineKind, EngineLine, GrayImage, Result};

#[link(name = "tesseract")]
extern "C" {
    fn TessVersion() -> *const c_char;
    fn TessBaseAPICreate() -> *mut c_void;
    fn TessBaseAPIInit3(api: *mut c_void, datapath: *const c_char, language: *const c_char) -> c_int;
    fn TessBaseAPISetPageSegMode(api: *mut c_void, mode: c_int);
    fn TessBaseAPISetImage(api: *mut c_void, data: *const c_uchar, w: c_int, h: c_int, bpp: c_int, bpl: c_int);
    fn TessBaseAPIGetTsvText(api: *mut c_void, page: c_int) -> *mut c_char;
    fn TessDeleteText(text: *const c_char);
    fn TessBaseAPISetVariable(api: *mut c_void, name: *const c_char, value: *const c_char) -> c_int;
    fn TessBaseAPIDetectOrientationScript(
        api: *mut c_void,
        orient_deg: *mut c_int,
        orient_conf: *mut f32,
        script_name: *mut *const c_char,
        script_conf: *mut f32,
    ) -> c_int;
    fn TessBaseAPIDelete(api: *mut c_void);
}

const HEADER: &str =
    "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n";

/// Owns one handle and frees it on every return path.
struct Api(*mut c_void);
impl Drop for Api {
    fn drop(&mut self) {
        unsafe { TessBaseAPIDelete(self.0) }
    }
}

pub struct LibTesseract {
    tessdata: CString,
}

impl LibTesseract {
    /// `tessdata` is the folder holding the `.traineddata` files.
    pub fn new(tessdata: &str) -> Result<Self> {
        let tessdata = CString::new(tessdata)
            .map_err(|_| EngineError::Unavailable("bad tessdata path".into()))?;
        Ok(LibTesseract { tessdata })
    }
}

impl Engine for LibTesseract {
    fn info(&self) -> EngineInfo {
        let version = unsafe { CStr::from_ptr(TessVersion()) }.to_string_lossy().into_owned();
        EngineInfo { name: "tesseract".into(), version, license: "Apache-2.0", kind: EngineKind::Page }
    }

    fn languages(&self) -> Result<Vec<String>> {
        let dir = self.tessdata.to_string_lossy().into_owned();
        Ok(std::fs::read_dir(dir)?
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter_map(|n| n.strip_suffix(".traineddata").and_then(lang::charted_code))
            .map(String::from)
            .collect())
    }

    fn recognize_page(&self, image: &GrayImage, languages: &[&str]) -> Result<Vec<EngineLine>> {
        let lines = self.read(image, languages)?;
        Ok(match arabic_only(languages) {
            Some(only) => restore_arabic(lines, &self.read(image, &only)?),
            None => lines,
        })
    }
}

impl LibTesseract {
    /// The script most of the page is in, by Tesseract's name for it. Needs
    /// `osd.traineddata`. `None` when the page gives too little to tell.
    pub fn detect_script(&self, image: &GrayImage) -> Result<Option<String>> {
        let fail = |m: &str| EngineError::Unavailable(m.to_string());
        if image.is_blank() {
            return Ok(None);
        }
        let w = c_int::try_from(image.width).map_err(|_| fail("image too large"))?;
        let h = c_int::try_from(image.height).map_err(|_| fail("image too large"))?;
        unsafe {
            let api = Api(TessBaseAPICreate());
            if TessBaseAPIInit3(api.0, self.tessdata.as_ptr(), c"osd".as_ptr()) != 0 {
                return Err(fail("Tesseract could not load script detection"));
            }
            TessBaseAPISetPageSegMode(api.0, 0);
            // The default, 50, gives no answer on a receipt or a short note.
            TessBaseAPISetVariable(api.0, c"min_characters_to_try".as_ptr(), c"10".as_ptr());
            TessBaseAPISetImage(api.0, image.data.as_ptr(), w, h, 1, w);
            let (mut degrees, mut turn_sure, mut script_sure) = (0, 0.0, 0.0);
            let mut name: *const c_char = std::ptr::null();
            let found = TessBaseAPIDetectOrientationScript(api.0, &mut degrees, &mut turn_sure, &mut name, &mut script_sure);
            // The name belongs to the handle, so it is copied before `api` drops.
            Ok((found != 0 && !name.is_null()).then(|| CStr::from_ptr(name).to_string_lossy().into_owned()))
        }
    }

    /// One pass with the given languages loaded together.
    fn read(&self, image: &GrayImage, languages: &[&str]) -> Result<Vec<EngineLine>> {
        let fail = |m: &str| EngineError::Unavailable(m.to_string());
        let codes = languages
            .iter()
            .map(|l| lang::tesseract_code(l).ok_or_else(|| fail(&format!("no model for {l}"))))
            .collect::<Result<Vec<_>>>()?;
        if codes.is_empty() {
            return Err(fail("no language chosen"));
        }
        let model = CString::new(codes.join("+")).map_err(|_| fail("bad language"))?;
        if image.is_blank() {
            return Ok(vec![]);
        }
        let too_big = |_| fail("image too large");
        let w = c_int::try_from(image.width).map_err(too_big)?;
        let h = c_int::try_from(image.height).map_err(too_big)?;
        let pgm = image.to_pgm(); // the pixels are the last width * height bytes
        let pixels = &pgm[pgm.len() - image.width as usize * image.height as usize..];
        unsafe {
            let api = Api(TessBaseAPICreate());
            if TessBaseAPIInit3(api.0, self.tessdata.as_ptr(), model.as_ptr()) != 0 {
                return Err(fail("Tesseract could not load the language models"));
            }
            TessBaseAPISetPageSegMode(api.0, 3);
            TessBaseAPISetImage(api.0, pixels.as_ptr(), w, h, 1, w);
            let text = TessBaseAPIGetTsvText(api.0, 0);
            if text.is_null() {
                return Err(fail("Tesseract returned nothing"));
            }
            let tsv = format!("{HEADER}{}", CStr::from_ptr(text).to_string_lossy());
            TessDeleteText(text);
            parse_tsv(&tsv)
        }
    }
}
