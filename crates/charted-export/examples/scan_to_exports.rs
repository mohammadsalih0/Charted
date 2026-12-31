//! Try the pipeline on one image: Tesseract, then TXT, Markdown, PDF and DOCX.
//!
//!   cargo run -p charted-export --example scan_to_exports -- page.pgm en out_dir [dpi]
//!
//! The input must be a binary 8-bit PGM (convert with `convert page.png page.pgm`
//! or `pnmtopng`-style tools). `en` is a Charted language code (en, ar, zh, ...).

use charted_doc::{ChartedDoc, ProcessingMode};
use charted_engine::tesseract::Tesseract;
use charted_engine::{to_doc_page, Engine, GrayImage};
use charted_export::*;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("usage: scan_to_exports <image.pgm> <language> <out_dir> [dpi]");
        std::process::exit(2);
    }
    let img =
        GrayImage::from_pgm(&std::fs::read(&args[1]).expect("read image")).expect("PGM image");
    let engine = Tesseract::default();
    let lines = engine
        .recognize_page(&img, &[args[2].as_str()])
        .expect("recognize");
    let mut doc = ChartedDoc::new("example", ProcessingMode::Best, "dev");
    doc.detected_languages = vec![args[2].clone()];
    let mut page = to_doc_page("tesseract", 0, img.width, img.height, &lines);
    page.dpi = Some(args.get(4).and_then(|d| d.parse().ok()).unwrap_or(300));
    doc.pages.push(page);
    let out = std::path::Path::new(&args[3]);
    std::fs::create_dir_all(out).unwrap();
    std::fs::write(out.join("scan.txt"), to_txt(&doc)).unwrap();
    std::fs::write(out.join("scan.md"), to_markdown(&doc)).unwrap();
    std::fs::write(
        out.join("scan.pdf"),
        to_pdf(
            &doc,
            &[img],
            &PdfOptions {
                title: Some("Scan".into()),
            },
        )
        .unwrap(),
    )
    .unwrap();
    std::fs::write(out.join("scan.docx"), to_docx(&doc, "Scan").unwrap()).unwrap();
    println!(
        "wrote scan.txt, scan.md, scan.pdf, scan.docx to {}",
        out.display()
    );
}
