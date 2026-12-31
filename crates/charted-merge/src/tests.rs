use super::*;
use charted_doc::{Polygon, WordFlag};

fn cfg() -> MergeConfig {
    MergeConfig::default()
}

fn m(cands: &[Candidate]) -> MergeResult {
    merge_line(cands, &cfg()).unwrap()
}

#[test]
fn no_candidates_gives_none() {
    assert!(merge_line(&[], &cfg()).is_none());
}

#[test]
fn single_candidate_passes_through() {
    let r = m(&[Candidate::new("e2", "hello world", 0.97)]);
    assert_eq!(r.text, "hello world");
    assert!((r.line_confidence - 0.97).abs() < 1e-6);
    assert!(!r.needs_adjudication);
    assert_eq!(r.words.len(), 2);
    assert_eq!((r.words[1].start, r.words[1].end), (6, 11));
    assert_eq!(r.words[0].voters, vec!["e2"]);
}

#[test]
fn full_agreement_is_accepted_without_flags() {
    let r = m(&[
        Candidate::new("e1", "Invoice 2024", 0.99),
        Candidate::new("e2", "Invoice 2024", 0.98),
        Candidate::new("e3", "Invoice 2024", 0.99),
    ]);
    assert_eq!(r.text, "Invoice 2024");
    assert!(!r.needs_adjudication);
    assert!(r.words.iter().all(|w| w.flags.is_empty()));
    assert_eq!(r.words[0].voters.len(), 3);
}

#[test]
fn majority_wins_and_the_line_is_disputed() {
    let r = m(&[
        Candidate::new("e1", "the cat sat", 0.95),
        Candidate::new("e2", "the cot sat", 0.95),
        Candidate::new("e3", "the cat sat", 0.95),
    ]);
    assert_eq!(r.text, "the cat sat");
    assert!(r.needs_adjudication);
    let cat = &r.words[1];
    assert!(cat.flags.contains(&WordFlag::EngineDisagreement));
    assert!(cat.flags.contains(&WordFlag::LowConfidence));
    assert!(!cat.flags.contains(&WordFlag::DigitsRule));
    assert_eq!(cat.voters, vec!["e1", "e3"]);
    assert!(r.words[0].flags.is_empty());
}

#[test]
fn weights_let_a_strong_engine_outvote_two_weak_ones() {
    let weights = EngineWeights::default()
        .with_error_rate("strong", 0.01)
        .with_error_rate("weak1", 0.3)
        .with_error_rate("weak2", 0.3);
    let c = MergeConfig {
        weights,
        ..MergeConfig::default()
    };
    let r = merge_line(
        &[
            Candidate::new("weak1", "colour", 0.9),
            Candidate::new("weak2", "colour", 0.9),
            Candidate::new("strong", "color", 0.9),
        ],
        &c,
    )
    .unwrap();
    assert_eq!(r.text, "color");
}

#[test]
fn digits_rule_flags_even_when_confidence_is_high() {
    // A very reliable engine and a weak one disagree on one digit.
    let weights = EngineWeights::default()
        .with_error_rate("a", 0.001)
        .with_error_rate("b", 0.4);
    let c = MergeConfig {
        weights,
        ..MergeConfig::default()
    };
    let r = merge_line(
        &[
            Candidate::new("a", "Total 1250", 0.99),
            Candidate::new("b", "Total 1280", 0.99),
        ],
        &c,
    )
    .unwrap();
    assert_eq!(r.text, "Total 1250");
    assert!(
        r.line_confidence >= 0.9,
        "confidence was {}",
        r.line_confidence
    );
    assert!(!r.needs_adjudication);
    let num = &r.words[1];
    assert!(num.flags.contains(&WordFlag::DigitsRule));
    assert!(!r.words[0].flags.contains(&WordFlag::DigitsRule));
}

#[test]
fn letter_disagreement_does_not_trigger_the_digits_rule() {
    let r = m(&[
        Candidate::new("a", "cat", 0.99),
        Candidate::new("b", "cot", 0.99),
    ]);
    assert!(!r.words[0].flags.contains(&WordFlag::DigitsRule));
    assert!(r.words[0].flags.contains(&WordFlag::EngineDisagreement));
}

#[test]
fn digits_rule_covers_other_scripts_and_dropped_digits() {
    let r = m(&[
        Candidate::new("a", "\u{06F1}\u{06F2}\u{06F3}", 0.99),
        Candidate::new("b", "\u{06F1}\u{06F2}\u{06F4}", 0.99),
    ]);
    assert!(r.words[0].flags.contains(&WordFlag::DigitsRule));
    // One engine drops a digit entirely.
    let r = m(&[
        Candidate::new("a", "tel 5551234", 0.99),
        Candidate::new("b", "tel 555123", 0.99),
    ]);
    assert!(r.words[1].flags.contains(&WordFlag::DigitsRule));
}

#[test]
fn insertions_and_deletions_are_voted() {
    let r = m(&[
        Candidate::new("e1", "helo", 0.95),
        Candidate::new("e2", "hello", 0.95),
        Candidate::new("e3", "hello", 0.95),
    ]);
    assert_eq!(r.text, "hello");
    assert!(r.words[0].flags.contains(&WordFlag::EngineDisagreement));
    let r = m(&[
        Candidate::new("e1", "hello", 0.95),
        Candidate::new("e2", "helo", 0.95),
        Candidate::new("e3", "helo", 0.95),
    ]);
    assert_eq!(r.text, "helo");
}

#[test]
fn ties_go_to_the_pivot_and_are_deterministic() {
    let a = Candidate::new("a", "cat", 0.9);
    let b = Candidate::new("b", "cot", 0.9);
    assert_eq!(m(&[a.clone(), b.clone()]).text, "cat");
    assert_eq!(m(&[b.clone(), a.clone()]).text, "cot");
    assert_eq!(m(&[a.clone(), b.clone()]), m(&[a, b]));
}

#[test]
fn word_split_disagreement_flags_both_neighbours() {
    let r = m(&[
        Candidate::new("a", "ab cd", 0.99),
        Candidate::new("b", "abcd", 0.99),
        Candidate::new("c", "ab cd", 0.99),
    ]);
    assert_eq!(r.text, "ab cd");
    assert!(r
        .words
        .iter()
        .all(|w| w.flags.contains(&WordFlag::EngineDisagreement)));
}

#[test]
fn a_doubtful_space_does_not_taint_the_word_before_it() {
    // One engine, one doubtful space character: neighbours keep their own confidence.
    let c = Candidate::new("a", "good bad", 0.99)
        .with_char_confidences(vec![0.99, 0.99, 0.99, 0.99, 0.3, 0.99, 0.99, 0.99]);
    let r = m(&[c]);
    assert!(r.words[0].flags.is_empty());
    assert!(r.words[1].flags.is_empty());
}

#[test]
fn nfc_makes_equivalent_spellings_agree() {
    let r = m(&[
        Candidate::new("a", "caf\u{e9}", 0.99),
        Candidate::new("b", "cafe\u{301}", 0.99),
    ]);
    assert_eq!(r.text, "caf\u{e9}");
    assert!(r.words[0].flags.is_empty());
    assert!(!r.needs_adjudication);
}

#[test]
fn persian_zwnj_is_kept() {
    let t = "می\u{200C}خواهم";
    let r = m(&[Candidate::new("a", t, 0.98), Candidate::new("b", t, 0.97)]);
    assert_eq!(r.text, t);
    assert!(r.text.contains('\u{200C}'));
}

#[test]
fn turkish_dotted_and_dotless_i_are_distinct() {
    let r = m(&[
        Candidate::new("a", "ISPARTA ılık", 0.99),
        Candidate::new("b", "İSPARTA ilik", 0.99),
    ]);
    assert!(r
        .words
        .iter()
        .any(|w| w.flags.contains(&WordFlag::EngineDisagreement)));
}

#[test]
fn per_character_confidence_flags_only_the_doubtful_word() {
    let c = Candidate::new("a", "good bad", 0.99)
        .with_char_confidences(vec![0.99, 0.99, 0.99, 0.99, 0.99, 0.99, 0.4, 0.99]);
    let r = m(&[c]);
    assert!(r.words[0].flags.is_empty());
    assert!(r.words[1].flags.contains(&WordFlag::LowConfidence));
    assert!((r.words[1].confidence - 0.4).abs() < 1e-6);
}

#[test]
fn mismatched_char_confidences_are_ignored() {
    let c = Candidate::new("a", "abc", 0.9).with_char_confidences(vec![0.1]);
    let r = m(&[c]);
    assert!((r.line_confidence - 0.9).abs() < 1e-6);
}

#[test]
fn empty_lines_merge_to_empty() {
    let r = m(&[Candidate::new("a", "", 0.9), Candidate::new("b", "", 0.9)]);
    assert_eq!(r.text, "");
    assert!(r.words.is_empty());
}

/// Small deterministic generator so the randomized tests need no dependencies.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn string(&mut self, alphabet: &[char], max: usize) -> String {
        let len = (self.next() as usize) % (max + 1);
        (0..len)
            .map(|_| alphabet[(self.next() as usize) % alphabet.len()])
            .collect()
    }
}

#[test]
fn merge_never_invents_characters_and_is_stable_on_agreement() {
    let alphabet: Vec<char> = "ab 12٣é".chars().collect();
    let mut rng = Lcg(42);
    for _ in 0..300 {
        let n = 1 + (rng.next() as usize) % 4;
        let cands: Vec<Candidate> = (0..n)
            .map(|k| {
                Candidate::new(
                    &format!("e{k}"),
                    &rng.string(&alphabet, 12),
                    0.5 + (rng.next() % 50) as f32 / 100.0,
                )
            })
            .collect();
        let r = m(&cands);
        let pool: std::collections::HashSet<char> =
            cands.iter().flat_map(|c| nfc_chars(&c.text)).collect();
        assert!(
            r.text.chars().all(|c| pool.contains(&c)),
            "invented a char: {cands:?} -> {:?}",
            r.text
        );
        assert!((0.0..=1.0).contains(&r.line_confidence));
        // Every word's offsets slice the text.
        let chars: Vec<char> = r.text.chars().collect();
        for w in &r.words {
            assert_eq!(chars[w.start..w.end].iter().collect::<String>(), w.text);
        }
        // Identical candidates always reproduce themselves.
        let same: Vec<Candidate> = (0..n)
            .map(|k| Candidate::new(&format!("e{k}"), &cands[0].text, 0.99))
            .collect();
        assert_eq!(m(&same).text, nfc(&cands[0].text));
    }
}

fn nfc(s: &str) -> String {
    nfc_chars(s).into_iter().collect()
}

// ---- evidence rule ----

fn disputed() -> Vec<Candidate> {
    vec![
        Candidate::new("e1", "Total 1250 due", 0.9).with_nbest(&["Total 1256 due"]),
        Candidate::new("e2", "Total 1280 due", 0.9),
        Candidate::new("e3", "Tota1 1250 due", 0.9),
    ]
}

#[test]
fn evidence_accepts_an_existing_candidate_or_nbest() {
    let c = disputed();
    assert!(check_evidence(&c, "Total 1250 due", "Total 1280 due").is_accepted());
    assert!(check_evidence(&c, "Total 1250 due", "Total 1256 due").is_accepted());
}

#[test]
fn evidence_accepts_a_mix_of_supported_changes() {
    let c = disputed();
    // "l" from e1/e2 at the 'Tota?' spot is already the base; digit 8 from e2, nothing invented.
    assert!(check_evidence(&c, "Tota1 1250 due", "Total 1280 due").is_accepted());
    // A mix that equals no single candidate: letter fix from e1, digit from e2.
    let c2 = vec![
        Candidate::new("e1", "Tota1 1250", 0.9),
        Candidate::new("e2", "Total 1280", 0.9),
    ];
    assert!(check_evidence(&c2, "Tota1 1250", "Total 1280").is_accepted());
    let c3 = vec![
        Candidate::new("e1", "Total 1250", 0.9),
        Candidate::new("e2", "Tota1 1280", 0.9),
    ];
    // base is e1; proposal takes the 8 from e2 only: supported.
    assert!(check_evidence(&c3, "Total 1250", "Total 1280").is_accepted());
}

#[test]
fn evidence_rejects_a_hallucinated_character() {
    let c = disputed();
    let v = check_evidence(&c, "Total 1250 due", "Total 1750 due");
    match v {
        EvidenceVerdict::Rejected(vs) => {
            assert_eq!(
                vs,
                vec![Violation::UnsupportedChar {
                    position: 7,
                    ch: '7'
                }]
            );
        }
        _ => panic!("should reject"),
    }
}

#[test]
fn evidence_rejects_unsupported_insertions_and_deletions() {
    let c = vec![
        Candidate::new("e1", "color", 0.9),
        Candidate::new("e2", "colour", 0.9),
    ];
    // 'u' inserted by e2 is supported; 'z' is not.
    assert!(check_evidence(&c, "color", "colour").is_accepted());
    assert!(!check_evidence(&c, "color", "colzour").is_accepted());
    // Dropping a letter nobody dropped.
    let v = check_evidence(&c, "color", "colr");
    assert!(
        matches!(v, EvidenceVerdict::Rejected(ref vs) if matches!(vs[0], Violation::UnsupportedDeletion { .. }))
    );
    // Wiping the line out entirely is not evidence-backed.
    assert!(!check_evidence(&c, "color", "").is_accepted());
}

#[test]
fn evidence_is_normalization_insensitive() {
    let c = vec![Candidate::new("e1", "caf\u{e9}", 0.9)];
    assert!(check_evidence(&c, "caf\u{e9}", "cafe\u{301}").is_accepted());
}

#[test]
fn evidence_fuzz_nothing_outside_the_pool_is_accepted() {
    let alphabet: Vec<char> = "abcde 123".chars().collect();
    let mut rng = Lcg(7);
    for _ in 0..300 {
        let cands: Vec<Candidate> = (0..3)
            .map(|k| Candidate::new(&format!("e{k}"), &rng.string(&alphabet, 8), 0.9))
            .collect();
        let base = rng.string(&alphabet, 8);
        let mut proposed = rng.string(&alphabet, 8);
        proposed.push('Z'); // 'Z' is in no engine's output
        assert!(!check_evidence(&cands, &base, &proposed).is_accepted());
    }
}

// ---- grouping ----

fn hyp(engine: &str, rect: (f32, f32, f32, f32), text: &str) -> LineHypothesis {
    LineHypothesis {
        polygon: Polygon::from_rect(rect.0, rect.1, rect.2, rect.3),
        candidate: Candidate::new(engine, text, 0.9),
    }
}

#[test]
fn grouping_joins_overlapping_lines_from_different_engines() {
    let hyps = vec![
        hyp("e1", (0.0, 0.0, 100.0, 10.0), "line one"),
        hyp("e1", (0.0, 20.0, 100.0, 30.0), "line two"),
        hyp("e2", (2.0, 1.0, 102.0, 11.0), "line one"),
        hyp("e2", (1.0, 21.0, 99.0, 31.0), "line two"),
        hyp("e3", (0.0, 0.0, 100.0, 10.0), "line one"),
    ];
    let g = group_by_overlap(&hyps, DEFAULT_GROUP_IOU);
    assert_eq!(g, vec![vec![0, 2, 4], vec![1, 3]]);
}

#[test]
fn grouping_threshold_is_strict_and_engines_never_share_a_group() {
    // IoU is exactly 1/3 for a half-shifted box: below 0.5, so separate.
    let hyps = vec![
        hyp("e1", (0.0, 0.0, 10.0, 10.0), "a"),
        hyp("e2", (5.0, 0.0, 15.0, 10.0), "a"),
    ];
    assert_eq!(group_by_overlap(&hyps, 0.5).len(), 2);
    assert_eq!(group_by_overlap(&hyps, 0.3).len(), 1);
    // The same engine twice on the same spot stays in two groups.
    let hyps = vec![
        hyp("e1", (0.0, 0.0, 10.0, 10.0), "a"),
        hyp("e1", (0.0, 0.0, 10.0, 10.0), "b"),
    ];
    assert_eq!(group_by_overlap(&hyps, 0.5).len(), 2);
}

#[test]
fn full_pipeline_dispute_then_evidence() {
    let cands = disputed();
    let r = m(&cands);
    assert_eq!(r.text, "Total 1250 due");
    assert!(r.needs_adjudication);
    let digits_word = r.words.iter().find(|w| w.text == "1250").unwrap();
    assert!(digits_word.flags.contains(&WordFlag::DigitsRule));
    assert!(check_evidence(&cands, &r.text, "Total 1250 due").is_accepted());
    assert!(!check_evidence(&cands, &r.text, "Total 9250 due").is_accepted());
}
