#![cfg(feature = "libtess")]
use charted_engine::{libtess::LibTesseract, Engine, GrayImage};

#[test]
fn reads_english_fixture() {
    let Some(dir) = std::env::var_os("TESSDATA_DIR") else {
        eprintln!("SKIPPED: set TESSDATA_DIR");
        return;
    };
    let page = GrayImage::from_pgm(include_bytes!("fixtures/eng.pgm")).unwrap();
    let engine = LibTesseract::new(dir.to_str().unwrap()).unwrap();
    let lines = engine.recognize_page(&page, &["en"]).unwrap();
    let text: Vec<_> = lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(text, ["Invoice number 48213", "Total due: 1250 dollars", "Thank you for your business"]);
}
