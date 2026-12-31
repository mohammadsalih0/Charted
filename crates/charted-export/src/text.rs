use crate::items::{block_lines, items, Item};
use charted_doc::{BlockKind, ChartedDoc};

/// Plain text. Everything is included (headers and footers too) so the file is
/// a complete record. Blocks are separated by a blank line and keep the scan's
/// own line breaks; pages are separated by a form feed, as `pdftotext` does.
/// Table cells are separated by tabs.
pub fn to_txt(doc: &ChartedDoc) -> String {
    let mut pages: Vec<Vec<String>> = vec![vec![]];
    // Walk blocks directly so line breaks survive; use items only for tables.
    for (pi, page) in doc.pages.iter().enumerate() {
        if pi > 0 {
            pages.push(vec![]);
        }
        for (bi, b) in page.blocks.iter().enumerate() {
            let chunk = match b.kind {
                BlockKind::Table => {
                    let tables: Vec<Item> = items_for_block(doc, pi, bi);
                    tables
                        .into_iter()
                        .filter_map(|i| match i {
                            Item::Table(rows) => Some(
                                rows.iter()
                                    .map(|r| r.join("\t"))
                                    .collect::<Vec<_>>()
                                    .join("\n"),
                            ),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                }
                BlockKind::Formula if b.latex.is_some() => b.latex.clone().unwrap(),
                _ => block_lines(doc, pi as u32, bi as u32).join("\n"),
            };
            if !chunk.trim().is_empty() {
                pages.last_mut().unwrap().push(chunk);
            }
        }
    }
    let mut out = pages
        .iter()
        .map(|p| p.join("\n\n"))
        .collect::<Vec<_>>()
        .join("\n\u{c}\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Text for reading and pasting: each paragraph on one line, a blank line
/// between paragraphs. Unlike [`to_txt`], the scan's line breaks are not kept.
pub fn to_reading_text(doc: &ChartedDoc) -> String {
    let parts: Vec<String> = items(doc, true)
        .into_iter()
        .filter_map(|item| match item {
            Item::Heading { text, .. } | Item::Paragraph { text, .. } => Some(text),
            Item::Furniture(t) | Item::Formula(t) => Some(t),
            Item::Figure(caption) => caption,
            Item::Table(rows) => Some(
                rows.iter()
                    .map(|r| r.join("\t"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Item::PageBreak => None,
        })
        .collect();
    parts.join("\n\n")
}

fn items_for_block(doc: &ChartedDoc, page: usize, block: usize) -> Vec<Item> {
    // Build a one-block document view for the table so the table logic stays in one place.
    let mut single = doc.clone();
    single.pages = vec![doc.pages[page].clone()];
    single.pages[0].index = 0;
    single.pages[0].blocks = vec![doc.pages[page].blocks[block].clone()];
    single.corrections.clear();
    items(&single, true)
}
