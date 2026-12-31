//! Scoring, ported from the bake-off kit's `metrics.py`.

use charted_engine::script::script_of_char;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use unicode_normalization::UnicodeNormalization;

/// Edit distance over any sequence (characters for CER, words for WER).
pub fn lev<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    let (a, b) = if a.len() < b.len() { (b, a) } else { (a, b) };
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = Vec::with_capacity(b.len() + 1);
        cur.push(i + 1);
        for (j, cb) in b.iter().enumerate() {
            cur.push(
                (prev[j + 1] + 1)
                    .min(cur[j] + 1)
                    .min(prev[j] + usize::from(ca != cb)),
            );
        }
        prev = cur;
    }
    prev[b.len()]
}

fn is_bidi_mark(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// NFC, no direction marks (ZWNJ is kept: it is meaningful in Persian), whitespace
/// collapsed to single spaces, trimmed.
pub fn norm(s: &str) -> String {
    let cleaned: String = s.nfc().filter(|c| !is_bidi_mark(*c)).collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Value of a decimal digit in the scripts Charted certifies, else None.
pub fn digit_value(c: char) -> Option<u32> {
    const STARTS: [u32; 7] = [0x30, 0x660, 0x6F0, 0x966, 0x9E6, 0xE50, 0xFF10];
    let u = c as u32;
    STARTS
        .iter()
        .find(|&&s| u >= s && u < s + 10)
        .map(|s| u - s)
}

fn digits(s: &str) -> String {
    s.chars()
        .filter_map(digit_value)
        .map(|d| char::from_digit(d, 10).unwrap())
        .collect()
}

fn script_name(c: char) -> Option<String> {
    script_of_char(c).map(|s| format!("{s:?}").to_uppercase())
}

fn mixed_latin_cyrillic_words(text: &str) -> usize {
    text.split(' ')
        .filter(|tok| {
            let sc: Vec<Option<String>> = tok.chars().map(script_name).collect();
            sc.iter().any(|s| s.as_deref() == Some("LATIN"))
                && sc.iter().any(|s| s.as_deref() == Some("CYRILLIC"))
        })
        .count()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metrics {
    pub ref_chars: usize,
    /// Character error rate on normalized text (lower is better).
    pub cer: f64,
    /// CER ignoring spaces: use for Chinese, Japanese, Thai.
    pub cer_nospace: f64,
    pub wer: f64,
    /// Digit error rate; `None` when the reference has no digits.
    pub digit_cer: Option<f64>,
    /// Output length over reference length; far from 1 means missing or invented text.
    pub len_ratio: f64,
    /// Words that mix Latin and Cyrillic letters in the output but not in the reference.
    pub homoglyph_words: usize,
    pub scripts: BTreeMap<String, usize>,
}

pub fn score(reference: &str, hypothesis: &str) -> Metrics {
    let (r, h) = (norm(reference), norm(hypothesis));
    let (rc, hc): (Vec<char>, Vec<char>) = (r.chars().collect(), h.chars().collect());
    let rn: Vec<char> = rc.iter().copied().filter(|c| *c != ' ').collect();
    let hn: Vec<char> = hc.iter().copied().filter(|c| *c != ' ').collect();
    let (rd, hd): (Vec<char>, Vec<char>) =
        (digits(&r).chars().collect(), digits(&h).chars().collect());
    let rw: Vec<&str> = if r.is_empty() {
        vec![]
    } else {
        r.split(' ').collect()
    };
    let hw: Vec<&str> = if h.is_empty() {
        vec![]
    } else {
        h.split(' ').collect()
    };
    let mut scripts = BTreeMap::new();
    for s in r.chars().filter_map(script_name) {
        *scripts.entry(s).or_insert(0) += 1;
    }
    Metrics {
        ref_chars: rc.len(),
        cer: lev(&rc, &hc) as f64 / rc.len().max(1) as f64,
        cer_nospace: lev(&rn, &hn) as f64 / rn.len().max(1) as f64,
        wer: lev(&rw, &hw) as f64 / rw.len().max(1) as f64,
        digit_cer: if rd.is_empty() {
            None
        } else {
            Some(lev(&rd, &hd) as f64 / rd.len() as f64)
        },
        len_ratio: hc.len() as f64 / rc.len().max(1) as f64,
        homoglyph_words: mixed_latin_cyrillic_words(&h)
            .saturating_sub(mixed_latin_cyrillic_words(&r)),
        scripts,
    }
}
