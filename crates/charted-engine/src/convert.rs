use crate::script::detect_script;
use crate::EngineLine;
use charted_doc::{Block, BlockKind, Line, Page, Polygon, Script, Word};
use charted_merge::{Candidate, LineHypothesis};

/// The merge candidate for one engine line.
pub fn to_candidate(engine: &str, line: &EngineLine) -> Candidate {
    Candidate {
        engine: engine.to_string(),
        text: line.text.clone(),
        confidence: line.confidence,
        char_confidences: line.char_confidences.clone(),
        nbest: line.nbest.clone(),
    }
}

/// A candidate plus its polygon, ready for `group_by_overlap`.
pub fn to_hypothesis(engine: &str, line: &EngineLine) -> LineHypothesis {
    LineHypothesis {
        polygon: line.polygon.clone(),
        candidate: to_candidate(engine, line),
    }
}

/// A document line straight from one engine's output (used when only one engine ran).
/// The engine's own line string is kept in `original_text`.
/// Words with no letters of their own (numbers, punctuation) take the line's script.
pub fn to_doc_line(engine: &str, line: &EngineLine) -> Line {
    let line_script = detect_script(&line.text);
    Line {
        words: line
            .words
            .iter()
            .map(|w| {
                let script = match detect_script(&w.text) {
                    Script::Unknown => line_script.clone(),
                    s => s,
                };
                let mut word = Word::new(
                    &w.text,
                    w.polygon.clone(),
                    w.confidence.clamp(0.0, 1.0),
                    script,
                );
                word.votes = vec![engine.to_string()];
                word
            })
            .collect(),
        polygon: line.polygon.clone(),
        direction: line.direction,
        original_text: Some(line.text.clone()),
    }
}

/// A page with one text block per paragraph the engine reported (one block for
/// everything if it reported none). No table or heading detection yet.
pub fn to_doc_page(
    engine: &str,
    index: u32,
    width: u32,
    height: u32,
    lines: &[EngineLine],
) -> Page {
    let blocks = lines
        .chunk_by(|a, b| a.paragraph == b.paragraph)
        .map(|group| {
            let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for b in group.iter().filter_map(|l| l.polygon.bbox()) {
                (x0, y0, x1, y1) = (x0.min(b.0), y0.min(b.1), x1.max(b.2), y1.max(b.3));
            }
            let polygon = if x0 <= x1 {
                Polygon::from_rect(x0, y0, x1, y1)
            } else {
                Polygon::default()
            };
            let lines = group.iter().map(|l| to_doc_line(engine, l)).collect();
            Block::text_block(BlockKind::Text, polygon, lines)
        })
        .collect();
    Page {
        index,
        width,
        height,
        dpi: None,
        orientation_degrees: 0,
        image: None,
        blocks,
    }
}
