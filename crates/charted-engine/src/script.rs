//! Script detection from Unicode ranges (no data files).

use charted_doc::Script;

pub fn script_of_char(c: char) -> Option<Script> {
    let u = c as u32;
    Some(match u {
        0x41..=0x5A | 0x61..=0x7A | 0xC0..=0x24F | 0x1E00..=0x1EFF => Script::Latin,
        0x400..=0x52F => Script::Cyrillic,
        0x600..=0x6FF | 0x750..=0x77F | 0x8A0..=0x8FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => {
            Script::Arabic
        }
        0x900..=0x97F => Script::Devanagari,
        0x980..=0x9FF => Script::Bengali,
        0x3040..=0x30FF => Script::Kana,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2FA1F => Script::Han,
        0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => Script::Hangul,
        0xE00..=0xE7F => Script::Thai,
        _ if c.is_alphabetic() => Script::Other,
        _ => return None,
    })
}

/// The script most letters belong to. Digits and punctuation are ignored; if there
/// are no letters the answer is `Unknown`. Ties go to the script seen first.
pub fn detect_script(text: &str) -> Script {
    let mut counts: Vec<(Script, usize)> = Vec::new();
    for s in text.chars().filter_map(script_of_char) {
        match counts.iter_mut().find(|(k, _)| *k == s) {
            Some(e) => e.1 += 1,
            None => counts.push((s, 1)),
        }
    }
    let mut best: Option<(Script, usize)> = None;
    for (s, n) in counts {
        if best.as_ref().map_or(true, |(_, b)| n > *b) {
            best = Some((s, n));
        }
    }
    best.map_or(Script::Unknown, |(s, _)| s)
}

pub fn is_rtl(script: &Script) -> bool {
    matches!(script, Script::Arabic)
}
