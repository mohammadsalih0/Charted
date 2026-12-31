use charted_engine::GrayImage;
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// One line of `manifest.jsonl`:
/// `{"id": "ur_01", "image": "images/ur_01.png", "text": "texts/ur_01.txt", "langs": ["ur"], "tags": ["photo"]}`
#[derive(Debug, Clone, Deserialize)]
pub struct Sample {
    pub id: String,
    pub image: String,
    pub text: String,
    pub langs: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug)]
pub enum DatasetError {
    Io(PathBuf, std::io::Error),
    Manifest { line: usize, message: String },
    Image(PathBuf, String),
}

impl std::fmt::Display for DatasetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DatasetError::Io(p, e) => write!(f, "{}: {e}", p.display()),
            DatasetError::Manifest { line, message } => {
                write!(f, "manifest.jsonl line {line}: {message}")
            }
            DatasetError::Image(p, m) => write!(f, "{}: {m}", p.display()),
        }
    }
}

impl std::error::Error for DatasetError {}

pub fn load_manifest(root: &Path) -> Result<Vec<Sample>, DatasetError> {
    let path = root.join("manifest.jsonl");
    let text = std::fs::read_to_string(&path).map_err(|e| DatasetError::Io(path.clone(), e))?;
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let s: Sample = serde_json::from_str(line).map_err(|e| DatasetError::Manifest {
            line: i + 1,
            message: e.to_string(),
        })?;
        if !seen.insert(s.id.clone()) {
            return Err(DatasetError::Manifest {
                line: i + 1,
                message: format!("duplicate id {:?}", s.id),
            });
        }
        if s.langs.is_empty() {
            return Err(DatasetError::Manifest {
                line: i + 1,
                message: "langs is empty".into(),
            });
        }
        out.push(s);
    }
    Ok(out)
}

pub fn read_reference(root: &Path, s: &Sample) -> Result<String, DatasetError> {
    let p = root.join(&s.text);
    std::fs::read_to_string(&p).map_err(|e| DatasetError::Io(p, e))
}

/// Load an image as 8-bit grayscale. PGM is read directly; PNG and JPEG through the `image` crate.
pub fn load_image(root: &Path, s: &Sample) -> Result<GrayImage, DatasetError> {
    let p = root.join(&s.image);
    let bytes = std::fs::read(&p).map_err(|e| DatasetError::Io(p.clone(), e))?;
    if bytes.starts_with(b"P5") {
        return GrayImage::from_pgm(&bytes).map_err(|e| DatasetError::Image(p, e.to_string()));
    }
    let img = image::load_from_memory(&bytes)
        .map_err(|e| DatasetError::Image(p.clone(), e.to_string()))?;
    let g = img.to_luma8();
    GrayImage::new(g.width(), g.height(), g.into_raw())
        .map_err(|e| DatasetError::Image(p, e.to_string()))
}
