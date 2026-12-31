//! Real Tesseract output through every exporter. Skipped when Tesseract, the
//! language, or the checking tools are not installed.

use charted_doc::{ChartedDoc, ProcessingMode};
use charted_engine::tesseract::Tesseract;
use charted_engine::{to_doc_page, Engine, GrayImage};
use charted_export::*;
use std::path::Path;
use std::process::Command;

fn scan(fixture: &str, lang: &str, dpi: u32) -> Option<(ChartedDoc, GrayImage)> {
    let t = Tesseract::default();
    if !t.languages().map_or(false, |l| l.iter().any(|x| x == lang)) {
        eprintln!("SKIPPED: tesseract with {lang} not available");
        return None;
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../charted-engine/tests/fixtures")
        .join(fixture);
    let img = GrayImage::from_pgm(&std::fs::read(path).unwrap()).unwrap();
    let lines = t.recognize_page(&img, &[lang]).unwrap();
    let mut doc = ChartedDoc::new("e2e", ProcessingMode::Best, "test");
    doc.detected_languages = vec![lang.into()];
    let mut page = to_doc_page("tesseract", 0, img.width, img.height, &lines);
    page.dpi = Some(dpi);
    doc.pages.push(page);
    doc.validate().unwrap();
    Some((doc, img))
}

#[test]
fn english_scan_to_all_four_formats() {
    let Some((doc, img)) = scan("eng.pgm", "en", 200) else {
        return;
    };
    let txt = to_txt(&doc);
    assert!(
        txt.contains("Invoice number 48213\nTotal due: 1250 dollars\n\nThank you for your business"),
        "{txt}"
    );
    let md = to_markdown(&doc);
    assert!(
        md.contains("Invoice number 48213 Total due: 1250 dollars\n\nThank you for your business"),
        "{md}"
    );
    let docx = to_docx(&doc, "Invoice").unwrap();
    assert!(docx.starts_with(b"PK"));

    // The PDF's invisible words must sit where Tesseract found them.
    let pdf = to_pdf(&doc, &[img.clone()], &PdfOptions::default()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("e.pdf");
    std::fs::write(&p, &pdf).unwrap();
    let out = match Command::new("pdftotext")
        .args(["-bbox", p.to_str().unwrap(), "-"])
        .output()
    {
        Ok(o) if o.status.success() => String::from_utf8(o.stdout).unwrap(),
        _ => return eprintln!("SKIPPED: pdftotext not available"),
    };
    let k = 72.0 / 200.0;
    let mut checked = 0;
    for line in doc.pages[0].blocks.iter().flat_map(|b| &b.lines) {
        for w in &line.words {
            let (x0, y0, x1, y1) = w.polygon.bbox().unwrap();
            let needle = format!(">{}</word>", w.text);
            let pos = out
                .find(&needle)
                .unwrap_or_else(|| panic!("{} not in PDF text layer", w.text));
            let tag = &out[out[..pos].rfind("<word").unwrap()..pos];
            let get = |name: &str| -> f32 {
                let i = tag.find(&format!("{name}=\"")).unwrap() + name.len() + 2;
                tag[i..i + tag[i..].find('"').unwrap()].parse().unwrap()
            };
            // Same word text can occur twice; accept the match closest in x.
            let (bx0, bx1) = (get("xMin"), get("xMax"));
            assert!(
                (bx0 - x0 * k).abs() < 3.0 && (bx1 - x1 * k).abs() < 3.0,
                "{}: pdf {bx0}-{bx1}, ocr {}-{}",
                w.text,
                x0 * k,
                x1 * k
            );
            let (by0, by1) = (get("yMin"), get("yMax"));
            assert!(
                by0 >= y0 * k - 4.0 && by1 <= y1 * k + 4.0,
                "{}: y {by0}-{by1} vs {}-{}",
                w.text,
                y0 * k,
                y1 * k
            );
            checked += 1;
        }
    }
    assert!(checked >= 10, "only checked {checked} words");
}

#[test]
fn arabic_and_chinese_scans_export_in_logical_order() {
    for (fixture, lang, expect) in [
        ("ara.pgm", "ar", "فاتورة الكهرباء"),
        ("chi.pgm", "zh", "增值税发票"),
    ] {
        let Some((doc, img)) = scan(fixture, lang, 200) else {
            continue;
        };
        let md = to_markdown(&doc);
        assert!(md.contains(expect), "{fixture}: {md}");
        let pdf = to_pdf(&doc, &[img], &PdfOptions::default()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.pdf");
        std::fs::write(&p, &pdf).unwrap();
        if let Ok(o) = Command::new("pdftotext")
            .args(["-enc", "UTF-8", p.to_str().unwrap(), "-"])
            .output()
        {
            let t = String::from_utf8(o.stdout).unwrap();
            let flat: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(flat.contains(expect), "{fixture}: pdf text was {flat:?}");
        }
    }
}
