use super::*;
use crate::lang::{charted_code, tesseract_code, CERTIFIED};
use crate::script::detect_script;
use crate::tesseract::parse_tsv;
use charted_doc::Script;

const HEADER: &str =
    "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext";

fn tsv(rows: &[&str]) -> String {
    format!("{HEADER}\n{}\n", rows.join("\n"))
}

#[test]
fn parses_lines_words_and_scales_confidence() {
    let t = tsv(&[
        "1\t1\t0\t0\t0\t0\t0\t0\t800\t600\t-1\t",
        "2\t1\t1\t0\t0\t0\t10\t10\t500\t100\t-1\t",
        "3\t1\t1\t1\t0\t0\t10\t10\t500\t100\t-1\t",
        "4\t1\t1\t1\t1\t0\t10\t10\t300\t40\t-1\t",
        "5\t1\t1\t1\t1\t1\t10\t10\t100\t40\t96.5\tInvoice",
        "5\t1\t1\t1\t1\t2\t120\t10\t190\t40\t80\t48213",
        "4\t1\t1\t1\t2\t0\t10\t60\t200\t40\t-1\t",
        "5\t1\t1\t1\t2\t1\t10\t60\t200\t40\t90\tThanks",
    ]);
    let lines = parse_tsv(&t).unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].text, "Invoice 48213");
    assert_eq!(lines[0].words.len(), 2);
    assert!((lines[0].words[0].confidence - 0.965).abs() < 1e-6);
    // Length-weighted mean: (0.965*7 + 0.80*5) / 12
    assert!((lines[0].confidence - (0.965 * 7.0 + 0.8 * 5.0) / 12.0).abs() < 1e-5);
    assert_eq!(lines[0].polygon.bbox(), Some((10.0, 10.0, 310.0, 50.0)));
    assert_eq!(lines[1].text, "Thanks");
    // Per-character confidences line up with the text, spaces included.
    let cc = lines[0].char_confidences.as_ref().unwrap();
    assert_eq!(cc.len(), lines[0].text.chars().count());
}

#[test]
fn skips_noise_rows_and_keeps_order() {
    let t = tsv(&[
        "4\t1\t1\t1\t1\t0\t0\t0\t10\t10\t-1\t",
        "5\t1\t1\t1\t1\t1\t0\t0\t5\t10\t-1\t", // negative confidence
        "5\t1\t1\t1\t1\t2\t5\t0\t5\t10\t50\t   ", // blank text
        "5\t1\t1\t1\t1\t3\t5\t0\t5\t10\t70\tkept",
        "4\t1\t1\t1\t2\t0\t0\t20\t10\t10\t-1\t",
        "5\t1\t1\t1\t2\t1\t0\t20\t5\t10\t-1\t", // line with no usable words
    ]);
    let lines = parse_tsv(&t).unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text, "kept");
}

#[test]
fn unspaced_scripts_are_joined_without_spaces() {
    let t = tsv(&[
        "4\t1\t1\t1\t1\t0\t0\t0\t100\t20\t-1\t",
        "5\t1\t1\t1\t1\t1\t0\t0\t20\t20\t90\t增值税",
        "5\t1\t1\t1\t1\t2\t20\t0\t20\t20\t90\t发票",
        "5\t1\t1\t1\t1\t3\t60\t0\t20\t20\t90\tOK",
    ]);
    let l = &parse_tsv(&t).unwrap()[0];
    assert_eq!(l.text, "增值税发票 OK");
    assert_eq!(
        l.char_confidences.as_ref().unwrap().len(),
        l.text.chars().count()
    );
}

#[test]
fn arabic_lines_are_marked_right_to_left_and_text_is_nfc() {
    let t = tsv(&[
        "4\t1\t1\t1\t1\t0\t0\t0\t100\t20\t-1\t",
        "5\t1\t1\t1\t1\t1\t0\t0\t50\t20\t90\tفاتورة",
        "5\t1\t1\t1\t1\t2\t60\t0\t40\t20\t90\te\u{301}",
    ]);
    let l = &parse_tsv(&t).unwrap()[0];
    assert_eq!(l.direction, charted_doc::TextDirection::Rtl);
    assert!(l.text.ends_with('\u{e9}'));
}

#[test]
fn text_containing_quotes_and_the_last_column_missing_is_handled() {
    let t = tsv(&[
        "4\t1\t1\t1\t1\t0\t0\t0\t100\t20\t-1",
        "5\t1\t1\t1\t1\t1\t0\t0\t50\t20\t88\t\"quoted\"",
    ]);
    assert_eq!(parse_tsv(&t).unwrap()[0].text, "\"quoted\"");
}

#[test]
fn malformed_tsv_is_an_error_not_a_panic() {
    assert!(parse_tsv("").is_err());
    assert!(parse_tsv("not a header\n1\t2").is_err());
    assert!(parse_tsv(&tsv(&["5\t1\t1"])).is_err());
    assert!(parse_tsv(&tsv(&["x\t1\t1\t1\t1\t1\t0\t0\t1\t1\t5\tw"])).is_err());
    // Header only is fine: an empty page.
    assert!(parse_tsv(&tsv(&[])).unwrap().is_empty());
}

#[test]
fn pgm_round_trips_and_rejects_bad_input() {
    let img = GrayImage::new(3, 2, vec![0, 50, 100, 150, 200, 255]).unwrap();
    assert_eq!(GrayImage::from_pgm(&img.to_pgm()).unwrap(), img);
    // Comments in the header are allowed.
    let mut with_comment = b"P5\n# made by test\n3 2\n255\n".to_vec();
    with_comment.extend_from_slice(&img.data);
    assert_eq!(GrayImage::from_pgm(&with_comment).unwrap(), img);
    assert!(GrayImage::from_pgm(b"P6\n1 1\n255\nabc").is_err());
    assert!(GrayImage::from_pgm(b"P5\n3 2\n255\nshort").is_err());
    assert!(GrayImage::from_pgm(b"P5\n3 2\n65535\n").is_err());
    assert!(GrayImage::from_pgm(b"").is_err());
    assert!(GrayImage::new(0, 5, vec![]).is_err());
    assert!(GrayImage::new(2, 2, vec![0; 3]).is_err());
    assert!(GrayImage::new(100_000, 100_000, vec![]).is_err());
}

#[test]
fn script_detection_uses_majority_of_letters() {
    assert_eq!(detect_script("Total 1250"), Script::Latin);
    assert_eq!(detect_script("فاتورة 123"), Script::Arabic);
    assert_eq!(detect_script("Счёт"), Script::Cyrillic);
    assert_eq!(detect_script("增值税发票"), Script::Han);
    assert_eq!(detect_script("ใบเสร็จ"), Script::Thai);
    assert_eq!(detect_script("한국어"), Script::Hangul);
    assert_eq!(detect_script("ひらがな"), Script::Kana);
    assert_eq!(detect_script("१२३ हिंदी"), Script::Devanagari);
    assert_eq!(detect_script("12 34 !?"), Script::Unknown);
    assert_eq!(detect_script("abc فاتورة الكهرباء"), Script::Arabic);
}

#[test]
fn language_codes_round_trip() {
    for c in CERTIFIED {
        match tesseract_code(c) {
            Some(t) => assert_eq!(
                charted_code(t),
                Some(*c).map(|x| if x == "zh" { "zh" } else { x }),
                "{c}"
            ),
            None => assert!(matches!(*c, "qu" | "gn")),
        }
    }
    assert_eq!(CERTIFIED.len(), 20);
    assert_eq!(tesseract_code("he"), None); // no Hebrew
    assert_eq!(charted_code("chi_tra"), Some("zh-Hant"));
    assert_eq!(charted_code("osd"), None);
}

#[test]
fn conversions_feed_merge_and_the_document_model() {
    let t = tsv(&[
        "4\t1\t1\t1\t1\t0\t0\t0\t300\t40\t-1\t",
        "5\t1\t1\t1\t1\t1\t0\t0\t100\t40\t95\tTotal",
        "5\t1\t1\t1\t1\t2\t110\t0\t100\t40\t60\t1250",
    ]);
    let line = &parse_tsv(&t).unwrap()[0];
    let cand = to_candidate("tesseract", line);
    assert_eq!(cand.engine, "tesseract");
    assert_eq!(cand.text, "Total 1250");
    assert_eq!(cand.char_confidences.as_ref().unwrap().len(), 10);
    let merged =
        charted_merge::merge_line(&[cand], &charted_merge::MergeConfig::default()).unwrap();
    assert_eq!(merged.text, "Total 1250");
    // Low-confidence second word gets flagged by the merge step.
    assert!(merged.words[1]
        .flags
        .contains(&charted_doc::WordFlag::LowConfidence));
    assert!(merged.words[0].flags.is_empty());

    let h = to_hypothesis("tesseract", line);
    assert_eq!(h.polygon, line.polygon);

    let doc_line = to_doc_line("tesseract", line);
    assert_eq!(doc_line.text(), "Total 1250");
    assert_eq!(doc_line.original_text.as_deref(), Some("Total 1250"));
    assert_eq!(doc_line.words[1].votes, vec!["tesseract"]);
    assert_eq!(doc_line.words[1].script, Script::Latin);
}

#[test]
fn blank_detection_needs_real_contrast() {
    assert!(GrayImage::new(4, 4, vec![255; 16]).unwrap().is_blank());
    assert!(GrayImage::new(4, 4, vec![30; 16]).unwrap().is_blank());
    // Faint paper texture is still blank; a dark mark is not.
    let mut faint = vec![250u8; 16];
    faint[3] = 225;
    assert!(GrayImage::new(4, 4, faint).unwrap().is_blank());
    let mut ink = vec![255u8; 16];
    ink[5] = 0;
    assert!(!GrayImage::new(4, 4, ink).unwrap().is_blank());
}

#[test]
fn cjk_mixed_with_digits_and_punctuation_is_not_split_by_spaces() {
    // As Tesseract's TSV delivers "发票总金额为1,250元，请在" : touching boxes, so no spaces.
    let t = tsv(&[
        "4\t1\t1\t1\t1\t0\t0\t0\t300\t20\t-1\t",
        "5\t1\t1\t1\t1\t1\t0\t0\t120\t20\t90\t发票总金额为",
        "5\t1\t1\t1\t1\t2\t120\t0\t40\t20\t80\t1,250",
        "5\t1\t1\t1\t1\t3\t160\t0\t20\t20\t90\t元",
        "5\t1\t1\t1\t1\t4\t180\t0\t20\t20\t90\t，",
        "5\t1\t1\t1\t1\t5\t200\t0\t40\t20\t90\t请在",
    ]);
    assert_eq!(parse_tsv(&t).unwrap()[0].text, "发票总金额为1,250元，请在");
    // A real gap next to a Latin word is a space; Latin-Latin always is.
    let t = tsv(&[
        "4\t1\t1\t1\t1\t0\t0\t0\t300\t20\t-1\t",
        "5\t1\t1\t1\t1\t1\t0\t0\t40\t20\t90\t请在",
        "5\t1\t1\t1\t1\t2\t80\t0\t40\t20\t90\tPDF",
        "5\t1\t1\t1\t1\t3\t121\t0\t40\t20\t90\tfile",
    ]);
    assert_eq!(parse_tsv(&t).unwrap()[0].text, "请在 PDF file");
}

#[test]
fn real_tesseract_tsv_for_chinese_with_digits_keeps_the_text_unbroken() {
    // Rows copied from Tesseract 5.3.4 (chi_sim) on a synthetic page: per-glyph boxes of very
    // different sizes, real gaps between characters, "1" missing from "1,250" (an OCR error,
    // not ours to fix here).
    let t = tsv(&[
        "4\t1\t1\t1\t1\t0\t62\t71\t603\t36\t-1\t",
        "5\t1\t1\t1\t1\t1\t62\t71\t50\t32\t93.1\t发",
        "5\t1\t1\t1\t1\t2\t130\t93\t4\t8\t85.0\t票",
        "5\t1\t1\t1\t1\t3\t144\t71\t16\t31\t94.8\t总",
        "5\t1\t1\t1\t1\t4\t177\t71\t75\t32\t94.2\t金额",
        "5\t1\t1\t1\t1\t5\t266\t75\t13\t25\t95.5\t为",
        "5\t1\t1\t1\t1\t6\t282\t72\t108\t35\t85.6\t.250",
        "5\t1\t1\t1\t1\t7\t367\t51\t30\t66\t93.0\t元",
        "5\t1\t1\t1\t1\t8\t417\t71\t9\t30\t91.3\t，",
        "5\t1\t1\t1\t1\t9\t427\t71\t21\t32\t91.9\t请",
        "5\t1\t1\t1\t1\t10\t602\t71\t50\t32\t93.1\t付款",
        "5\t1\t1\t1\t1\t11\t655\t93\t10\t10\t85.4\t。",
    ]);
    assert_eq!(
        parse_tsv(&t).unwrap()[0].text,
        "发票总金额为.250元，请付款。"
    );
}
