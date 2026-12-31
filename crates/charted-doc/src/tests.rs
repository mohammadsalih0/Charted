use super::*;
use serde_json::json;

fn rect() -> Polygon {
    Polygon::from_rect(0.0, 0.0, 10.0, 10.0)
}

fn sample() -> ChartedDoc {
    let mut doc = ChartedDoc::new("doc-1", ProcessingMode::Best, "m1");
    let mut w2 = Word::new("wor1d", rect(), 0.6, Script::Latin);
    w2.flags.push(WordFlag::LowConfidence);
    let line = Line {
        words: vec![Word::new("hello", rect(), 0.99, Script::Latin), w2],
        polygon: rect(),
        direction: TextDirection::Ltr,
        original_text: Some("hello wor1d".into()),
    };
    doc.pages.push(Page {
        index: 0,
        width: 100,
        height: 100,
        dpi: Some(300),
        orientation_degrees: 0,
        image: None,
        blocks: vec![Block::text_block(BlockKind::Text, rect(), vec![line])],
    });
    doc
}

#[test]
fn json_round_trip_is_lossless() {
    let doc = sample();
    let back = ChartedDoc::from_json(&doc.to_json()).unwrap();
    assert_eq!(doc, back);
}

#[test]
fn rejects_future_and_missing_versions() {
    let future = json!({"schema_version": SCHEMA_VERSION + 1});
    assert!(matches!(
        migrate(future),
        Err(DocError::FutureVersion { .. })
    ));
    assert!(matches!(migrate(json!({})), Err(DocError::BadVersion)));
    assert!(matches!(
        migrate(json!({"schema_version": 0})),
        Err(DocError::BadVersion)
    ));
    assert!(matches!(migrate(json!([1])), Err(DocError::NotAnObject)));
}

#[test]
fn current_version_passes_through_migrate_unchanged() {
    let v = serde_json::to_value(sample()).unwrap();
    assert_eq!(migrate(v.clone()).unwrap(), v);
}

#[test]
fn words_are_normalized_to_nfc() {
    let w = Word::new("e\u{301}", rect(), 1.0, Script::Latin);
    assert_eq!(w.text, "\u{e9}");
}

#[test]
fn validate_catches_non_nfc_and_bad_confidence() {
    let mut doc = sample();
    doc.pages[0].blocks[0].lines[0].words[0].text = "e\u{301}".into();
    assert!(doc.validate().is_err());
    let mut doc = sample();
    doc.pages[0].blocks[0].lines[0].words[0].confidence = 1.5;
    assert!(doc.validate().is_err());
    let mut doc = sample();
    doc.pages[0].index = 3;
    assert!(doc.validate().is_err());
}

#[test]
fn corrections_overlay_keeps_original() {
    let mut doc = sample();
    assert_eq!(doc.page_text(0).unwrap(), "hello wor1d");
    doc.correct_word(0, 0, 0, 1, "world").unwrap();
    assert_eq!(doc.page_text(0).unwrap(), "hello world");
    assert_eq!(doc.pages[0].blocks[0].lines[0].words[1].text, "wor1d");
    assert_eq!(doc.corrections[0].original, "wor1d");
    // Correcting again replaces, and keeps the recognizer text as original.
    doc.correct_word(0, 0, 0, 1, "World").unwrap();
    assert_eq!(doc.corrections.len(), 1);
    assert_eq!(doc.corrections[0].original, "wor1d");
    // Setting it back to the recognizer text removes the correction.
    doc.correct_word(0, 0, 0, 1, "wor1d").unwrap();
    assert!(doc.corrections.is_empty());
    assert!(doc.correct_word(0, 0, 0, 9, "x").is_err());
}

#[test]
fn flagged_words_skip_corrected_ones() {
    let mut doc = sample();
    assert_eq!(doc.flagged_words(), vec![(0, 0, 0, 1)]);
    doc.correct_word(0, 0, 0, 1, "world").unwrap();
    assert!(doc.flagged_words().is_empty());
}

#[test]
fn unspaced_scripts_join_without_space() {
    let line = Line {
        words: vec![
            Word::new("你好", rect(), 1.0, Script::Han),
            Word::new("世界", rect(), 1.0, Script::Han),
            Word::new("ok", rect(), 1.0, Script::Latin),
        ],
        polygon: rect(),
        direction: TextDirection::Ltr,
        original_text: None,
    };
    assert_eq!(line.text(), "你好世界 ok");
}

#[test]
fn dangling_correction_fails_validation() {
    let mut doc = sample();
    doc.corrections.push(Correction {
        page: 0,
        block: 0,
        line: 0,
        word: 7,
        original: "a".into(),
        corrected: "b".into(),
    });
    assert!(doc.validate().is_err());
}

#[test]
fn iou_exact_for_convex_shapes() {
    let a = Polygon::from_rect(0.0, 0.0, 10.0, 10.0);
    let b = Polygon::from_rect(5.0, 0.0, 15.0, 10.0);
    assert!((a.iou(&b) - 1.0 / 3.0).abs() < 1e-4);
    assert!((a.iou(&a) - 1.0).abs() < 1e-4);
    let far = Polygon::from_rect(50.0, 50.0, 60.0, 60.0);
    assert_eq!(a.iou(&far), 0.0);
    // Orientation of the vertex list must not matter.
    let mut rev = b.clone();
    rev.0.reverse();
    assert!((a.iou(&rev) - 1.0 / 3.0).abs() < 1e-4);
}

#[test]
fn iou_handles_rotated_quads() {
    // A diamond inside a square: area 50 vs 100.
    let sq = Polygon::from_rect(0.0, 0.0, 10.0, 10.0);
    let diamond = Polygon(vec![
        Point::new(5.0, 0.0),
        Point::new(10.0, 5.0),
        Point::new(5.0, 10.0),
        Point::new(0.0, 5.0),
    ]);
    assert!((sq.iou(&diamond) - 0.5).abs() < 1e-4);
}

#[test]
fn degenerate_polygons_do_not_panic() {
    let empty = Polygon::default();
    assert_eq!(empty.iou(&rect()), 0.0);
    let line = Polygon(vec![Point::new(0.0, 0.0), Point::new(5.0, 5.0)]);
    assert_eq!(line.iou(&rect()), 0.0);
}
