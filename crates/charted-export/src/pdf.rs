//! Searchable PDF: the page image with an invisible text layer on top.
//!
//! The text layer uses one Type0 font with Identity-H encoding and **no embedded
//! font program**; it is only ever drawn invisibly (render mode 3), so nothing
//! needs glyph outlines. A `ToUnicode` map makes it searchable and copyable.
//! Right-to-left words are written in *visual* order, as PDF producers do, because
//! viewers (poppler, pdfium, Acrobat) reorder them back to logical order when
//! extracting; writing logical order would make them come out reversed. Words
//! in spaced scripts are followed by a space glyph so extractors never glue them
//! together. If a page has no image, its text is drawn visibly instead, and
//! viewers then substitute a font. The file is not PDF/A.

use crate::ExportError;
use charted_doc::{ChartedDoc, Page};
use charted_engine::GrayImage;
use miniz_oxide::deflate::compress_to_vec_zlib;
use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct PdfOptions {
    pub title: Option<String>,
}

struct WordBox {
    text: String,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

fn page_words(doc: &ChartedDoc, page_idx: usize, page: &Page) -> Vec<WordBox> {
    let mut out = Vec::new();
    let mut push = |text: String, poly: &charted_doc::Polygon| {
        if text.trim().is_empty() {
            return;
        }
        if let Some((x0, y0, x1, y1)) = poly.bbox() {
            if x1 > x0 && y1 > y0 {
                out.push(WordBox {
                    text,
                    x0,
                    y0,
                    x1,
                    y1,
                });
            }
        }
    };
    for (bi, b) in page.blocks.iter().enumerate() {
        for (li, l) in b.lines.iter().enumerate() {
            let texts: Vec<String> = l
                .words
                .iter()
                .enumerate()
                .map(|(wi, w)| {
                    doc.effective_word_text(page_idx as u32, bi as u32, li as u32, wi as u32)
                        .unwrap_or_else(|| w.text.clone())
                })
                .collect();
            // A line written entirely in an unspaced script (Chinese, Japanese, Thai) is one
            // text run: separate runs would show up as spaces to extractors and break search.
            let unspaced_line = !texts.is_empty()
                && texts.iter().all(|t| {
                    t.chars().next().map_or(false, is_unspaced_char)
                        && t.chars().last().map_or(false, is_unspaced_char)
                });
            if unspaced_line {
                push(texts.concat(), &l.polygon);
                continue;
            }
            for (w, t) in l.words.iter().zip(texts) {
                push(t, &w.polygon);
            }
        }
        if let Some(t) = &b.table {
            for c in &t.cells {
                for l in &c.lines {
                    for w in &l.words {
                        push(w.text.clone(), &w.polygon);
                    }
                }
            }
        }
    }
    out
}

fn is_wide(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x11FF | 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFF60 | 0x20000..=0x2FA1F)
}

fn is_rtl_char(c: char) -> bool {
    matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
}

/// Characters of scripts written without spaces between words.
fn is_unspaced_char(c: char) -> bool {
    is_wide(c)
        || matches!(c as u32, 0x0E00..=0x0E7F | 0x0E80..=0x0EFF | 0x1000..=0x109F | 0x1780..=0x17FF | 0x3040..=0x30FF)
}

/// The word's characters in the order they are drawn left to right.
fn visual_order(text: &str) -> String {
    if !text.chars().any(is_rtl_char) {
        return text.to_string();
    }
    let info = unicode_bidi::BidiInfo::new(text, None);
    match info.paragraphs.first() {
        Some(p) => info.reorder_line(p, p.range.clone()).into_owned(),
        None => text.to_string(),
    }
}

fn utf16_hex(s: &str, bom: bool) -> String {
    let mut h = String::new();
    if bom {
        h.push_str("FEFF");
    }
    for u in s.encode_utf16() {
        h.push_str(&format!("{u:04X}"));
    }
    h
}

fn num(v: f32) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" {
        "0".into()
    } else {
        s.to_string()
    }
}

struct Writer {
    buf: Vec<u8>,
    offsets: HashMap<u32, usize>,
}

impl Writer {
    fn object(&mut self, id: u32, dict: &str, stream: Option<&[u8]>) {
        self.offsets.insert(id, self.buf.len());
        self.buf
            .extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        match stream {
            None => self
                .buf
                .extend_from_slice(format!("{dict}\nendobj\n").as_bytes()),
            Some(data) => {
                let d = dict.trim_end_matches(">>");
                self.buf.extend_from_slice(
                    format!("{d} /Length {} >>\nstream\n", data.len()).as_bytes(),
                );
                self.buf.extend_from_slice(data);
                self.buf.extend_from_slice(b"\nendstream\nendobj\n");
            }
        }
    }
}

/// Build a searchable PDF. `images[i]` is the cleaned image of page `i`; pages
/// without an image (or with `images` too short) get visible text instead.
pub fn to_pdf(
    doc: &ChartedDoc,
    images: &[GrayImage],
    opts: &PdfOptions,
) -> Result<Vec<u8>, ExportError> {
    // Pass 1: words per page and the glyph table.
    let pages_words: Vec<Vec<WordBox>> = doc
        .pages
        .iter()
        .enumerate()
        .map(|(i, p)| page_words(doc, i, p))
        .collect();
    let mut cid_of: HashMap<char, u16> = HashMap::new();
    let mut chars: Vec<char> = Vec::new();
    for w in pages_words.iter().flatten() {
        for c in w.text.chars().chain(std::iter::once(' ')) {
            if !cid_of.contains_key(&c) {
                if chars.len() >= 65_534 {
                    return Err(ExportError::TooManyGlyphs);
                }
                chars.push(c);
                cid_of.insert(c, chars.len() as u16);
            }
        }
    }
    let width_of = |c: char| if is_wide(c) { 1000 } else { 500 };

    // Fixed object numbers.
    const CATALOG: u32 = 1;
    const PAGES: u32 = 2;
    const FONT: u32 = 3;
    const CIDFONT: u32 = 4;
    const DESCRIPTOR: u32 = 5;
    const TOUNICODE: u32 = 6;
    const INFO: u32 = 7;
    let mut next = 8u32;
    struct PageIds {
        page: u32,
        content: u32,
        image: Option<u32>,
    }
    let ids: Vec<PageIds> = (0..doc.pages.len())
        .map(|i| {
            let page = next;
            let content = next + 1;
            next += 2;
            let image = if images.get(i).is_some() {
                next += 1;
                Some(next - 1)
            } else {
                None
            };
            PageIds {
                page,
                content,
                image,
            }
        })
        .collect();

    let mut w = Writer {
        buf: b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n".to_vec(),
        offsets: HashMap::new(),
    };

    w.object(
        CATALOG,
        &format!("<< /Type /Catalog /Pages {PAGES} 0 R >>"),
        None,
    );
    let kids: Vec<String> = ids.iter().map(|p| format!("{} 0 R", p.page)).collect();
    w.object(
        PAGES,
        &format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            ids.len()
        ),
        None,
    );

    // Font objects.
    w.object(
        FONT,
        &format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /Charted-Glyphless /Encoding /Identity-H \
             /DescendantFonts [{CIDFONT} 0 R] /ToUnicode {TOUNICODE} 0 R >>"
        ),
        None,
    );
    let mut widths = String::new();
    for (i, c) in chars.iter().enumerate() {
        widths.push_str(&format!("{} [{}] ", i + 1, width_of(*c)));
    }
    w.object(
        CIDFONT,
        &format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Charted-Glyphless \
             /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
             /FontDescriptor {DESCRIPTOR} 0 R /CIDToGIDMap /Identity /DW 500 /W [{widths}] >>"
        ),
        None,
    );
    w.object(
        DESCRIPTOR,
        "<< /Type /FontDescriptor /FontName /Charted-Glyphless /Flags 4 /FontBBox [0 -200 1000 800] \
         /ItalicAngle 0 /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 >>",
        None,
    );
    let mut cmap = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    for chunk in chars.iter().enumerate().collect::<Vec<_>>().chunks(100) {
        cmap.push_str(&format!("{} beginbfchar\n", chunk.len()));
        for (i, c) in chunk {
            cmap.push_str(&format!(
                "<{:04X}> <{}>\n",
                i + 1,
                utf16_hex(&c.to_string(), false)
            ));
        }
        cmap.push_str("endbfchar\n");
    }
    cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    w.object(
        TOUNICODE,
        "<< /Filter /FlateDecode >>",
        Some(&compress_to_vec_zlib(cmap.as_bytes(), 6)),
    );

    let title = opts.title.as_deref().unwrap_or("Scan");
    w.object(
        INFO,
        &format!(
            "<< /Title <{}> /Producer (Charted) >>",
            utf16_hex(title, true)
        ),
        None,
    );

    // Pages.
    for (i, page) in doc.pages.iter().enumerate() {
        let k = 72.0 / page.dpi.filter(|d| *d > 0).unwrap_or(300) as f32;
        let (wpt, hpt) = (page.width as f32 * k, page.height as f32 * k);
        let image = images.get(i);
        let mut cs = String::new();
        if image.is_some() {
            cs.push_str(&format!(
                "q {} 0 0 {} 0 0 cm /Im0 Do Q\n",
                num(wpt),
                num(hpt)
            ));
        }
        for wb in &pages_words[i] {
            let h = (wb.y1 - wb.y0) * k;
            let size = h.max(1.0);
            let natural: f32 = wb
                .text
                .chars()
                .map(|c| width_of(c) as f32 / 1000.0 * size)
                .sum();
            if natural <= 0.0 {
                continue;
            }
            let tz = (100.0 * (wb.x1 - wb.x0) * k / natural).clamp(1.0, 2000.0);
            let x = wb.x0 * k;
            let y = hpt - (wb.y1 - (wb.y1 - wb.y0) * 0.2) * k; // baseline just above the box bottom
            let mut drawn = visual_order(&wb.text);
            let spaced = !wb.text.chars().any(is_rtl_char)
                && !wb.text.chars().last().map_or(false, is_unspaced_char);
            if spaced {
                drawn.push(' ');
            }
            let hex: String = drawn
                .chars()
                .map(|c| format!("{:04X}", cid_of[&c]))
                .collect();
            cs.push_str(&format!(
                "BT /F1 {} Tf {} Tr {} Tz 1 0 0 1 {} {} Tm <{}> Tj ET\n",
                num(size),
                if image.is_some() { 3 } else { 0 },
                num(tz),
                num(x),
                num(y),
                hex
            ));
        }
        let pid = &ids[i];
        let xobj = pid
            .image
            .map_or(String::new(), |id| format!("/XObject << /Im0 {id} 0 R >>"));
        w.object(
            pid.page,
            &format!(
                "<< /Type /Page /Parent {PAGES} 0 R /MediaBox [0 0 {} {}] \
                 /Resources << /Font << /F1 {FONT} 0 R >> {xobj} >> /Contents {} 0 R >>",
                num(wpt),
                num(hpt),
                pid.content
            ),
            None,
        );
        w.object(
            pid.content,
            "<< /Filter /FlateDecode >>",
            Some(&compress_to_vec_zlib(cs.as_bytes(), 6)),
        );
        if let (Some(id), Some(img)) = (pid.image, image) {
            w.object(
                id,
                &format!(
                    "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray \
                     /BitsPerComponent 8 /Filter /FlateDecode >>",
                    img.width, img.height
                ),
                Some(&compress_to_vec_zlib(&img.data, 6)),
            );
        }
    }

    // Cross-reference table and trailer.
    let size = next;
    let xref_pos = w.buf.len();
    let mut xref = format!("xref\n0 {size}\n0000000000 65535 f \n");
    for id in 1..size {
        xref.push_str(&format!("{:010} 00000 n \n", w.offsets[&id]));
    }
    xref.push_str(&format!(
        "trailer\n<< /Size {size} /Root {CATALOG} 0 R /Info {INFO} 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n"
    ));
    w.buf.extend_from_slice(xref.as_bytes());
    Ok(w.buf)
}
