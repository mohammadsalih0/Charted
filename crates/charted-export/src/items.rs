//! Flattens a document into simple items that every text-based export shares.

use charted_doc::{BlockKind, ChartedDoc, Line, TextDirection};

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Heading {
        text: String,
        rtl: bool,
    },
    Paragraph {
        text: String,
        rtl: bool,
        footnote: bool,
    },
    /// Rows of cell texts (merged cells are not expanded).
    Table(Vec<Vec<String>>),
    Formula(String),
    Figure(Option<String>),
    /// A line of page furniture: running header, footer, stamp.
    Furniture(String),
    PageBreak,
}

fn unspaced_boundary(prev: &Line, next: &Line) -> bool {
    match (prev.words.last(), next.words.first()) {
        (Some(a), Some(b)) => a.script.is_unspaced() && b.script.is_unspaced(),
        _ => false,
    }
}

/// Lines of one block with corrections applied.
pub fn block_lines(doc: &ChartedDoc, page: u32, block: u32) -> Vec<String> {
    let b = &doc.pages[page as usize].blocks[block as usize];
    (0..b.lines.len() as u32)
        .filter_map(|l| doc.effective_line_text(page, block, l))
        .collect()
}

/// A word hyphenated across two lines: letter, hyphen | lowercase letter.
/// A real compound broken at its own hyphen loses it too.
fn split_word(before: &str, after: &str) -> bool {
    let mut end = before.chars().rev();
    matches!(end.next(), Some('-' | '\u{2010}'))
        && end.next().is_some_and(char::is_alphabetic)
        && after.chars().next().is_some_and(char::is_lowercase)
}

/// Lines joined into one paragraph: spaces between lines, none between two
/// unspaced-script lines (Chinese, Japanese, Thai).
pub fn reflow(doc: &ChartedDoc, page: u32, block: u32) -> String {
    let b = &doc.pages[page as usize].blocks[block as usize];
    let texts = block_lines(doc, page, block);
    let mut out = String::new();
    for (i, t) in texts.iter().enumerate() {
        if t.is_empty() {
            continue;
        }
        if i > 0 && !out.is_empty() && !unspaced_boundary(&b.lines[i - 1], &b.lines[i]) {
            if split_word(&out, t) {
                out.pop(); // the hyphen that broke the word
            } else {
                out.push(' ');
            }
        }
        out.push_str(t);
    }
    out
}

fn is_rtl(b: &charted_doc::Block) -> bool {
    b.lines
        .first()
        .map_or(false, |l| l.direction == TextDirection::Rtl)
}

fn table_rows(b: &charted_doc::Block) -> Vec<Vec<String>> {
    let Some(t) = &b.table else { return vec![] };
    let rows = t
        .rows
        .max(t.cells.iter().map(|c| c.row + 1).max().unwrap_or(0)) as usize;
    let cols = t
        .cols
        .max(t.cells.iter().map(|c| c.col + 1).max().unwrap_or(0)) as usize;
    let mut grid = vec![vec![String::new(); cols]; rows];
    for c in &t.cells {
        let text = c
            .lines
            .iter()
            .map(|l| l.text())
            .collect::<Vec<_>>()
            .join(" ");
        grid[c.row as usize][c.col as usize] = text;
    }
    grid
}

pub fn items(doc: &ChartedDoc, include_furniture: bool) -> Vec<Item> {
    let mut out = Vec::new();
    for (pi, page) in doc.pages.iter().enumerate() {
        if pi > 0 {
            out.push(Item::PageBreak);
        }
        for (bi, b) in page.blocks.iter().enumerate() {
            let (p, bl) = (pi as u32, bi as u32);
            match b.kind {
                BlockKind::Header | BlockKind::Footer | BlockKind::Stamp => {
                    let t = reflow(doc, p, bl);
                    if include_furniture && !t.is_empty() {
                        out.push(Item::Furniture(t));
                    }
                }
                BlockKind::Title => {
                    let t = reflow(doc, p, bl);
                    if !t.is_empty() {
                        out.push(Item::Heading {
                            text: t,
                            rtl: is_rtl(b),
                        });
                    }
                }
                BlockKind::Text | BlockKind::Footnote => {
                    let t = reflow(doc, p, bl);
                    if !t.is_empty() {
                        out.push(Item::Paragraph {
                            text: t,
                            rtl: is_rtl(b),
                            footnote: b.kind == BlockKind::Footnote,
                        });
                    }
                }
                BlockKind::Formula => {
                    let t = b.latex.clone().unwrap_or_else(|| reflow(doc, p, bl));
                    if !t.is_empty() {
                        out.push(Item::Formula(t));
                    }
                }
                BlockKind::Figure => {
                    let caption = reflow(doc, p, bl);
                    out.push(Item::Figure(if caption.is_empty() {
                        None
                    } else {
                        Some(caption)
                    }));
                }
                BlockKind::Table => {
                    let rows = table_rows(b);
                    if !rows.is_empty() {
                        out.push(Item::Table(rows));
                    }
                }
            }
        }
    }
    out
}
