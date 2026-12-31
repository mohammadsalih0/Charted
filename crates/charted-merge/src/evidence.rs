use crate::align::{align, Op};
use crate::{nfc_chars, Candidate};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    /// The proposed text has a character no engine produced at that place.
    UnsupportedChar { position: usize, ch: char },
    /// The proposed text drops a character that no engine dropped.
    UnsupportedDeletion { base_position: usize, ch: char },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvidenceVerdict {
    Accepted,
    Rejected(Vec<Violation>),
}

impl EvidenceVerdict {
    pub fn is_accepted(&self) -> bool {
        matches!(self, EvidenceVerdict::Accepted)
    }
}

/// The evidence rule. `base` is the weighted winner from `merge_line`;
/// `proposed` is what an adjudicator returned. It is accepted if it equals one
/// candidate or n-best string exactly, or if every character it changed relative
/// to `base` appears at that place in some engine's output or n-best list.
/// Alignment is deterministic and the check is conservative: when in doubt it rejects.
pub fn check_evidence(candidates: &[Candidate], base: &str, proposed: &str) -> EvidenceVerdict {
    let base_c = nfc_chars(base);
    let prop_c = nfc_chars(proposed);

    let sources: Vec<Vec<char>> = candidates
        .iter()
        .flat_map(|c| std::iter::once(&c.text).chain(c.nbest.iter()))
        .map(|s| nfc_chars(s))
        .collect();

    if prop_c == base_c || sources.iter().any(|s| *s == prop_c) {
        return EvidenceVerdict::Accepted;
    }

    // What the engines say at each base position (None = engine dropped it) and gap.
    let n = base_c.len();
    let mut slots: Vec<HashSet<Option<char>>> =
        base_c.iter().map(|&c| HashSet::from([Some(c)])).collect();
    let mut gaps: Vec<HashSet<char>> = vec![HashSet::new(); n + 1];
    for src in &sources {
        let mut consumed = 0usize;
        for op in align(&base_c, src) {
            match op {
                Op::Match(i, _) => consumed = i + 1,
                Op::Sub(i, j) => {
                    slots[i].insert(Some(src[j]));
                    consumed = i + 1;
                }
                Op::Del(i) => {
                    slots[i].insert(None);
                    consumed = i + 1;
                }
                Op::Ins(j) => {
                    gaps[consumed].insert(src[j]);
                }
            }
        }
    }

    let mut violations = Vec::new();
    let mut consumed = 0usize;
    for op in align(&base_c, &prop_c) {
        match op {
            Op::Match(i, _) => consumed = i + 1,
            Op::Sub(i, j) => {
                if !slots[i].contains(&Some(prop_c[j])) {
                    violations.push(Violation::UnsupportedChar {
                        position: j,
                        ch: prop_c[j],
                    });
                }
                consumed = i + 1;
            }
            Op::Del(i) => {
                if !slots[i].contains(&None) {
                    violations.push(Violation::UnsupportedDeletion {
                        base_position: i,
                        ch: base_c[i],
                    });
                }
                consumed = i + 1;
            }
            Op::Ins(j) => {
                if !gaps[consumed].contains(&prop_c[j]) {
                    violations.push(Violation::UnsupportedChar {
                        position: j,
                        ch: prop_c[j],
                    });
                }
            }
        }
    }
    if violations.is_empty() {
        EvidenceVerdict::Accepted
    } else {
        EvidenceVerdict::Rejected(violations)
    }
}
