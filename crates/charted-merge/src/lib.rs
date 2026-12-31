//! Merging of recognizer output. Pure code: no models, no I/O, deterministic.
//!
//! Pipeline for one text line:
//! 1. [`group_by_overlap`] groups candidate strings from different engines by
//!    line-polygon overlap (IoU above 0.5).
//! 2. [`merge_line`] aligns the candidates character by character, votes with
//!    per-engine weights, applies the digits rule, and reports a combined
//!    confidence. At 0.9 or more the line is accepted; below that it is disputed.
//! 3. [`check_evidence`] vets whatever an adjudicator returns for a disputed
//!    line: every character it changed must appear in some engine's output or
//!    n-best list, otherwise it is rejected (this blocks hallucinated text).

pub mod align;
mod evidence;
mod group;
mod merge;

pub use evidence::{check_evidence, EvidenceVerdict, Violation};
pub use group::{group_by_overlap, LineHypothesis, DEFAULT_GROUP_IOU};
pub use merge::{merge_line, EngineWeights, MergeConfig, MergeResult, MergedWord};

use unicode_normalization::UnicodeNormalization;

/// One engine's reading of one line.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub engine: String,
    pub text: String,
    /// Calibrated confidence for the whole line, 0 to 1.
    pub confidence: f32,
    /// Optional calibrated confidence per character of `text` (after NFC).
    pub char_confidences: Option<Vec<f32>>,
    /// Alternative full-line readings from the engine's n-best list.
    pub nbest: Vec<String>,
}

impl Candidate {
    pub fn new(engine: &str, text: &str, confidence: f32) -> Self {
        Candidate {
            engine: engine.to_string(),
            text: text.to_string(),
            confidence,
            char_confidences: None,
            nbest: vec![],
        }
    }

    pub fn with_nbest(mut self, nbest: &[&str]) -> Self {
        self.nbest = nbest.iter().map(|s| s.to_string()).collect();
        self
    }

    pub fn with_char_confidences(mut self, c: Vec<f32>) -> Self {
        self.char_confidences = Some(c);
        self
    }
}

pub(crate) fn nfc_chars(s: &str) -> Vec<char> {
    s.nfc().collect()
}

/// Decimal digits in the scripts Charted certifies, plus ASCII and fullwidth.
pub fn is_decimal_digit(c: char) -> bool {
    matches!(c,
        '0'..='9'
        | '\u{0660}'..='\u{0669}' // Arabic-Indic
        | '\u{06F0}'..='\u{06F9}' // Persian / Urdu
        | '\u{0966}'..='\u{096F}' // Devanagari
        | '\u{09E6}'..='\u{09EF}' // Bengali
        | '\u{0E50}'..='\u{0E59}' // Thai
        | '\u{FF10}'..='\u{FF19}' // fullwidth
    )
}

#[cfg(test)]
mod tests;
