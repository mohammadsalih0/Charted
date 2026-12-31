use crate::{EngineError, Result};

/// 8-bit grayscale image, row-major, 0 = black.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrayImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

const MAX_PIXELS: u64 = 400_000_000;

impl GrayImage {
    pub fn new(width: u32, height: u32, data: Vec<u8>) -> Result<Self> {
        let n = width as u64 * height as u64;
        if width == 0 || height == 0 {
            return Err(EngineError::BadImage("image has no pixels".into()));
        }
        if n > MAX_PIXELS {
            return Err(EngineError::BadImage("image is too large".into()));
        }
        if data.len() as u64 != n {
            return Err(EngineError::BadImage(format!(
                "expected {n} bytes, got {}",
                data.len()
            )));
        }
        Ok(GrayImage {
            width,
            height,
            data,
        })
    }

    /// True when the image has no usable contrast (a blank page or crop). Engines
    /// can invent text from nothing, so callers skip them for blank input.
    pub fn is_blank(&self) -> bool {
        let (mut lo, mut hi) = (255u8, 0u8);
        for &p in &self.data {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        hi.saturating_sub(lo) < 40
    }

    /// Binary PGM ("P5", 8-bit): the simplest format every engine reads.
    pub fn to_pgm(&self) -> Vec<u8> {
        let mut out = format!("P5\n{} {}\n255\n", self.width, self.height).into_bytes();
        out.extend_from_slice(&self.data);
        out
    }

    pub fn from_pgm(bytes: &[u8]) -> Result<Self> {
        let bad = |m: &str| EngineError::BadImage(m.to_string());
        let mut pos = 0usize;
        let token = |pos: &mut usize| -> Option<String> {
            loop {
                while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
                    *pos += 1;
                }
                if *pos < bytes.len() && bytes[*pos] == b'#' {
                    while *pos < bytes.len() && bytes[*pos] != b'\n' {
                        *pos += 1;
                    }
                } else {
                    break;
                }
            }
            let start = *pos;
            while *pos < bytes.len() && !bytes[*pos].is_ascii_whitespace() {
                *pos += 1;
            }
            if start == *pos {
                None
            } else {
                Some(String::from_utf8_lossy(&bytes[start..*pos]).into_owned())
            }
        };
        if token(&mut pos).as_deref() != Some("P5") {
            return Err(bad("not a binary PGM (P5)"));
        }
        let num = |pos: &mut usize| -> Result<u32> {
            token(pos)
                .and_then(|t| t.parse().ok())
                .ok_or_else(|| bad("bad PGM header"))
        };
        let (w, h, max) = (num(&mut pos)?, num(&mut pos)?, num(&mut pos)?);
        if max != 255 {
            return Err(bad("only 8-bit PGM is supported"));
        }
        pos += 1; // exactly one whitespace byte after maxval
        let n = w as u64 * h as u64;
        if pos > bytes.len() || (bytes.len() - pos) as u64 != n {
            return Err(bad("PGM pixel data has the wrong length"));
        }
        GrayImage::new(w, h, bytes[pos..].to_vec())
    }
}
