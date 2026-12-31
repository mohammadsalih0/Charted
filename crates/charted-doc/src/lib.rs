//! `ChartedDoc`: the one canonical, versioned document model.
//!
//! Every export derives from a `ChartedDoc` plus its corrections overlay,
//! never from raw engine output. Pages contain blocks, blocks contain lines,
//! lines contain words. All text is UTF-8 in NFC form and is stored in
//! logical (not visual) order.

pub mod geometry;

use serde::{Deserialize, Serialize};
use unicode_normalization::{is_nfc, UnicodeNormalization};

pub use geometry::{Point, Polygon};

/// Current schema version written by this crate.
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Script {
    Latin,
    Cyrillic,
    Arabic,
    Devanagari,
    Bengali,
    Han,
    Kana,
    Hangul,
    Thai,
    Other,
    Unknown,
}

impl Script {
    /// Scripts written without spaces between words.
    pub fn is_unspaced(&self) -> bool {
        matches!(self, Script::Han | Script::Kana | Script::Thai)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WordFlag {
    LowConfidence,
    EngineDisagreement,
    /// Two engines disagreed on a digit, so the word is flagged whatever the confidence.
    DigitsRule,
    Spelling,
    Inconsistent,
    Handwriting,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Alternative {
    pub text: String,
    pub confidence: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StyleHint {
    pub size: Option<f32>,
    pub bold: bool,
    pub italic: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub text: String,
    pub polygon: Polygon,
    pub confidence: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<Alternative>,
    pub script: Script,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<WordFlag>,
    /// Engines whose output agreed with this word.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub votes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<StyleHint>,
}

impl Word {
    pub fn new(text: impl Into<String>, polygon: Polygon, confidence: f32, script: Script) -> Self {
        Word {
            text: text.into().nfc().collect(),
            polygon,
            confidence,
            alternatives: vec![],
            script,
            language: None,
            flags: vec![],
            votes: vec![],
            style: None,
        }
    }

    pub fn is_flagged(&self) -> bool {
        !self.flags.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextDirection {
    Ltr,
    Rtl,
    TopToBottom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub words: Vec<Word>,
    pub polygon: Polygon,
    pub direction: TextDirection,
    /// The recognizer's original line string, kept next to the merged result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_text: Option<String>,
}

impl Line {
    /// Line text in logical order. Words are separated by a space, except
    /// between two words of a script that is written without spaces.
    pub fn text(&self) -> String {
        join_words(self.words.iter().map(|w| (w.text.as_str(), &w.script)))
    }
}

fn join_words<'a>(words: impl Iterator<Item = (&'a str, &'a Script)>) -> String {
    let mut out = String::new();
    let mut prev: Option<&Script> = None;
    for (text, script) in words {
        if let Some(p) = prev {
            if !(p.is_unspaced() && script.is_unspaced()) {
                out.push(' ');
            }
        }
        out.push_str(text);
        prev = Some(script);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    Text,
    Title,
    Header,
    Footer,
    Footnote,
    Table,
    Formula,
    Figure,
    Stamp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub row: u32,
    pub col: u32,
    #[serde(default = "one")]
    pub row_span: u32,
    #[serde(default = "one")]
    pub col_span: u32,
    pub lines: Vec<Line>,
}

fn one() -> u32 {
    1
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Table {
    pub rows: u32,
    pub cols: u32,
    pub cells: Vec<Cell>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub kind: BlockKind,
    pub polygon: Polygon,
    #[serde(default)]
    pub lines: Vec<Line>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<Table>,
    /// File name of a cropped image (figures, and formula crops).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// LaTeX for formula blocks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latex: Option<String>,
}

impl Block {
    pub fn text_block(kind: BlockKind, polygon: Polygon, lines: Vec<Line>) -> Self {
        Block {
            kind,
            polygon,
            lines,
            table: None,
            image: None,
            latex: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub index: u32,
    pub width: u32,
    pub height: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dpi: Option<u32>,
    /// Rotation applied to reach upright text: 0, 90, 180 or 270.
    #[serde(default)]
    pub orientation_degrees: u16,
    /// File name of the cleaned page image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadingOrder {
    Ltr,
    Rtl,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessingMode {
    Best,
    LimitedResources,
}

/// A person's correction, stored as an overlay so recognizer output is never lost.
/// Addresses a word in a text block (`blocks[block].lines[line].words[word]`).
/// Corrections inside table cells are not supported yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Correction {
    pub page: u32,
    pub block: u32,
    pub line: u32,
    pub word: u32,
    pub original: String,
    pub corrected: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartedDoc {
    pub schema_version: u32,
    pub id: String,
    #[serde(default)]
    pub detected_languages: Vec<String>,
    pub reading_order: ReadingOrder,
    pub processing_mode: ProcessingMode,
    pub model_manifest_version: String,
    pub pages: Vec<Page>,
    #[serde(default)]
    pub corrections: Vec<Correction>,
}

#[derive(Debug)]
pub enum DocError {
    Json(serde_json::Error),
    NotAnObject,
    BadVersion,
    /// The file was written by a newer Charted than this one.
    FutureVersion {
        found: u32,
        supported: u32,
    },
    Invalid(String),
}

impl std::fmt::Display for DocError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DocError::Json(e) => write!(f, "document is not valid JSON: {e}"),
            DocError::NotAnObject => write!(f, "document must be a JSON object"),
            DocError::BadVersion => write!(f, "document has no usable schema_version"),
            DocError::FutureVersion { found, supported } => write!(
                f,
                "document uses schema version {found}, this app supports up to {supported}"
            ),
            DocError::Invalid(m) => write!(f, "invalid document: {m}"),
        }
    }
}

impl std::error::Error for DocError {}

impl From<serde_json::Error> for DocError {
    fn from(e: serde_json::Error) -> Self {
        DocError::Json(e)
    }
}

/// One step per schema version: `MIGRATIONS[n]` upgrades version `n + 1` to `n + 2`.
/// Version 1 is the first schema, so the list is empty. Adding schema version N
/// means appending the function that upgrades N-1 to N, in the same change.
type Migration = fn(serde_json::Value) -> Result<serde_json::Value, DocError>;
const MIGRATIONS: &[Migration] = &[];

/// Upgrade a parsed document to the current schema version.
pub fn migrate(mut value: serde_json::Value) -> Result<serde_json::Value, DocError> {
    debug_assert_eq!(MIGRATIONS.len() as u32 + 1, SCHEMA_VERSION);
    let obj = value.as_object().ok_or(DocError::NotAnObject)?;
    let mut version = obj
        .get("schema_version")
        .and_then(|v| v.as_u64())
        .filter(|v| *v >= 1 && *v <= u32::MAX as u64)
        .ok_or(DocError::BadVersion)? as u32;
    if version > SCHEMA_VERSION {
        return Err(DocError::FutureVersion {
            found: version,
            supported: SCHEMA_VERSION,
        });
    }
    while version < SCHEMA_VERSION {
        value = MIGRATIONS[(version - 1) as usize](value)?;
        version += 1;
        value["schema_version"] = serde_json::Value::from(version);
    }
    Ok(value)
}

impl ChartedDoc {
    pub fn new(
        id: impl Into<String>,
        mode: ProcessingMode,
        manifest_version: impl Into<String>,
    ) -> Self {
        ChartedDoc {
            schema_version: SCHEMA_VERSION,
            id: id.into(),
            detected_languages: vec![],
            reading_order: ReadingOrder::Ltr,
            processing_mode: mode,
            model_manifest_version: manifest_version.into(),
            pages: vec![],
            corrections: vec![],
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("ChartedDoc always serializes")
    }

    /// Parse, migrate to the current schema, and validate.
    pub fn from_json(s: &str) -> Result<Self, DocError> {
        let value: serde_json::Value = serde_json::from_str(s)?;
        let doc: ChartedDoc = serde_json::from_value(migrate(value)?)?;
        doc.validate()?;
        Ok(doc)
    }

    /// Checks invariants: NFC text, confidences in [0, 1], consistent page indices,
    /// and corrections that point at real words.
    pub fn validate(&self) -> Result<(), DocError> {
        let bad = |m: String| Err(DocError::Invalid(m));
        for (pi, page) in self.pages.iter().enumerate() {
            if page.index as usize != pi {
                return bad(format!("page {pi} has index {}", page.index));
            }
            for (bi, block) in page.blocks.iter().enumerate() {
                for (li, line) in block.lines.iter().enumerate() {
                    for (wi, w) in line.words.iter().enumerate() {
                        if !is_nfc(&w.text) {
                            return bad(format!("word p{pi} b{bi} l{li} w{wi} is not NFC"));
                        }
                        if !(0.0..=1.0).contains(&w.confidence) || w.confidence.is_nan() {
                            return bad(format!(
                                "word p{pi} b{bi} l{li} w{wi} confidence out of range"
                            ));
                        }
                    }
                }
            }
        }
        for c in &self.corrections {
            if self.word_at(c.page, c.block, c.line, c.word).is_none() {
                return bad(format!(
                    "correction points at missing word p{} b{} l{} w{}",
                    c.page, c.block, c.line, c.word
                ));
            }
            if !is_nfc(&c.corrected) {
                return bad("correction text is not NFC".into());
            }
        }
        Ok(())
    }

    fn word_at(&self, page: u32, block: u32, line: u32, word: u32) -> Option<&Word> {
        self.pages
            .get(page as usize)?
            .blocks
            .get(block as usize)?
            .lines
            .get(line as usize)?
            .words
            .get(word as usize)
    }

    /// Record a correction. If the same word was corrected before, the earlier
    /// correction is replaced but `original` stays the recognizer's text.
    pub fn correct_word(
        &mut self,
        page: u32,
        block: u32,
        line: u32,
        word: u32,
        corrected: &str,
    ) -> Result<(), DocError> {
        let original = self
            .word_at(page, block, line, word)
            .ok_or_else(|| DocError::Invalid("no such word".into()))?
            .text
            .clone();
        let corrected: String = corrected.nfc().collect();
        self.corrections
            .retain(|c| !(c.page == page && c.block == block && c.line == line && c.word == word));
        if corrected != original {
            self.corrections.push(Correction {
                page,
                block,
                line,
                word,
                original,
                corrected,
            });
        }
        Ok(())
    }

    fn corrected_text(
        &self,
        page: u32,
        block: u32,
        line: u32,
        word: u32,
        fallback: &str,
    ) -> String {
        self.corrections
            .iter()
            .rev()
            .find(|c| c.page == page && c.block == block && c.line == line && c.word == word)
            .map(|c| c.corrected.clone())
            .unwrap_or_else(|| fallback.to_string())
    }

    /// Text of one word with the corrections overlay applied.
    pub fn effective_word_text(
        &self,
        page: u32,
        block: u32,
        line: u32,
        word: u32,
    ) -> Option<String> {
        let w = self.word_at(page, block, line, word)?;
        Some(self.corrected_text(page, block, line, word, &w.text))
    }

    /// Text of a line with the corrections overlay applied.
    pub fn effective_line_text(&self, page: u32, block: u32, line: u32) -> Option<String> {
        let l = self
            .pages
            .get(page as usize)?
            .blocks
            .get(block as usize)?
            .lines
            .get(line as usize)?;
        let texts: Vec<String> = l
            .words
            .iter()
            .enumerate()
            .map(|(wi, w)| self.corrected_text(page, block, line, wi as u32, &w.text))
            .collect();
        Some(join_words(
            texts
                .iter()
                .map(String::as_str)
                .zip(l.words.iter().map(|w| &w.script)),
        ))
    }

    /// Plain text of one page (corrections applied), one line per text line.
    /// Table cell text is included after the table's own position, cell by cell.
    pub fn page_text(&self, page: u32) -> Option<String> {
        let p = self.pages.get(page as usize)?;
        let mut out: Vec<String> = Vec::new();
        for (bi, block) in p.blocks.iter().enumerate() {
            for li in 0..block.lines.len() {
                if let Some(t) = self.effective_line_text(page, bi as u32, li as u32) {
                    out.push(t);
                }
            }
            if let Some(table) = &block.table {
                for cell in &table.cells {
                    for line in &cell.lines {
                        out.push(line.text());
                    }
                }
            }
        }
        Some(out.join("\n"))
    }

    /// Whole-document text, pages separated by a blank line.
    pub fn full_text(&self) -> String {
        (0..self.pages.len() as u32)
            .filter_map(|i| self.page_text(i))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// All words still flagged for review, as (page, block, line, word), skipping corrected ones.
    pub fn flagged_words(&self) -> Vec<(u32, u32, u32, u32)> {
        let mut out = vec![];
        for (pi, p) in self.pages.iter().enumerate() {
            for (bi, b) in p.blocks.iter().enumerate() {
                for (li, l) in b.lines.iter().enumerate() {
                    for (wi, w) in l.words.iter().enumerate() {
                        let key = (pi as u32, bi as u32, li as u32, wi as u32);
                        let corrected = self
                            .corrections
                            .iter()
                            .any(|c| (c.page, c.block, c.line, c.word) == key);
                        if w.is_flagged() && !corrected {
                            out.push(key);
                        }
                    }
                }
            }
        }
        out
    }
}

/// Normalize any string to the form stored in documents.
pub fn nfc(s: &str) -> String {
    s.nfc().collect()
}

#[cfg(test)]
mod tests;
