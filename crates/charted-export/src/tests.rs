use super::*;
use charted_doc::*;
use charted_engine::GrayImage;
use std::io::Write;
use std::process::{Command, Stdio};

// ---------- fixtures ----------

fn word(text: &str, x: f32, y: f32, script: Script) -> (Word, f32) {
    let w = (text.chars().count() as f32 * 28.0).max(20.0);
    (
        Word::new(
            text,
            Polygon::from_rect(x, y, x + w, y + 40.0),
            0.95,
            script,
        ),
        x + w + 14.0,
    )
}

fn line(text: &str, y: f32, script: Script, dir: TextDirection) -> Line {
    let mut words = vec![];
    if dir == TextDirection::Rtl {
        // Logical first word sits at the right edge.
        let mut right = 900.0;
        for t in text.split(' ') {
            let w = (t.chars().count() as f32 * 28.0).max(20.0);
            words.push(Word::new(
                t,
                Polygon::from_rect(right - w, y, right, y + 40.0),
                0.95,
                script.clone(),
            ));
            right -= w + 14.0;
        }
        return Line {
            words,
            polygon: Polygon::from_rect(right, y, 900.0, y + 40.0),
            direction: dir,
            original_text: None,
        };
    }
    let mut x = 100.0;
    for t in text.split(' ') {
        let (w, nx) = word(t, x, y, script.clone());
        words.push(w);
        x = nx;
    }
    Line {
        words,
        polygon: Polygon::from_rect(100.0, y, x, y + 40.0),
        direction: dir,
        original_text: None,
    }
}

fn lines(texts: &[&str], y0: f32, script: Script, dir: TextDirection) -> Vec<Line> {
    texts
        .iter()
        .enumerate()
        .map(|(i, t)| line(t, y0 + i as f32 * 60.0, script.clone(), dir))
        .collect()
}

fn block(kind: BlockKind, ls: Vec<Line>) -> Block {
    Block::text_block(kind, Polygon::from_rect(0.0, 0.0, 1000.0, 1400.0), ls)
}

fn cell(row: u32, col: u32, text: &str) -> Cell {
    Cell {
        row,
        col,
        row_span: 1,
        col_span: 1,
        lines: vec![line(
            text,
            700.0 + row as f32 * 60.0 + col as f32,
            Script::Latin,
            TextDirection::Ltr,
        )],
    }
}

fn page(index: u32, blocks: Vec<Block>) -> Page {
    Page {
        index,
        width: 1000,
        height: 1400,
        dpi: Some(200),
        orientation_degrees: 0,
        image: None,
        blocks,
    }
}

fn sample() -> ChartedDoc {
    let mut doc = ChartedDoc::new("d1", ProcessingMode::Best, "t");
    let mut table = block(BlockKind::Table, vec![]);
    table.table = Some(Table {
        rows: 2,
        cols: 2,
        cells: vec![
            cell(0, 0, "Item"),
            cell(0, 1, "Cost"),
            cell(1, 0, "Pens"),
            cell(1, 1, "3|4"),
        ],
    });
    let mut formula = block(BlockKind::Formula, vec![]);
    formula.latex = Some("E = mc^2".into());
    doc.pages.push(page(
        0,
        vec![
            block(
                BlockKind::Header,
                lines(&["ACME Corp"], 20.0, Script::Latin, TextDirection::Ltr),
            ),
            block(
                BlockKind::Title,
                lines(
                    &["Quarterly report"],
                    100.0,
                    Script::Latin,
                    TextDirection::Ltr,
                ),
            ),
            block(
                BlockKind::Text,
                lines(
                    &[
                        "The total for the quarter was",
                        "1250 dollars & more *bold* _x_",
                    ],
                    200.0,
                    Script::Latin,
                    TextDirection::Ltr,
                ),
            ),
            table,
            formula,
            block(BlockKind::Figure, vec![]),
            block(
                BlockKind::Footnote,
                lines(
                    &["1 See appendix"],
                    1200.0,
                    Script::Latin,
                    TextDirection::Ltr,
                ),
            ),
            block(
                BlockKind::Footer,
                lines(&["Page 1"], 1340.0, Script::Latin, TextDirection::Ltr),
            ),
        ],
    ));
    doc.pages.push(page(
        1,
        vec![
            block(
                BlockKind::Text,
                lines(
                    &["فاتورة الكهرباء"],
                    100.0,
                    Script::Arabic,
                    TextDirection::Rtl,
                ),
            ),
            block(
                BlockKind::Text,
                lines(
                    &["增值税发票", "金额一百元"],
                    300.0,
                    Script::Han,
                    TextDirection::Ltr,
                ),
            ),
            block(
                BlockKind::Text,
                lines(&["Total 1O0 due"], 500.0, Script::Latin, TextDirection::Ltr),
            ),
        ],
    ));
    // Correction overlay: the recognizer read "1O0".
    doc.correct_word(1, 2, 0, 1, "100").unwrap();
    doc.validate().unwrap();
    doc
}

fn gray_page() -> GrayImage {
    let (w, h) = (1000u32, 1400u32);
    let data = (0..w * h)
        .map(|i| if (i / w) % 100 < 3 { 40 } else { 250 })
        .collect();
    GrayImage::new(w, h, data).unwrap()
}

/// Run an external program; None when it is not installed.
fn tool(cmd: &str, args: &[&str], stdin: Option<&[u8]>) -> Option<(bool, Vec<u8>)> {
    let mut c = Command::new(cmd);
    c.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn().ok()?;
    if let Some(data) = stdin {
        child.stdin.take().unwrap().write_all(data).ok()?;
    } else {
        drop(child.stdin.take());
    }
    let out = child.wait_with_output().ok()?;
    let mut bytes = out.stdout;
    bytes.extend(out.stderr);
    Some((out.status.success(), bytes))
}

fn skip(what: &str) {
    eprintln!("SKIPPED: {what} is not installed");
}

// ---------- TXT ----------

#[test]
fn txt_keeps_lines_blocks_pages_and_corrections() {
    let t = to_txt(&sample());
    let expected = "ACME Corp\n\nQuarterly report\n\nThe total for the quarter was\n1250 dollars & more *bold* _x_\n\n\
Item\tCost\nPens\t3|4\n\nE = mc^2\n\n1 See appendix\n\nPage 1\n\u{c}\n\
فاتورة الكهرباء\n\n增值税发票\n金额一百元\n\nTotal 100 due\n";
    assert_eq!(t, expected);
    assert!(!t.contains("1O0"));
}

#[test]
fn txt_of_an_empty_document_is_empty() {
    assert_eq!(to_txt(&ChartedDoc::new("e", ProcessingMode::Best, "t")), "");
}

// ---------- Markdown ----------

#[test]
fn markdown_structure() {
    let m = to_markdown(&sample());
    let expected = "# Quarterly report\n\n\
The total for the quarter was 1250 dollars \\& more \\*bold\\* \\_x\\_\n\n\
| Item | Cost |\n| --- | --- |\n| Pens | 3\\|4 |\n\n\
$$\nE = mc^2\n$$\n\n*[Figure]*\n\n<sub>1 See appendix</sub>\n\n---\n\n\
فاتورة الكهرباء\n\n增值税发票金额一百元\n\nTotal 100 due\n";
    assert_eq!(m, expected);
}

#[test]
fn markdown_escapes_line_start_syntax() {
    use crate::markdown::escape;
    assert_eq!(escape("# not a heading"), "\\# not a heading");
    assert_eq!(escape("- not a list"), "\\- not a list");
    assert_eq!(escape("1. not a list"), "1\\. not a list");
    assert_eq!(escape("2) nope"), "2\\) nope");
    assert_eq!(escape("+ plus"), "\\+ plus");
    assert_eq!(escape("plain 1. text"), "plain 1. text");
    assert_eq!(escape("[link](x) <b>"), "\\[link\\](x) \\<b\\>");
}

#[test]
fn markdown_renders_back_to_the_same_text() {
    let Some((ok, out)) = tool(
        "pandoc",
        &["-f", "gfm", "-t", "plain", "--wrap=none"],
        Some(to_markdown(&sample()).as_bytes()),
    ) else {
        return skip("pandoc");
    };
    assert!(ok);
    let text = String::from_utf8(out).unwrap();
    for needle in [
        "Quarterly report",
        "The total for the quarter was 1250 dollars & more *bold* _x_",
        "3|4",
        "فاتورة الكهرباء",
        "增值税发票金额一百元",
        "Total 100 due",
    ] {
        assert!(
            text.contains(needle),
            "pandoc output lacks {needle:?}:\n{text}"
        );
    }
    assert!(!text.contains("ACME") && !text.contains("Page 1\n"));
}

// ---------- ZIP / DOCX ----------

struct ZipEntry {
    name: String,
    data: Vec<u8>,
}

/// Independent check: read the central directory, inflate, verify sizes and CRCs.
fn read_zip(z: &[u8]) -> Vec<ZipEntry> {
    let u16at = |o: usize| u16::from_le_bytes([z[o], z[o + 1]]) as usize;
    let u32at = |o: usize| u32::from_le_bytes([z[o], z[o + 1], z[o + 2], z[o + 3]]) as usize;
    let eocd = z.len() - 22;
    assert_eq!(u32at(eocd), 0x0605_4b50, "EOCD signature");
    let (count, mut p) = (u16at(eocd + 10), u32at(eocd + 16));
    let mut out = vec![];
    for _ in 0..count {
        assert_eq!(u32at(p), 0x0201_4b50);
        let (method, crc, csize, usize_) =
            (u16at(p + 10), u32at(p + 16), u32at(p + 20), u32at(p + 24));
        let (nlen, elen, clen, lho) = (u16at(p + 28), u16at(p + 30), u16at(p + 32), u32at(p + 42));
        let name = String::from_utf8(z[p + 46..p + 46 + nlen].to_vec()).unwrap();
        assert_eq!(u32at(lho), 0x0403_4b50);
        let start = lho + 30 + u16at(lho + 26) + u16at(lho + 28);
        let raw = &z[start..start + csize];
        let data = match method {
            0 => raw.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec(raw).expect("valid deflate"),
            m => panic!("method {m}"),
        };
        assert_eq!(data.len(), usize_, "{name} size");
        assert_eq!(crate::zip::crc32(&data) as usize, crc, "{name} crc");
        out.push(ZipEntry { name, data });
        p += 46 + nlen + elen + clen;
    }
    out
}

#[test]
fn zip_crc_matches_the_standard_check_value() {
    assert_eq!(crate::zip::crc32(b"123456789"), 0xCBF4_3926);
}

#[test]
fn zip_round_trips_stored_and_deflated_entries() {
    let mut z = crate::zip::ZipWriter::new();
    z.add("a.txt", b"hello hello hello hello hello hello")
        .unwrap(); // compresses
    z.add("b.bin", &[7u8]).unwrap(); // too small to compress: stored
    z.add("ünï.txt", "text".as_bytes()).unwrap();
    let bytes = z.finish().unwrap();
    let e = read_zip(&bytes);
    assert_eq!(
        e.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        vec!["a.txt", "b.bin", "ünï.txt"]
    );
    assert_eq!(e[1].data, vec![7u8]);
    if let Some((ok, out)) = tool("unzip", &["-tqq", "/dev/stdin"], None) {
        let _ = (ok, out); // unzip cannot test stdin portably; the file-based check below covers it
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.zip");
    std::fs::write(&path, &bytes).unwrap();
    match tool("unzip", &["-t", path.to_str().unwrap()], None) {
        Some((ok, out)) => assert!(ok, "{}", String::from_utf8_lossy(&out)),
        None => skip("unzip"),
    }
}

#[test]
fn docx_is_a_valid_package_with_expected_content() {
    let bytes = to_docx(&sample(), "Q & A <report>").unwrap();
    let parts = read_zip(&bytes);
    let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names[0], "[Content_Types].xml");
    for n in [
        "_rels/.rels",
        "word/document.xml",
        "word/styles.xml",
        "word/_rels/document.xml.rels",
        "docProps/core.xml",
    ] {
        assert!(names.contains(&n), "{n} missing");
    }
    let doc_xml = String::from_utf8(
        parts
            .iter()
            .find(|p| p.name == "word/document.xml")
            .unwrap()
            .data
            .clone(),
    )
    .unwrap();
    assert!(doc_xml.contains("Quarterly report") && doc_xml.contains("w:val=\"Heading1\""));
    assert!(doc_xml.contains("1250 dollars &amp; more *bold* _x_"));
    assert!(doc_xml.contains("<w:bidi/>") && doc_xml.contains("<w:rtl/>"));
    assert!(doc_xml.contains("Total 100 due") && !doc_xml.contains("1O0"));
    assert!(!doc_xml.contains("ACME") && !doc_xml.contains("Page 1<"));
    assert!(doc_xml.contains("w:type=\"page\""));
    // The title in the metadata is escaped.
    let core = String::from_utf8(
        parts
            .iter()
            .find(|p| p.name == "docProps/core.xml")
            .unwrap()
            .data
            .clone(),
    )
    .unwrap();
    assert!(core.contains("Q &amp; A &lt;report&gt;"));
}

#[test]
fn docx_strips_characters_xml_cannot_hold() {
    let mut d = ChartedDoc::new("x", ProcessingMode::Best, "t");
    d.pages.push(page(
        0,
        vec![block(
            BlockKind::Text,
            lines(
                &["bad\u{1}char ok"],
                100.0,
                Script::Latin,
                TextDirection::Ltr,
            ),
        )],
    ));
    let bytes = to_docx(&d, "t").unwrap();
    let xml = String::from_utf8(
        read_zip(&bytes)
            .into_iter()
            .find(|p| p.name == "word/document.xml")
            .unwrap()
            .data,
    )
    .unwrap();
    assert!(xml.contains("badchar ok"));
}

#[test]
fn docx_opens_in_python_docx_with_the_right_structure() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.docx");
    std::fs::write(&path, to_docx(&sample(), "Sample").unwrap()).unwrap();
    let script = r#"
import sys, docx
d = docx.Document(sys.argv[1])
print("TITLE", d.core_properties.title)
for p in d.paragraphs:
    print("P", p.style.name, "|", p.text)
for t in d.tables:
    print("T", [[c.text for c in r.cells] for r in t.rows])
"#;
    let Some((ok, out)) = tool("python3", &["-c", script, path.to_str().unwrap()], None) else {
        return skip("python3");
    };
    let text = String::from_utf8_lossy(&out).into_owned();
    if text.contains("No module named") {
        return skip("python-docx");
    }
    assert!(ok, "{text}");
    assert!(text.contains("TITLE Sample"), "{text}");
    assert!(text.contains("P Heading 1 | Quarterly report"), "{text}");
    assert!(
        text.contains("P Normal | The total for the quarter was 1250 dollars & more *bold* _x_"),
        "{text}"
    );
    assert!(
        text.contains("T [['Item', 'Cost'], ['Pens', '3|4']]"),
        "{text}"
    );
    assert!(text.contains("P Normal | فاتورة الكهرباء"), "{text}");
    assert!(text.contains("P Normal | 增值税发票金额一百元"), "{text}");
}

#[test]
fn docx_of_an_empty_document_is_still_valid() {
    let bytes = to_docx(&ChartedDoc::new("e", ProcessingMode::Best, "t"), "Empty").unwrap();
    assert!(read_zip(&bytes)
        .iter()
        .any(|p| p.name == "word/document.xml"));
}

// ---------- PDF ----------

/// Independent structural check without any PDF library: header, EOF, and
/// every xref entry points at "<n> 0 obj".
fn check_pdf_structure(pdf: &[u8]) -> usize {
    assert!(pdf.starts_with(b"%PDF-1."));
    assert!(pdf.ends_with(b"%%EOF\n"));
    let sx = pdf.windows(10).rposition(|w| w == b"startxref\n").unwrap();
    let xref_pos: usize = std::str::from_utf8(&pdf[sx + 10..])
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(pdf[xref_pos..].starts_with(b"xref\n"));
    let tail = std::str::from_utf8(&pdf[xref_pos..]).expect("xref section is ASCII");
    let mut lines = tail.lines().skip(1);
    let header = lines.next().unwrap();
    let count: usize = header.split(' ').nth(1).unwrap().parse().unwrap();
    assert_eq!(lines.next().unwrap(), "0000000000 65535 f ");
    for id in 1..count {
        let off: usize = lines.next().unwrap()[..10].parse().unwrap();
        assert!(
            pdf[off..].starts_with(format!("{id} 0 obj\n").as_bytes()),
            "object {id} offset wrong"
        );
    }
    count
}

fn pdf_of(doc: &ChartedDoc, with_images: bool) -> Vec<u8> {
    let imgs: Vec<GrayImage> = if with_images {
        vec![gray_page(), gray_page()]
    } else {
        vec![]
    };
    to_pdf(
        doc,
        &imgs,
        &PdfOptions {
            title: Some("Sample ü".into()),
        },
    )
    .unwrap()
}

#[test]
fn pdf_structure_is_consistent() {
    let pdf = pdf_of(&sample(), true);
    assert_eq!(check_pdf_structure(&pdf), 8 + 3 * 2);
    // Without images there are two objects per page.
    let pdf = pdf_of(&sample(), false);
    assert_eq!(check_pdf_structure(&pdf), 8 + 2 * 2);
}

#[test]
fn pdf_is_deterministic() {
    assert_eq!(pdf_of(&sample(), true), pdf_of(&sample(), true));
}

#[test]
fn pdf_passes_qpdf_and_pdfinfo() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.pdf");
    std::fs::write(&path, pdf_of(&sample(), true)).unwrap();
    let p = path.to_str().unwrap();
    match tool("qpdf", &["--check", p], None) {
        Some((ok, out)) => assert!(ok, "{}", String::from_utf8_lossy(&out)),
        None => skip("qpdf"),
    }
    match tool("pdfinfo", &[p], None) {
        Some((ok, out)) => {
            let t = String::from_utf8_lossy(&out).into_owned();
            assert!(ok, "{t}");
            assert!(t.contains("Pages:           2"), "{t}");
            assert!(t.contains("Title:           Sample ü"), "{t}");
            // 1000 px at 200 dpi = 360 pt wide, 1400 px = 504 pt tall.
            assert!(t.contains("360 x 504 pts"), "{t}");
        }
        None => skip("pdfinfo"),
    }
}

#[test]
fn pdf_text_layer_returns_the_exact_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.pdf");
    std::fs::write(&path, pdf_of(&sample(), true)).unwrap();
    let Some((ok, out)) = tool(
        "pdftotext",
        &["-enc", "UTF-8", path.to_str().unwrap(), "-"],
        None,
    ) else {
        return skip("pdftotext");
    };
    let text = String::from_utf8(out).unwrap();
    assert!(ok, "{text}");
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for needle in [
        "Quarterly report",
        "The total for the quarter was",
        "1250 dollars & more *bold* _x_",
        "فاتورة الكهرباء", // right-to-left, logical order
        "增值税发票",
        "Total 100 due", // correction applied, not the recognizer's "1O0"
    ] {
        assert!(flat.contains(needle), "missing {needle:?} in:\n{flat}");
    }
    assert!(!flat.contains("1O0"));
}

#[test]
fn pdf_pages_without_images_show_visible_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v.pdf");
    std::fs::write(&path, pdf_of(&sample(), false)).unwrap();
    let Some((ok, _)) = tool(
        "pdftoppm",
        &[
            "-r",
            "36",
            "-gray",
            "-f",
            "1",
            "-l",
            "1",
            path.to_str().unwrap(),
            dir.path().join("o").to_str().unwrap(),
        ],
        None,
    ) else {
        return skip("pdftoppm");
    };
    assert!(ok);
    let f = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .find(|e| e.file_name().to_string_lossy().starts_with("o-"))
        .unwrap();
    let data = std::fs::read(f.path()).unwrap();
    assert!(
        data.iter().skip(20).any(|&b| b < 128),
        "expected visible dark text pixels"
    );
}

#[test]
fn pdf_with_an_image_renders_the_image_and_keeps_text_invisible() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i.pdf");
    std::fs::write(&path, pdf_of(&sample(), true)).unwrap();
    let Some((ok, _)) = tool(
        "pdftoppm",
        &[
            "-r",
            "36",
            "-gray",
            "-f",
            "1",
            "-l",
            "1",
            path.to_str().unwrap(),
            dir.path().join("o").to_str().unwrap(),
        ],
        None,
    ) else {
        return skip("pdftoppm");
    };
    assert!(ok);
    let f = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .find(|e| e.file_name().to_string_lossy().starts_with("o-"))
        .unwrap();
    let data = std::fs::read(f.path()).unwrap();
    // The page image is light grey with thin dark rules; the invisible text adds no dark blocks of its own.
    let pixels = &data[data.iter().position(|&b| b == b'\n').map(|_| 0).unwrap()..];
    let light = pixels.iter().filter(|&&b| b > 200).count() as f32 / pixels.len() as f32;
    assert!(light > 0.9, "page should be mostly light, was {light}");
}

#[test]
fn pdf_handles_odd_input() {
    // No pages: still a valid file.
    let empty = ChartedDoc::new("e", ProcessingMode::Best, "t");
    let pdf = to_pdf(&empty, &[], &PdfOptions::default()).unwrap();
    check_pdf_structure(&pdf);
    // Words with empty or degenerate boxes are skipped; characters outside the BMP work.
    let mut d = ChartedDoc::new("o", ProcessingMode::Best, "t");
    let mut l = line("normal 𠀀𠀁", 100.0, Script::Han, TextDirection::Ltr);
    l.words.push(Word::new(
        "flat",
        Polygon::from_rect(5.0, 5.0, 5.0, 5.0),
        1.0,
        Script::Latin,
    ));
    l.words.push(Word::new(
        "   ",
        Polygon::from_rect(0.0, 0.0, 9.0, 9.0),
        1.0,
        Script::Latin,
    ));
    d.pages.push(page(0, vec![block(BlockKind::Text, vec![l])]));
    let pdf = to_pdf(&d, &[gray_page()], &PdfOptions::default()).unwrap();
    check_pdf_structure(&pdf);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("o.pdf");
    std::fs::write(&path, &pdf).unwrap();
    if let Some((ok, out)) = tool(
        "pdftotext",
        &["-enc", "UTF-8", path.to_str().unwrap(), "-"],
        None,
    ) {
        let t = String::from_utf8(out).unwrap();
        assert!(ok && t.contains("𠀀𠀁") && !t.contains("flat"), "{t}");
    }
}

#[test]
fn pdf_unspaced_lines_are_one_run_so_search_works_across_words() {
    let mut d = ChartedDoc::new("c", ProcessingMode::Best, "t");
    // Three "words" with wide gaps, as Tesseract produces for Chinese.
    let mut l = line("增值 税发票 金额", 100.0, Script::Han, TextDirection::Ltr);
    for (i, w) in l.words.iter_mut().enumerate() {
        let x = 100.0 + i as f32 * 200.0;
        w.polygon = Polygon::from_rect(x, 100.0, x + 100.0, 140.0);
    }
    l.polygon = Polygon::from_rect(100.0, 100.0, 500.0, 140.0);
    d.pages.push(page(0, vec![block(BlockKind::Text, vec![l])]));
    let pdf = to_pdf(&d, &[gray_page()], &PdfOptions::default()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("c.pdf");
    std::fs::write(&p, &pdf).unwrap();
    let Some((_, out)) = tool(
        "pdftotext",
        &["-enc", "UTF-8", p.to_str().unwrap(), "-"],
        None,
    ) else {
        return skip("pdftotext");
    };
    let t = String::from_utf8(out).unwrap();
    assert!(t.contains("增值税发票金额"), "{t:?}");
}

#[test]
fn reading_text_joins_lines_and_split_words() {
    use charted_engine::{tesseract::parse_tsv, to_doc_page};
    let mut tsv = String::from("level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n");
    for (par, line, word, text) in [
        (1, 1, 1, "A"), (1, 1, 2, "docu-"), (1, 2, 1, "ment"), (1, 2, 2, "scanner."),
        (2, 1, 1, "Next"), (2, 2, 1, "part"),
    ] {
        tsv += &format!("5\t1\t1\t{par}\t{line}\t{word}\t{}\t{}\t40\t10\t90\t{text}\n", word * 50, par * 100 + line * 12);
    }
    let mut doc = ChartedDoc::new("p", ProcessingMode::Best, "t");
    doc.pages.push(to_doc_page("tesseract", 0, 400, 400, &parse_tsv(&tsv).unwrap()));
    assert_eq!(doc.pages[0].blocks.len(), 2);
    assert_eq!(to_reading_text(&doc), "A document scanner.\n\nNext part");
}

#[test]
fn evenly_spaced_lines_stay_one_paragraph_and_specks_go() {
    use charted_engine::{tesseract::parse_tsv, to_doc_page};
    let mut tsv = String::from("level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n");
    // (paragraph, top, confidence, text): spacing 66 reads on, 140 does not.
    for (i, (par, top, conf, text)) in [(1, 100, 95, "one"), (2, 166, 95, "two"), (2, 170, 4, "|"), (3, 306, 95, "three")].iter().enumerate() {
        tsv += &format!("5\t1\t1\t{par}\t{}\t1\t50\t{top}\t90\t40\t{conf}\t{text}\n", if *conf < 15 { 2 } else { i + 1 });
    }
    let mut doc = ChartedDoc::new("p", ProcessingMode::Best, "t");
    doc.pages.push(to_doc_page("tesseract", 0, 400, 400, &parse_tsv(&tsv).unwrap()));
    assert_eq!(to_reading_text(&doc), "one two\n\nthree");
}
