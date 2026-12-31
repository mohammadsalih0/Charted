//! The `Engine` trait: every recognizer sits behind it, so models can be swapped
//! without touching the rest of Charted. Adapters turn an engine's native output
//! into [`EngineLine`]s; [`convert`] turns those into merge candidates and
//! document lines.

mod convert;
pub mod detect;
mod image;
pub mod lang;
pub mod script;
pub mod tesseract;
#[cfg(feature = "libtess")]
pub mod libtess;

pub use convert::{to_candidate, to_doc_line, to_doc_page, to_hypothesis};
pub use image::GrayImage;

use charted_doc::{Polygon, TextDirection};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineKind {
    /// Finds lines itself (detection plus recognition).
    Page,
    /// Reads one already-cropped line.
    Line,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineInfo {
    /// Stable id used in votes, weights and the corrections log (for example "tesseract").
    pub name: String,
    pub version: String,
    pub license: &'static str,
    pub kind: EngineKind,
}

#[derive(Debug)]
pub enum EngineError {
    /// The engine itself is not installed or could not be started.
    Unavailable(String),
    /// A Charted language code the engine cannot read right now (not mapped, or model not installed).
    LanguageUnavailable(String),
    /// The engine ran and failed.
    Failed {
        code: Option<i32>,
        stderr: String,
    },
    /// The engine ran but its output could not be understood.
    BadOutput(String),
    /// The engine does not offer this operation.
    Unsupported(&'static str),
    BadImage(String),
    Io(std::io::Error),
}

pub type Result<T> = std::result::Result<T, EngineError>;

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineError::Unavailable(m) => write!(f, "engine not available: {m}"),
            EngineError::LanguageUnavailable(l) => {
                write!(f, "language {l:?} is not available in this engine")
            }
            EngineError::Failed { code, stderr } => {
                write!(f, "engine failed (exit {code:?}): {stderr}")
            }
            EngineError::BadOutput(m) => write!(f, "could not understand engine output: {m}"),
            EngineError::Unsupported(m) => write!(f, "not supported by this engine: {m}"),
            EngineError::BadImage(m) => write!(f, "bad image: {m}"),
            EngineError::Io(e) => write!(f, "i/o error: {e}"),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<std::io::Error> for EngineError {
    fn from(e: std::io::Error) -> Self {
        EngineError::Io(e)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EngineWord {
    pub text: String,
    /// Pixel coordinates in the image given to the engine.
    pub polygon: Polygon,
    /// Raw engine confidence scaled to 0..=1. Not calibrated: calibration (per
    /// engine and script) happens later, from measured data.
    pub confidence: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EngineLine {
    pub polygon: Polygon,
    /// Line text in logical order.
    pub text: String,
    pub confidence: f32,
    pub words: Vec<EngineWord>,
    pub direction: TextDirection,
    /// Lines with the same number belong to one paragraph; `None` if the engine cannot say.
    pub paragraph: Option<u32>,
    /// Per character of `text`, when the engine can say.
    pub char_confidences: Option<Vec<f32>>,
    /// Alternative readings of the whole line, best first.
    pub nbest: Vec<String>,
}

pub trait Engine: Send + Sync {
    fn info(&self) -> EngineInfo;

    /// Charted language codes (BCP-47 style, e.g. "en", "ar", "zh") this engine can read now.
    fn languages(&self) -> Result<Vec<String>>;

    /// Detect and read all lines on a page, in the engine's reading order.
    fn recognize_page(&self, image: &GrayImage, languages: &[&str]) -> Result<Vec<EngineLine>> {
        let _ = (image, languages);
        Err(EngineError::Unsupported("recognize_page"))
    }

    /// Read a single cropped line.
    fn recognize_line(&self, image: &GrayImage, languages: &[&str]) -> Result<EngineLine> {
        let _ = (image, languages);
        Err(EngineError::Unsupported("recognize_line"))
    }
}

#[cfg(test)]
mod tests;
