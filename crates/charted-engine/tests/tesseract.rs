//! Runs the real Tesseract on synthetic pages. Skipped (with a message) when
//! Tesseract or the needed language model is not installed.

use charted_doc::{Script, TextDirection};
use charted_engine::tesseract::Tesseract;
use charted_engine::{to_candidate, Engine, EngineError, GrayImage};
use std::path::Path;

fn load(name: &str) -> GrayImage {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    GrayImage::from_pgm(&std::fs::read(p).unwrap()).unwrap()
}

/// Some(engine) when Tesseract and all `langs` are available.
fn engine_with(langs: &[&str]) -> Option<Tesseract> {
    let t = Tesseract::default();
    match t.languages() {
        Ok(have) if langs.iter().all(|l| have.iter().any(|h| h == l)) => Some(t),
        other => {
            eprintln!("SKIPPED: need tesseract with {langs:?}, have {other:?}");
            None
        }
    }
}

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn english_page_is_read_line_by_line() {
    let Some(t) = engine_with(&["en"]) else {
        return;
    };
    let img = load("eng.pgm");
    let lines = t.recognize_page(&img, &["en"]).unwrap();
    let texts: Vec<String> = lines.iter().map(|l| norm(&l.text)).collect();
    assert_eq!(
        texts,
        vec![
            "Invoice number 48213",
            "Total due: 1250 dollars",
            "Thank you for your business"
        ]
    );
    for l in &lines {
        assert!(l.confidence > 0.8, "{} had {}", l.text, l.confidence);
        assert_eq!(l.direction, TextDirection::Ltr);
        let (x0, y0, x1, y1) = l.polygon.bbox().unwrap();
        assert!(x0 >= 0.0 && y0 >= 0.0 && x1 <= img.width as f32 && y1 <= img.height as f32);
        assert_eq!(
            l.char_confidences.as_ref().unwrap().len(),
            l.text.chars().count()
        );
    }
    // Lines come top to bottom.
    assert!(lines[0].polygon.bbox().unwrap().1 < lines[1].polygon.bbox().unwrap().1);
    // The engine line is usable by the merge step as it is.
    let cand = to_candidate("tesseract", &lines[1]);
    let merged = charted_merge::merge_line(&[cand], &Default::default()).unwrap();
    assert_eq!(norm(&merged.text), "Total due: 1250 dollars");
}

#[test]
fn spanish_accents_survive_as_nfc() {
    let Some(t) = engine_with(&["es"]) else {
        return;
    };
    let lines = t.recognize_page(&load("spa.pgm"), &["es"]).unwrap();
    let all: String = lines
        .iter()
        .map(|l| l.text.clone())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all.contains("año"), "got {all:?}");
    assert!(all.contains("pequeña"), "got {all:?}");
    assert_eq!(all, charted_doc::nfc(&all));
}

#[test]
fn arabic_is_right_to_left_and_in_logical_order() {
    let Some(t) = engine_with(&["ar"]) else {
        return;
    };
    let lines = t.recognize_page(&load("ara.pgm"), &["ar"]).unwrap();
    assert!(!lines.is_empty());
    assert_eq!(
        norm(&lines[0].text),
        "فاتورة الكهرباء",
        "got {:?}",
        lines[0].text
    );
    assert_eq!(lines[0].direction, TextDirection::Rtl);
    assert_eq!(
        charted_engine::script::detect_script(&lines[0].text),
        Script::Arabic
    );
}

#[test]
fn chinese_is_joined_without_spaces() {
    let Some(t) = engine_with(&["zh"]) else {
        return;
    };
    let lines = t.recognize_page(&load("chi.pgm"), &["zh"]).unwrap();
    let texts: Vec<String> = lines.iter().map(|l| l.text.replace(' ', "")).collect();
    assert_eq!(texts, vec!["增值税发票", "金额一百元"]);
    assert!(!lines[0].text.contains(' '), "got {:?}", lines[0].text);
}

#[test]
fn several_languages_can_be_combined() {
    let Some(t) = engine_with(&["en", "es"]) else {
        return;
    };
    let lines = t.recognize_page(&load("eng.pgm"), &["en", "es"]).unwrap();
    assert_eq!(norm(&lines[0].text), "Invoice number 48213");
}

#[test]
fn single_line_mode_reads_a_cropped_line() {
    let Some(t) = engine_with(&["en"]) else {
        return;
    };
    let page = load("eng.pgm");
    let lines = t.recognize_page(&page, &["en"]).unwrap();
    let (x0, y0, x1, y1) = lines[1].polygon.bbox().unwrap();
    let (pad, w) = (12u32, page.width as usize);
    let (x0, y0, x1, y1) = (
        (x0 as u32).saturating_sub(pad),
        (y0 as u32).saturating_sub(pad),
        (x1 as u32 + pad).min(page.width),
        (y1 as u32 + pad).min(page.height),
    );
    let mut data = Vec::new();
    for y in y0..y1 {
        data.extend_from_slice(
            &page.data[y as usize * w + x0 as usize..y as usize * w + x1 as usize],
        );
    }
    let crop = GrayImage::new(x1 - x0, y1 - y0, data).unwrap();
    let line = t.recognize_line(&crop, &["en"]).unwrap();
    assert_eq!(norm(&line.text), "Total due: 1250 dollars");
}

#[test]
fn blank_page_gives_no_lines() {
    let Some(t) = engine_with(&["en"]) else {
        return;
    };
    let blank = GrayImage::new(400, 300, vec![255; 400 * 300]).unwrap();
    assert!(t.recognize_page(&blank, &["en"]).unwrap().is_empty());
    assert_eq!(t.recognize_line(&blank, &["en"]).unwrap().text, "");
}

#[test]
fn unavailable_languages_and_engines_are_reported_clearly() {
    let Some(t) = engine_with(&["en"]) else {
        return;
    };
    let img = load("eng.pgm");
    // No standard Tesseract model for Quechua; Hebrew is not a certified language.
    for code in ["qu", "he", "zz"] {
        assert!(
            matches!(t.recognize_page(&img, &[code]), Err(EngineError::LanguageUnavailable(c)) if c == code)
        );
    }
    assert!(matches!(
        t.recognize_page(&img, &[]),
        Err(EngineError::LanguageUnavailable(_))
    ));
    let missing = Tesseract::new("/nonexistent/tesseract");
    assert!(matches!(
        missing.recognize_page(&img, &["en"]),
        Err(EngineError::Unavailable(_))
    ));
    assert!(matches!(
        missing.languages(),
        Err(EngineError::Unavailable(_))
    ));
}

#[test]
fn info_reports_name_and_version() {
    let Some(t) = engine_with(&["en"]) else {
        return;
    };
    let info = t.info();
    assert_eq!(info.name, "tesseract");
    assert!(
        info.version.chars().next().unwrap().is_ascii_digit(),
        "version {:?}",
        info.version
    );
}

#[test]
fn a_timeout_kills_the_process_and_reports_it() {
    let Some(mut t) = engine_with(&["en"]).map(|t| t) else {
        return;
    };
    t.timeout = std::time::Duration::from_millis(1);
    let err = t.recognize_page(&load("eng.pgm"), &["en"]).unwrap_err();
    assert!(
        matches!(err, EngineError::Failed { code: None, ref stderr } if stderr == "timed out"),
        "{err:?}"
    );
}
