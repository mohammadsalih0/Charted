//! Charted's language codes and how Tesseract names them.

/// The 20 certified languages (Charted codes).
pub const CERTIFIED: &[&str] = &[
    "ar", "fa", "ur", "en", "es", "ru", "pt", "qu", "gn", "ht", "zh", "hi", "bn", "ja", "ko", "fr",
    "de", "tr", "vi", "th",
];

/// Tesseract model name for a Charted code. `None` when Tesseract has no
/// standard model (Guarani).
pub fn tesseract_code(code: &str) -> Option<&'static str> {
    Some(match code {
        "en" => "eng",
        "ar" => "ara",
        "fa" => "fas",
        "ur" => "urd",
        "es" => "spa",
        "ru" => "rus",
        "pt" => "por",
        "ht" => "hat",
        "qu" => "que",
        "zh" | "zh-Hans" => "chi_sim",
        "zh-Hant" => "chi_tra",
        "hi" => "hin",
        "bn" => "ben",
        "ja" => "jpn",
        "ko" => "kor",
        "fr" => "fra",
        "de" => "deu",
        "tr" => "tur",
        "vi" => "vie",
        "th" => "tha",
        _ => return None,
    })
}

/// Reverse of [`tesseract_code`]. Simplified Chinese maps to plain "zh".
pub fn charted_code(tesseract: &str) -> Option<&'static str> {
    CERTIFIED
        .iter()
        .copied()
        .find(|c| tesseract_code(c) == Some(tesseract))
        .or(if tesseract == "chi_tra" {
            Some("zh-Hant")
        } else {
            None
        })
}
