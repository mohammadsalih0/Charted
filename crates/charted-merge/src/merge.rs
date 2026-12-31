use crate::align::{align, project};
use crate::{is_decimal_digit, nfc_chars, Candidate};
use charted_doc::WordFlag;
use std::collections::{BTreeMap, HashMap};

/// Per-engine error rates measured on validation data for one script.
/// An engine's vote weight is the log-odds of being right: ln((1-e)/e).
#[derive(Debug, Clone)]
pub struct EngineWeights {
    pub error_rates: HashMap<String, f64>,
    pub default_error_rate: f64,
}

impl Default for EngineWeights {
    /// Until real validation data exists every engine counts the same.
    fn default() -> Self {
        EngineWeights {
            error_rates: HashMap::new(),
            default_error_rate: 0.1,
        }
    }
}

impl EngineWeights {
    pub fn with_error_rate(mut self, engine: &str, rate: f64) -> Self {
        self.error_rates.insert(engine.to_string(), rate);
        self
    }

    pub fn weight(&self, engine: &str) -> f64 {
        let e = self
            .error_rates
            .get(engine)
            .copied()
            .unwrap_or(self.default_error_rate)
            .clamp(0.001, 0.5);
        ((1.0 - e) / e).ln().max(0.01)
    }
}

#[derive(Debug, Clone)]
pub struct MergeConfig {
    /// Accept the weighted winner at or above this combined confidence.
    pub accept_confidence: f32,
    /// Flag words whose confidence is below this.
    pub flag_below: f32,
    pub weights: EngineWeights,
}

impl Default for MergeConfig {
    fn default() -> Self {
        MergeConfig {
            accept_confidence: 0.9,
            flag_below: 0.85,
            weights: EngineWeights::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MergedWord {
    pub text: String,
    /// Character offsets into `MergeResult::text` (start inclusive, end exclusive).
    pub start: usize,
    pub end: usize,
    pub confidence: f32,
    pub flags: Vec<WordFlag>,
    /// Engines that agreed with every character of this word.
    pub voters: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MergeResult {
    pub text: String,
    /// Minimum agreement over the whole line.
    pub line_confidence: f32,
    pub words: Vec<MergedWord>,
    /// True when `line_confidence` is below the accept threshold.
    pub needs_adjudication: bool,
}

struct Prepared {
    engine: String,
    chars: Vec<char>,
    conf: Vec<f32>,
    line_conf: f32,
    weight: f64,
}

#[derive(Clone)]
struct CharInfo {
    ch: char,
    conf: f32,
    disagree: bool,
    digit: bool,
    voters: Vec<usize>,
}

#[derive(Default, Clone)]
struct Carry {
    conf: Option<f32>,
    disagree: bool,
    digit: bool,
}

impl Carry {
    fn absorb(&mut self, conf: f32, disagree: bool, digit: bool) {
        self.conf = Some(self.conf.map_or(conf, |c| c.min(conf)));
        self.disagree |= disagree;
        self.digit |= digit;
    }
}

fn prepare(c: &Candidate, cfg: &MergeConfig) -> Prepared {
    let chars = nfc_chars(&c.text);
    let line_conf = c.confidence.clamp(0.0, 1.0);
    let conf = match &c.char_confidences {
        Some(cc) if cc.len() == chars.len() && c.text.chars().count() == chars.len() => {
            cc.iter().map(|x| x.clamp(0.0, 1.0)).collect()
        }
        _ => vec![line_conf; chars.len()],
    };
    Prepared {
        engine: c.engine.clone(),
        chars,
        conf,
        line_conf,
        weight: cfg.weights.weight(&c.engine),
    }
}

/// Merge several engines' readings of one line. Returns `None` for no candidates.
pub fn merge_line(candidates: &[Candidate], cfg: &MergeConfig) -> Option<MergeResult> {
    if candidates.is_empty() {
        return None;
    }
    let prepared: Vec<Prepared> = candidates.iter().map(|c| prepare(c, cfg)).collect();
    let total_w: f64 = prepared.iter().map(|p| p.weight).sum();

    // Pivot: the most trusted candidate (weight times line confidence), first on ties.
    let mut pivot = 0;
    for (k, p) in prepared.iter().enumerate() {
        if p.weight * p.line_conf as f64
            > prepared[pivot].weight * prepared[pivot].line_conf as f64 + 1e-12
        {
            pivot = k;
        }
    }
    let n = prepared[pivot].chars.len();

    // Project every candidate onto the pivot.
    let projections: Vec<_> = prepared
        .iter()
        .enumerate()
        .map(|(k, p)| {
            if k == pivot {
                let slots = (0..n).map(Some).collect();
                crate::align::Projection {
                    slots,
                    gaps: vec![Vec::new(); n + 1],
                }
            } else {
                project(n, &align(&prepared[pivot].chars, &p.chars))
            }
        })
        .collect();

    let mut infos: Vec<CharInfo> = Vec::new();
    let mut carry = Carry::default();
    let mut line_conf = 1.0f32;

    for i in 0..=n {
        // Insertions before pivot character i.
        let mut gap_votes: BTreeMap<String, (f64, Vec<usize>)> = BTreeMap::new();
        let mut gap_conf: HashMap<usize, f32> = HashMap::new();
        for (k, proj) in projections.iter().enumerate() {
            let idxs = &proj.gaps[i];
            let s: String = idxs.iter().map(|&j| prepared[k].chars[j]).collect();
            let c = if idxs.is_empty() {
                prepared[k].line_conf
            } else {
                idxs.iter()
                    .map(|&j| prepared[k].conf[j])
                    .fold(1.0, f32::min)
            };
            gap_conf.insert(k, c);
            let e = gap_votes.entry(s).or_insert((0.0, vec![]));
            e.0 += prepared[k].weight * c as f64;
            e.1.push(k);
        }
        if gap_votes.len() > 1 {
            // Winner: highest weight; ties go to "no insertion" (the pivot's choice).
            let mut win_key = String::new();
            let mut win_w = gap_votes.get("").map_or(-1.0, |v| v.0);
            for (key, (w, _)) in &gap_votes {
                if *w > win_w + 1e-12 {
                    win_w = *w;
                    win_key = key.clone();
                }
            }
            let conf = (win_w / total_w).clamp(0.0, 1.0) as f32;
            line_conf = line_conf.min(conf);
            let digit = gap_votes.keys().any(|s| s.chars().any(is_decimal_digit));
            if win_key.is_empty() {
                carry.absorb(conf, true, digit);
            } else {
                let voters = gap_votes[&win_key].1.clone();
                let mut first = true;
                for ch in win_key.chars() {
                    let mut info = CharInfo {
                        ch,
                        conf,
                        disagree: true,
                        digit,
                        voters: voters.clone(),
                    };
                    if first {
                        apply_carry(&mut info, &mut carry);
                        first = false;
                    }
                    infos.push(info);
                }
            }
        }

        if i == n {
            break;
        }

        // Pivot character i, as every candidate saw it.
        let mut votes: BTreeMap<Option<char>, (f64, Vec<usize>)> = BTreeMap::new();
        for (k, proj) in projections.iter().enumerate() {
            let (key, c) = match proj.slots[i] {
                Some(j) => (Some(prepared[k].chars[j]), prepared[k].conf[j]),
                None => (None, prepared[k].line_conf),
            };
            let e = votes.entry(key).or_insert((0.0, vec![]));
            e.0 += prepared[k].weight * c as f64;
            e.1.push(k);
        }
        let pivot_key = Some(prepared[pivot].chars[i]);
        let mut win_key = pivot_key;
        let mut win_w = votes.get(&pivot_key).map_or(-1.0, |v| v.0);
        for (key, (w, _)) in &votes {
            if *w > win_w + 1e-12 {
                win_w = *w;
                win_key = *key;
            }
        }
        let conf = (win_w / total_w).clamp(0.0, 1.0) as f32;
        line_conf = line_conf.min(conf);
        let disagree = votes.len() > 1;
        let digit = disagree && votes.keys().any(|k| k.map_or(false, is_decimal_digit));
        match win_key {
            Some(ch) => {
                let mut info = CharInfo {
                    ch,
                    conf,
                    disagree,
                    digit,
                    voters: votes[&win_key].1.clone(),
                };
                apply_carry(&mut info, &mut carry);
                infos.push(info);
            }
            None => carry.absorb(conf, disagree, digit),
        }
    }

    // Anything still pending belongs to the last emitted character.
    if let (Some(last), Some(c)) = (infos.last_mut(), carry.conf) {
        last.conf = last.conf.min(c);
        last.disagree |= carry.disagree;
        last.digit |= carry.digit;
    }

    // Disagreement about whitespace (where words split) concerns both neighbours.
    for idx in 0..infos.len() {
        if infos[idx].ch.is_whitespace() && infos[idx].disagree {
            let (c, d, g) = (infos[idx].conf, infos[idx].disagree, infos[idx].digit);
            for nb in [idx.checked_sub(1), Some(idx + 1)].into_iter().flatten() {
                if let Some(o) = infos.get_mut(nb) {
                    if !o.ch.is_whitespace() {
                        o.conf = o.conf.min(c);
                        o.disagree |= d;
                        o.digit |= g;
                    }
                }
            }
        }
    }

    let text: String = infos.iter().map(|c| c.ch).collect();
    let words = build_words(&infos, &prepared, cfg);
    Some(MergeResult {
        text,
        line_confidence: line_conf,
        words,
        needs_adjudication: line_conf < cfg.accept_confidence,
    })
}

fn apply_carry(info: &mut CharInfo, carry: &mut Carry) {
    if let Some(c) = carry.conf.take() {
        info.conf = info.conf.min(c);
        info.disagree |= carry.disagree;
        info.digit |= carry.digit;
        *carry = Carry::default();
    }
}

fn build_words(infos: &[CharInfo], prepared: &[Prepared], cfg: &MergeConfig) -> Vec<MergedWord> {
    let mut words = Vec::new();
    let mut i = 0;
    while i < infos.len() {
        if infos[i].ch.is_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        while i < infos.len() && !infos[i].ch.is_whitespace() {
            i += 1;
        }
        let span = &infos[start..i];
        let confidence = span.iter().map(|c| c.conf).fold(1.0, f32::min);
        let mut flags = Vec::new();
        if confidence < cfg.flag_below {
            flags.push(WordFlag::LowConfidence);
        }
        if span.iter().any(|c| c.disagree) {
            flags.push(WordFlag::EngineDisagreement);
        }
        if span.iter().any(|c| c.digit) {
            flags.push(WordFlag::DigitsRule);
        }
        let mut voters: Vec<usize> = span[0].voters.clone();
        for c in &span[1..] {
            voters.retain(|v| c.voters.contains(v));
        }
        words.push(MergedWord {
            text: span.iter().map(|c| c.ch).collect(),
            start,
            end: i,
            confidence,
            flags,
            voters: voters
                .into_iter()
                .map(|k| prepared[k].engine.clone())
                .collect(),
        });
    }
    words
}
