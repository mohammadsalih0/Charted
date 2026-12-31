use super::*;
use crate::dataset::load_image;
use crate::metrics::{digit_value, lev, norm};
use charted_doc::{Polygon, TextDirection};
use charted_engine::{
    Engine, EngineError, EngineInfo, EngineKind, EngineLine, EngineWord, GrayImage,
};
use charted_merge::MergeConfig;
use std::path::Path;

// ---------- metrics: expected values computed with the Python kit's metrics.py ----------

struct Py {
    r: &'static str,
    h: &'static str,
    ref_chars: usize,
    cer: f64,
    cer_ns: f64,
    wer: f64,
    digit: Option<f64>,
    ratio: f64,
    homoglyph: usize,
}

fn py_cases() -> Vec<Py> {
    vec![
        Py {
            r: "Total due: 1250 dollars",
            h: "Total due: 1280 dollars",
            ref_chars: 23,
            cer: 0.043478260869565216,
            cer_ns: 0.05,
            wer: 0.25,
            digit: Some(0.25),
            ratio: 1.0,
            homoglyph: 0,
        },
        Py {
            r: "فاتورة الكهرباء ١٢٣",
            h: "\u{200f}فاتورة  الكهرباء ١٢٤\u{200f}",
            ref_chars: 19,
            cer: 0.05263157894736842,
            cer_ns: 0.058823529411764705,
            wer: 0.3333333333333333,
            digit: Some(0.3333333333333333),
            ratio: 1.0,
            homoglyph: 0,
        },
        Py {
            r: "增值税发票 金额一百元",
            h: "增值税发票金额一百元",
            ref_chars: 11,
            cer: 0.09090909090909091,
            cer_ns: 0.0,
            wer: 1.0,
            digit: None,
            ratio: 0.9090909090909091,
            homoglyph: 0,
        },
        Py {
            r: "Привет мир",
            h: "Пpивет мир",
            ref_chars: 10,
            cer: 0.1,
            cer_ns: 0.1111111111111111,
            wer: 0.5,
            digit: None,
            ratio: 1.0,
            homoglyph: 1,
        },
        Py {
            r: "می\u{200c}خواهم",
            h: "میخواهم",
            ref_chars: 8,
            cer: 0.125,
            cer_ns: 0.125,
            wer: 1.0,
            digit: None,
            ratio: 0.875,
            homoglyph: 0,
        },
        Py {
            r: "",
            h: "anything",
            ref_chars: 0,
            cer: 8.0,
            cer_ns: 8.0,
            wer: 1.0,
            digit: None,
            ratio: 8.0,
            homoglyph: 0,
        },
        Py {
            r: "abc",
            h: "",
            ref_chars: 3,
            cer: 1.0,
            cer_ns: 1.0,
            wer: 1.0,
            digit: None,
            ratio: 0.0,
            homoglyph: 0,
        },
        Py {
            r: "caf\u{e9} 2024",
            h: "cafe\u{301}   2024",
            ref_chars: 9,
            cer: 0.0,
            cer_ns: 0.0,
            wer: 0.0,
            digit: Some(0.0),
            ratio: 1.0,
            homoglyph: 0,
        },
    ]
}

#[test]
fn metrics_match_the_python_kit_exactly() {
    for c in py_cases() {
        let m = score(c.r, c.h);
        let ctx = format!("{:?} vs {:?}", c.r, c.h);
        assert_eq!(m.ref_chars, c.ref_chars, "{ctx}");
        assert!(
            (m.cer - c.cer).abs() < 1e-12,
            "cer {ctx}: {} vs {}",
            m.cer,
            c.cer
        );
        assert!((m.cer_nospace - c.cer_ns).abs() < 1e-12, "cer_ns {ctx}");
        assert!((m.wer - c.wer).abs() < 1e-12, "wer {ctx}");
        assert_eq!(
            m.digit_cer.is_some(),
            c.digit.is_some(),
            "digit presence {ctx}"
        );
        if let (Some(a), Some(b)) = (m.digit_cer, c.digit) {
            assert!((a - b).abs() < 1e-12, "digit {ctx}");
        }
        assert!((m.len_ratio - c.ratio).abs() < 1e-12, "ratio {ctx}");
        assert_eq!(m.homoglyph_words, c.homoglyph, "homoglyph {ctx}");
    }
}

#[test]
fn lev_and_norm_basics() {
    assert_eq!(lev(&['a', 'b', 'c'], &['a', 'c']), 1);
    assert_eq!(lev::<char>(&[], &['a', 'b']), 2);
    assert_eq!(lev(&["a", "b"], &["a", "b"]), 0);
    assert_eq!(norm("  a \t b\n\u{200f}c "), "a b c");
    assert_eq!(norm("e\u{301}"), "\u{e9}");
    assert!(norm("می\u{200c}خواهم").contains('\u{200c}'));
    assert_eq!(digit_value('٣'), Some(3));
    assert_eq!(digit_value('۷'), Some(7));
    assert_eq!(digit_value('९'), Some(9));
    assert_eq!(digit_value('x'), None);
}

#[test]
fn scripts_of_the_reference_are_counted() {
    let m = score("abc Привет", "");
    assert_eq!(m.scripts.get("LATIN"), Some(&3));
    assert_eq!(m.scripts.get("CYRILLIC"), Some(&6));
}

// ---------- dataset ----------

fn write_dataset(dir: &Path, rows: &[(&str, &str, &[&str], &[&str])]) {
    std::fs::create_dir_all(dir.join("images")).unwrap();
    std::fs::create_dir_all(dir.join("texts")).unwrap();
    let mut manifest = String::new();
    for (id, text, langs, tags) in rows {
        let img = GrayImage::new(60, 40, (0..2400).map(|i| (i % 251) as u8).collect()).unwrap();
        std::fs::write(dir.join(format!("images/{id}.pgm")), img.to_pgm()).unwrap();
        std::fs::write(dir.join(format!("texts/{id}.txt")), text).unwrap();
        manifest.push_str(&format!(
            "{{\"id\":\"{id}\",\"image\":\"images/{id}.pgm\",\"text\":\"texts/{id}.txt\",\"langs\":{},\"tags\":{}}}\n",
            serde_json::to_string(langs).unwrap(),
            serde_json::to_string(tags).unwrap()
        ));
    }
    std::fs::write(dir.join("manifest.jsonl"), manifest).unwrap();
}

#[test]
fn manifest_loading_and_validation() {
    let d = tempfile::tempdir().unwrap();
    write_dataset(
        d.path(),
        &[
            ("a", "x", &["en"], &["photo"]),
            ("b", "y", &["ar", "en"], &[]),
        ],
    );
    let s = load_manifest(d.path()).unwrap();
    assert_eq!(s.len(), 2);
    assert_eq!(s[1].langs, vec!["ar", "en"]);
    assert!(s[1].tags.is_empty());

    let bad = |content: &str| {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("manifest.jsonl"), content).unwrap();
        load_manifest(d.path()).unwrap_err().to_string()
    };
    assert!(bad("{not json}\n").contains("line 1"));
    let row = "{\"id\":\"a\",\"image\":\"i\",\"text\":\"t\",\"langs\":[\"en\"]}\n";
    assert!(bad(&format!("{row}{row}")).contains("duplicate id"));
    assert!(
        bad("{\"id\":\"a\",\"image\":\"i\",\"text\":\"t\",\"langs\":[]}\n")
            .contains("langs is empty")
    );
    assert!(load_manifest(Path::new("/nonexistent-dir")).is_err());
}

#[test]
fn images_load_from_pgm_and_png() {
    let d = tempfile::tempdir().unwrap();
    write_dataset(d.path(), &[("a", "x", &["en"], &[])]);
    let s = &load_manifest(d.path()).unwrap()[0];
    let img = load_image(d.path(), s).unwrap();
    assert_eq!((img.width, img.height), (60, 40));
    // PNG: encode a small gradient and read it back as grayscale.
    let png = d.path().join("images/p.png");
    image::GrayImage::from_fn(8, 4, |x, y| image::Luma([(x * 30 + y) as u8]))
        .save(&png)
        .unwrap();
    let mut s2 = s.clone();
    s2.image = "images/p.png".into();
    let g = load_image(d.path(), &s2).unwrap();
    assert_eq!((g.width, g.height), (8, 4));
    assert_eq!(g.data[1], 30);
    s2.image = "images/missing.png".into();
    assert!(load_image(d.path(), &s2).is_err());
    std::fs::write(d.path().join("images/bad.png"), b"not an image").unwrap();
    s2.image = "images/bad.png".into();
    assert!(load_image(d.path(), &s2).is_err());
}

// ---------- runner with fake engines ----------

struct Fake {
    name: &'static str,
    lines: Vec<(&'static str, f32)>,
    fail: bool,
}

impl Engine for Fake {
    fn info(&self) -> EngineInfo {
        EngineInfo {
            name: self.name.into(),
            version: "0".into(),
            license: "MIT",
            kind: EngineKind::Page,
        }
    }
    fn languages(&self) -> charted_engine::Result<Vec<String>> {
        Ok(vec!["en".into()])
    }
    fn recognize_page(
        &self,
        _i: &GrayImage,
        _l: &[&str],
    ) -> charted_engine::Result<Vec<EngineLine>> {
        if self.fail {
            return Err(EngineError::Failed {
                code: Some(1),
                stderr: "boom".into(),
            });
        }
        Ok(self
            .lines
            .iter()
            .enumerate()
            .map(|(i, (t, c))| {
                let y = 10.0 + i as f32 * 50.0;
                let poly = Polygon::from_rect(10.0, y, 400.0, y + 30.0);
                EngineLine {
                    paragraph: None,
                    polygon: poly.clone(),
                    text: t.to_string(),
                    confidence: *c,
                    words: vec![EngineWord {
                        text: t.to_string(),
                        polygon: poly,
                        confidence: *c,
                    }],
                    direction: TextDirection::Ltr,
                    char_confidences: None,
                    nbest: vec![],
                }
            })
            .collect())
    }
}

fn opts<'a>(d: &'a Path, out: &'a Path, force: bool) -> RunOptions<'a> {
    RunOptions {
        dataset: d,
        out,
        force,
        merge: MergeConfig::default(),
    }
}

#[test]
fn runner_scores_resumes_and_forces() {
    let d = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    write_dataset(
        d.path(),
        &[
            ("a", "hello world\nsecond line", &["en"], &["photo"]),
            ("b", "other", &["en"], &[]),
        ],
    );
    let samples = load_manifest(d.path()).unwrap();
    let e = Fake {
        name: "fake",
        lines: vec![("hello world", 0.9), ("second line", 0.9)],
        fail: false,
    };
    let recs = run_engine("fake", &e, &opts(d.path(), out.path(), false), &samples).unwrap();
    assert_eq!(recs.len(), 2);
    let a = recs.iter().find(|r| r.id == "a").unwrap();
    assert_eq!(a.metrics.as_ref().unwrap().cer, 0.0);
    assert_eq!(a.tags, vec!["photo"]);
    assert!(
        recs.iter()
            .find(|r| r.id == "b")
            .unwrap()
            .metrics
            .as_ref()
            .unwrap()
            .cer
            > 1.0
    );
    // Resume: nothing left to do.
    assert!(
        run_engine("fake", &e, &opts(d.path(), out.path(), false), &samples)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        std::fs::read_to_string(out.path().join("fake.jsonl"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    // Force: redo everything, file is rewritten rather than appended.
    assert_eq!(
        run_engine("fake", &e, &opts(d.path(), out.path(), true), &samples)
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        std::fs::read_to_string(out.path().join("fake.jsonl"))
            .unwrap()
            .lines()
            .count(),
        2
    );
}

#[test]
fn engine_errors_and_missing_files_are_recorded_not_hidden() {
    let d = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    write_dataset(
        d.path(),
        &[("a", "x", &["en"], &[]), ("b", "y", &["en"], &[])],
    );
    std::fs::remove_file(d.path().join("texts/b.txt")).unwrap();
    let samples = load_manifest(d.path()).unwrap();
    let bad = Fake {
        name: "bad",
        lines: vec![],
        fail: true,
    };
    let recs = run_engine("bad", &bad, &opts(d.path(), out.path(), false), &samples).unwrap();
    assert!(recs[0].error.as_ref().unwrap().contains("boom"));
    assert!(recs[0].metrics.is_none());
    assert!(recs[1].error.as_ref().unwrap().contains("texts/b.txt"));
}

#[test]
fn merged_run_can_beat_a_single_engine() {
    let d = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    write_dataset(
        d.path(),
        &[("a", "Total due 1250 dollars\nThank you", &["en"], &[])],
    );
    let samples = load_manifest(d.path()).unwrap();
    let a = Fake {
        name: "a",
        lines: vec![("Total due 1250 dollars", 0.9), ("Thank you", 0.9)],
        fail: false,
    };
    let b = Fake {
        name: "b",
        lines: vec![("Total due 1250 dollars", 0.9), ("Thank yon", 0.9)],
        fail: false,
    };
    let c = Fake {
        name: "c",
        lines: vec![("Total due 1260 dollars", 0.9), ("Thank you", 0.9)],
        fail: false,
    };
    let o = opts(d.path(), out.path(), false);
    let alone = run_engine("b", &b, &o, &samples).unwrap();
    assert!(alone[0].metrics.as_ref().unwrap().cer > 0.0);
    let merged = run_combined("merged", &[("a", &a), ("b", &b), ("c", &c)], &o, &samples).unwrap();
    let m = merged[0].metrics.as_ref().unwrap();
    assert_eq!(
        m.cer, 0.0,
        "majority vote should repair both single-engine mistakes: {:?}",
        merged[0].hyp
    );
    assert_eq!(
        merged[0].hyp.as_deref(),
        Some("Total due 1250 dollars\nThank you")
    );
}

// ---------- report ----------

#[test]
fn report_has_all_sections_and_reads_python_style_records() {
    let d = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    write_dataset(
        d.path(),
        &[
            ("a", "hello", &["en"], &["photo"]),
            ("b", "salut", &["fr", "en"], &["scan"]),
        ],
    );
    let samples = load_manifest(d.path()).unwrap();
    let e = Fake {
        name: "fake",
        lines: vec![("hello", 0.9)],
        fail: false,
    };
    run_engine("fake", &e, &opts(d.path(), out.path(), false), &samples).unwrap();
    // A record as the Python kit writes it when the engine failed.
    std::fs::write(
        out.path().join("py.jsonl"),
        "{\"id\": \"a\", \"langs\": [\"en\"], \"tags\": [], \"engine\": \"py\", \"error\": \"no model\", \"seconds\": 0.5, \"peak_children_rss_mb\": 12.0}\n",
    )
    .unwrap();
    report::write_report(out.path()).unwrap();
    let md = std::fs::read_to_string(out.path().join("report.md")).unwrap();
    for needle in [
        "# Bake-off report",
        "## Overall",
        "## By language group (mean CER)",
        "## By tag (mean CER)",
        "## Worst 10: fake",
        "Errors for py: a: no model",
        "| en+fr |",
    ] {
        assert!(md.contains(needle), "report lacks {needle:?}:\n{md}");
    }
    let csv = std::fs::read_to_string(out.path().join("report.csv")).unwrap();
    assert!(csv.starts_with("view,group,engine,n,mean_cer\n"));
    assert!(csv.contains("By tag,photo,fake,1,0"), "{csv}");
}
