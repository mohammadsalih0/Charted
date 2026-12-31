use crate::items::{items, Item};
use charted_doc::ChartedDoc;

/// Escape text so Markdown shows it literally.
pub(crate) fn escape(text: &str) -> String {
    let mut s = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        if matches!(
            c,
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '~' | '&'
        ) {
            s.push('\\');
        }
        s.push(c);
    }
    // Characters that only matter at the start of a line.
    let t = s.trim_start();
    let lead = &s[..s.len() - t.len()];
    let first = t.chars().next();
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    let numbered = digits > 0 && matches!(t[digits..].chars().next(), Some('.') | Some(')'));
    let needs = matches!(
        first,
        Some('#') | Some('+') | Some('-') | Some('=') | Some('!')
    ) || numbered;
    if needs {
        if numbered {
            let (d, rest) = t.split_at(digits);
            return format!("{lead}{d}\\{rest}");
        }
        return format!("{lead}\\{t}");
    }
    s
}

/// Markdown. Titles become `#`, text blocks paragraphs (lines reflowed), tables
/// GFM tables (first row is the header), formulas `$$…$$` when LaTeX is known.
/// Running headers, footers and stamps are left out. Merged table cells are not expanded.
pub fn to_markdown(doc: &ChartedDoc) -> String {
    let mut parts: Vec<String> = Vec::new();
    for item in items(doc, false) {
        match item {
            Item::Heading { text, .. } => parts.push(format!("# {}", escape(&text))),
            Item::Paragraph { text, footnote, .. } => {
                let e = escape(&text);
                parts.push(if footnote {
                    format!("<sub>{e}</sub>")
                } else {
                    e
                });
            }
            Item::Table(rows) => {
                let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
                if cols == 0 {
                    continue;
                }
                let line = |r: &Vec<String>| {
                    let cells: Vec<String> = (0..cols)
                        .map(|i| escape(r.get(i).map_or("", |s| s.as_str())))
                        .collect();
                    format!("| {} |", cells.join(" | "))
                };
                let mut t = vec![
                    line(&rows[0]),
                    format!("| {} |", vec!["---"; cols].join(" | ")),
                ];
                t.extend(rows[1..].iter().map(line));
                parts.push(t.join("\n"));
            }
            Item::Formula(t) => parts.push(format!("$$\n{t}\n$$")),
            Item::Figure(c) => parts.push(match c {
                Some(c) => format!("*[Figure: {}]*", escape(&c)),
                None => "*[Figure]*".to_string(),
            }),
            Item::PageBreak => parts.push("---".to_string()),
            Item::Furniture(_) => {}
        }
    }
    let mut out = parts.join("\n\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}
