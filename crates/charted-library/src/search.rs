use crate::store::{Library, ScanId};
use crate::Result;
use rusqlite::params;

/// Private-use markers around matched text in snippets; the UI swaps them for styling.
pub const SNIPPET_START: char = '\u{E000}';
pub const SNIPPET_END: char = '\u{E001}';

#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub scan_id: ScanId,
    /// Zero-based page index.
    pub page: u32,
    pub snippet: String,
}

/// Scripts written without spaces need the trigram index (or substring search).
fn is_unspaced_char(c: char) -> bool {
    matches!(c,
        '\u{0E00}'..='\u{0E7F}'   // Thai
        | '\u{0E80}'..='\u{0EFF}' // Lao
        | '\u{1000}'..='\u{109F}' // Myanmar
        | '\u{1780}'..='\u{17FF}' // Khmer
        | '\u{3040}'..='\u{30FF}' // Hiragana, Katakana
        | '\u{3400}'..='\u{4DBF}' // CJK extension A
        | '\u{4E00}'..='\u{9FFF}' // CJK unified
        | '\u{F900}'..='\u{FAFF}' // CJK compatibility
        | '\u{20000}'..='\u{2FA1F}' // CJK extensions B and later
    )
}

fn quote(token: &str) -> String {
    format!("\"{}\"", token.replace('"', "\"\""))
}

impl Library {
    /// Full-text search over non-deleted scans. Words are matched as whole words
    /// (the last one also as a prefix, for search-as-you-type). Text in Chinese,
    /// Japanese, Thai, Lao, Khmer and Myanmar is matched as substrings through the
    /// trigram index; terms shorter than three characters fall back to a slower
    /// substring scan.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        let tokens: Vec<&str> = query.split_whitespace().collect();
        if tokens.is_empty() || limit == 0 {
            return Ok(vec![]);
        }
        let unspaced = tokens.iter().any(|t| t.chars().any(is_unspaced_char));
        if !unspaced {
            let last = tokens.len() - 1;
            let expr = tokens
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    if i == last {
                        format!("{}*", quote(t))
                    } else {
                        quote(t)
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            return self.fts("page_fts", &expr, limit);
        }
        if tokens.iter().all(|t| t.chars().count() >= 3) {
            let expr = tokens
                .iter()
                .map(|t| quote(t))
                .collect::<Vec<_>>()
                .join(" ");
            return self.fts("page_tri", &expr, limit);
        }
        self.like_search(&tokens, limit)
    }

    fn fts(&self, table: &str, expr: &str, limit: usize) -> Result<Vec<SearchHit>> {
        // `table` is one of two constants chosen above, never user input.
        let sql = format!(
            "SELECT p.scan_id, p.page, snippet({table}, 0, '{s}', '{e}', '…', 12)
             FROM {table} JOIN pages p ON p.id = {table}.rowid
             JOIN scans s ON s.id = p.scan_id
             WHERE {table} MATCH ?1 AND s.deleted_at IS NULL
             ORDER BY rank, s.updated_at DESC, p.page LIMIT ?2",
            s = SNIPPET_START,
            e = SNIPPET_END
        );
        let mut stmt = self.conn().prepare(&sql)?;
        let rows = stmt.query_map(params![expr, limit as i64], |r| {
            Ok(SearchHit {
                scan_id: ScanId(r.get(0)?),
                page: r.get::<_, i64>(1)? as u32,
                snippet: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    fn like_search(&self, tokens: &[&str], limit: usize) -> Result<Vec<SearchHit>> {
        let mut sql = String::from(
            "SELECT p.scan_id, p.page, p.text FROM pages p JOIN scans s ON s.id = p.scan_id
             WHERE s.deleted_at IS NULL",
        );
        for i in 0..tokens.len() {
            sql.push_str(&format!(" AND p.text LIKE ?{} ESCAPE '\\'", i + 1));
        }
        sql.push_str(&format!(
            " ORDER BY s.updated_at DESC, p.page LIMIT {}",
            limit
        ));
        let patterns: Vec<String> = tokens
            .iter()
            .map(|t| {
                format!(
                    "%{}%",
                    t.replace('\\', "\\\\")
                        .replace('%', "\\%")
                        .replace('_', "\\_")
                )
            })
            .collect();
        let mut stmt = self.conn().prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(patterns.iter()), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        let mut hits = vec![];
        for row in rows {
            let (id, page, text) = row?;
            hits.push(SearchHit {
                scan_id: ScanId(id),
                page: page as u32,
                snippet: make_snippet(&text, tokens[0]),
            });
        }
        Ok(hits)
    }
}

fn make_snippet(text: &str, needle: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let n: Vec<char> = needle.chars().collect();
    let pos = (0..chars.len().saturating_sub(n.len()) + 1)
        .find(|&i| chars[i..].starts_with(&n[..]))
        .unwrap_or(0);
    let start = pos.saturating_sub(12);
    let end = (pos + n.len() + 12).min(chars.len());
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    out.extend(&chars[start..pos]);
    out.push(SNIPPET_START);
    out.extend(&chars[pos..(pos + n.len()).min(chars.len())]);
    out.push(SNIPPET_END);
    out.extend(&chars[(pos + n.len()).min(chars.len())..end]);
    if end < chars.len() {
        out.push('…');
    }
    out
}
