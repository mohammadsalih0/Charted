//! Tesseract through its command-line program. This is the adapter used on Linux
//! and in tests; on Android the same `parse_tsv` sits behind the linked library.

use crate::lang::{charted_code, tesseract_code};
use crate::script::{detect_script, is_rtl};
use crate::{
    Engine, EngineError, EngineInfo, EngineKind, EngineLine, EngineWord, GrayImage, Result,
};
use charted_doc::{Point, Polygon, TextDirection};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct Tesseract {
    binary: PathBuf,
    tessdata: Option<PathBuf>,
    /// Page segmentation mode: 3 = automatic (default), 6 = one uniform block, 7 = single line.
    pub psm: u8,
    pub timeout: Duration,
    installed: Mutex<Option<Vec<String>>>,
}

impl Default for Tesseract {
    fn default() -> Self {
        Tesseract::new("tesseract")
    }
}

impl Tesseract {
    pub fn new(binary: impl Into<PathBuf>) -> Self {
        Tesseract {
            binary: binary.into(),
            tessdata: None,
            psm: 3,
            timeout: Duration::from_secs(180),
            installed: Mutex::new(None),
        }
    }

    pub fn with_tessdata(mut self, dir: impl Into<PathBuf>) -> Self {
        self.tessdata = Some(dir.into());
        self
    }

    fn command(&self) -> Command {
        let mut c = Command::new(&self.binary);
        if let Some(d) = &self.tessdata {
            c.env("TESSDATA_PREFIX", d);
        }
        // One thread per run is faster for small inputs and keeps the phone cool.
        c.env("OMP_THREAD_LIMIT", "1");
        c
    }

    /// Installed model names (Tesseract's own names, e.g. "eng", "chi_sim").
    fn installed_models(&self) -> Result<Vec<String>> {
        if let Some(v) = self.installed.lock().unwrap().clone() {
            return Ok(v);
        }
        let out = self
            .command()
            .arg("--list-langs")
            .output()
            .map_err(|e| EngineError::Unavailable(format!("{}: {e}", self.binary.display())))?;
        if !out.status.success() {
            return Err(EngineError::Failed {
                code: out.status.code(),
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            });
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let models: Vec<String> = text
            .lines()
            .skip(1) // "List of available languages ..."
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && l != "osd")
            .collect();
        *self.installed.lock().unwrap() = Some(models.clone());
        Ok(models)
    }

    fn model_arg(&self, languages: &[&str]) -> Result<String> {
        if languages.is_empty() {
            return Err(EngineError::LanguageUnavailable("(none requested)".into()));
        }
        let installed = self.installed_models()?;
        let mut parts = Vec::new();
        for l in languages {
            match tesseract_code(l) {
                Some(t) if installed.iter().any(|m| m == t) => parts.push(t),
                _ => return Err(EngineError::LanguageUnavailable((*l).to_string())),
            }
        }
        Ok(parts.join("+"))
    }

    fn run(&self, image: &GrayImage, languages: &[&str], psm: u8) -> Result<Vec<EngineLine>> {
        let model = self.model_arg(languages)?; // still reports missing languages for blank input
        if image.is_blank() {
            return Ok(vec![]);
        }
        let dir = tempfile::tempdir()?;
        let input = dir.path().join("in.pgm");
        let out_base = dir.path().join("out");
        let err_path = dir.path().join("err.txt");
        std::fs::write(&input, image.to_pgm())?;
        let mut child = self
            .command()
            .arg(&input)
            .arg(&out_base)
            .args(["-l", &model, "--psm", &psm.to_string(), "tsv"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&err_path)?)
            .spawn()
            .map_err(|e| EngineError::Unavailable(format!("{}: {e}", self.binary.display())))?;
        let start = Instant::now();
        let status = loop {
            if let Some(s) = child.try_wait()? {
                break s;
            }
            if start.elapsed() > self.timeout {
                let _ = child.kill();
                let _ = child.wait();
                return Err(EngineError::Failed {
                    code: None,
                    stderr: "timed out".into(),
                });
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        if !status.success() {
            return Err(EngineError::Failed {
                code: status.code(),
                stderr: std::fs::read_to_string(&err_path).unwrap_or_default(),
            });
        }
        let tsv = std::fs::read_to_string(out_base.with_extension("tsv"))?;
        parse_tsv(&tsv)
    }
}

impl Engine for Tesseract {
    fn info(&self) -> EngineInfo {
        let version = self
            .command()
            .arg("--version")
            .output()
            .ok()
            .and_then(|o| {
                // Older versions print to stderr, newer to stdout.
                let t = String::from_utf8_lossy(if o.stdout.is_empty() {
                    &o.stderr
                } else {
                    &o.stdout
                })
                .into_owned();
                t.lines()
                    .next()
                    .map(|l| l.trim().trim_start_matches("tesseract ").to_string())
            })
            .unwrap_or_else(|| "unknown".into());
        EngineInfo {
            name: "tesseract".into(),
            version,
            license: "Apache-2.0",
            kind: EngineKind::Page,
        }
    }

    fn languages(&self) -> Result<Vec<String>> {
        Ok(self
            .installed_models()?
            .iter()
            .filter_map(|m| charted_code(m))
            .map(String::from)
            .collect())
    }

    fn recognize_page(&self, image: &GrayImage, languages: &[&str]) -> Result<Vec<EngineLine>> {
        let lines = self.run(image, languages, self.psm)?;
        Ok(match arabic_only(languages) {
            Some(only) => restore_arabic(lines, &self.run(image, &only, self.psm)?),
            None => lines,
        })
    }

    fn recognize_line(&self, image: &GrayImage, languages: &[&str]) -> Result<EngineLine> {
        let mut lines = self.run(image, languages, 7)?;
        match lines.len() {
            0 => Ok(EngineLine {
                polygon: Polygon::from_rect(0.0, 0.0, image.width as f32, image.height as f32),
                text: String::new(),
                confidence: 0.0,
                words: vec![],
                direction: TextDirection::Ltr,
                paragraph: None,
                char_confidences: None,
                nbest: vec![],
            }),
            1 => Ok(lines.remove(0)),
            _ => Ok(merge_lines(lines)),
        }
    }
}

/// Join several lines Tesseract produced for one crop into a single line.
fn merge_lines(lines: Vec<EngineLine>) -> EngineLine {
    let words: Vec<EngineWord> = lines.iter().flat_map(|l| l.words.clone()).collect();
    build_line(words, None)
}

fn rect(left: f32, top: f32, w: f32, h: f32) -> Polygon {
    Polygon(vec![
        Point::new(left, top),
        Point::new(left + w, top),
        Point::new(left + w, top + h),
        Point::new(left, top + h),
    ])
}

/// A character from a script written without spaces (Chinese, Japanese, Thai), or
/// CJK / fullwidth punctuation.
fn unspaced_class(c: char) -> bool {
    crate::script::script_of_char(c).map_or(false, |s| s.is_unspaced())
        || matches!(c as u32, 0x3000..=0x303F | 0xFF00..=0xFFEF)
}

/// Whether to put a space between two neighbouring TSV words. Tesseract's TSV drops
/// its own spacing information. Two characters of unspaced scripts (Chinese,
/// Japanese, Thai, CJK punctuation) never get a space: their boxes are tight to the
/// ink, so gaps between them mean nothing. Between such a character and anything
/// else (a number, a Latin word) a gap wider than a quarter of the line height is a
/// space. Elsewhere (Latin, Cyrillic, Arabic, ...) TSV words are space-separated by definition.
fn space_between(prev: &EngineWord, next: &EngineWord, line_height: f32) -> bool {
    let a = prev.text.chars().last().map_or(false, unspaced_class);
    let b = next.text.chars().next().map_or(false, unspaced_class);
    if a && b {
        return false;
    }
    if !a && !b {
        return true;
    }
    match (prev.polygon.bbox(), next.polygon.bbox()) {
        (Some(p), Some(n)) => (n.0 - p.2).max(p.0 - n.2) > 0.25 * line_height,
        _ => true,
    }
}

fn build_line(words: Vec<EngineWord>, boxed: Option<Polygon>) -> EngineLine {
    let mut text = String::new();
    let mut char_conf: Vec<f32> = Vec::new();
    let (mut weighted, mut total) = (0.0f32, 0usize);
    let line_script = detect_script(
        &words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
    );
    // The line box is the reliable height; single word boxes can be wildly off for CJK.
    let line_height = boxed.as_ref().and_then(|p| p.bbox()).map_or_else(
        || {
            let mut h: Vec<f32> = words
                .iter()
                .filter_map(|w| w.polygon.bbox())
                .map(|b| b.3 - b.1)
                .collect();
            h.sort_by(|a, b| a.partial_cmp(b).unwrap());
            h.get(h.len() / 2).copied().unwrap_or(1.0)
        },
        |b| (b.3 - b.1).max(1.0),
    );
    for (i, w) in words.iter().enumerate() {
        let n = w.text.chars().count();
        if i > 0 && space_between(&words[i - 1], w, line_height) {
            text.push(' ');
            // A space is as doubtful as the less certain of the words around it.
            char_conf.push(w.confidence.min(words[i - 1].confidence));
        }
        text.push_str(&w.text);
        char_conf.extend(std::iter::repeat(w.confidence).take(n));
        weighted += w.confidence * n as f32;
        total += n;
    }
    let confidence = if total == 0 {
        0.0
    } else {
        weighted / total as f32
    };
    let polygon = boxed.unwrap_or_else(|| union_box(&words));
    EngineLine {
        polygon,
        text,
        confidence,
        words,
        paragraph: None,
        direction: if is_rtl(&line_script) {
            TextDirection::Rtl
        } else {
            TextDirection::Ltr
        },
        char_confidences: Some(char_conf),
        nbest: vec![],
    }
}

fn union_box(words: &[EngineWord]) -> Polygon {
    let mut b: Option<(f32, f32, f32, f32)> = None;
    for w in words {
        if let Some(r) = w.polygon.bbox() {
            b = Some(match b {
                None => r,
                Some(o) => (o.0.min(r.0), o.1.min(r.1), o.2.max(r.2), o.3.max(r.3)),
            });
        }
    }
    b.map_or_else(Polygon::default, |(x0, y0, x1, y1)| {
        Polygon::from_rect(x0, y0, x1, y1)
    })
}

/// A lone mark Tesseract has almost no faith in: an edge of a box or picture.
fn is_speck(text: &str, confidence_percent: f32) -> bool {
    confidence_percent < 15.0 && text.chars().count() == 1 && !text.chars().all(char::is_numeric)
}

/// The height and vertical centre of a line's typical word, which one oversized
/// box cannot distort.
fn body(line: &EngineLine) -> Option<(f32, f32)> {
    let mut b: Vec<_> = line.words.iter().filter_map(|w| w.polygon.bbox()).collect();
    b.sort_by(|a, b| (a.3 - a.1).total_cmp(&(b.3 - b.1)));
    b.get(b.len() / 2).map(|m| (m.3 - m.1, (m.1 + m.3) / 2.0))
}

/// Lines set further apart than running text usually is.
fn widely_spaced(prev: &EngineLine, next: &EngineLine) -> bool {
    matches!((body(prev), body(next)), (Some((h, py)), Some((_, ny))) if ny - py > 2.3 * h)
}

/// Whether the line break after `prev` was chosen: the spacing is wide and the
/// first word of `next` would have fitted at the end of `prev`.
fn stops_early(prev: &EngineLine, next: &EngineLine, extent: Option<&(f32, f32)>) -> bool {
    let (Some((h, _)), Some(&(left, right))) = (body(prev), extent) else {
        return false;
    };
    let (Some(p), Some(first)) = (prev.polygon.bbox(), next.words.first().and_then(|w| w.polygon.bbox())) else {
        return false;
    };
    let room = if prev.direction == TextDirection::Rtl { p.0 - left } else { right - p.2 };
    widely_spaced(prev, next) && room > (first.2 - first.0) + 0.5 * h
}

/// Whether `next` reads on from `prev`: similar size, normal line spacing,
/// aligned on the reading side, and not an indented start after a full stop.
fn follows(prev: &EngineLine, next: &EngineLine) -> bool {
    let (Some((ph, py)), Some((nh, ny))) = (body(prev), body(next)) else {
        return false;
    };
    let (Some(p), Some(n)) = (prev.polygon.bbox(), next.polygon.bbox()) else {
        return false;
    };
    let h = ph.max(nh);
    let indent = if next.direction == TextDirection::Rtl {
        p.2 - n.2
    } else {
        n.0 - p.0
    };
    let ended = prev.text.ends_with(['.', '!', '?', ':', '\u{3002}', '\u{6D4}', '\u{61F}']);
    h <= 1.4 * ph.min(nh)
        && ny > py
        && ny - py <= 2.0 * h
        && indent.abs() <= 1.8 * h
        && !(ended && indent > 0.8 * h)
}

/// With an Arabic-script language and English loaded together, Tesseract often
/// reads a short Arabic word as made-up Latin. Returns the languages to read a
/// second time without the Latin ones, or `None` if the mix does not arise.
pub(crate) fn arabic_only<'a>(languages: &[&'a str]) -> Option<Vec<&'a str>> {
    let arabic: Vec<&str> = languages.iter().copied().filter(|l| matches!(*l, "ar" | "fa" | "ur")).collect();
    (!arabic.is_empty() && arabic.len() < languages.len()).then_some(arabic)
}

/// Put back the Arabic words that the Arabic-only reading found where the mixed
/// reading has Latin letters.
pub(crate) fn restore_arabic(mixed: Vec<EngineLine>, arabic: &[EngineLine]) -> Vec<EngineLine> {
    let overlap = |a: &EngineWord, b: &EngineWord| match (a.polygon.bbox(), b.polygon.bbox()) {
        (Some(p), Some(q)) => {
            let shared = (p.2.min(q.2) - p.0.max(q.0)).max(0.0) * (p.3.min(q.3) - p.1.max(q.1)).max(0.0);
            let area = |r: (f32, f32, f32, f32)| (r.2 - r.0) * (r.3 - r.1);
            shared / (area(p) + area(q) - shared).max(1.0)
        }
        _ => 0.0,
    };
    mixed
        .into_iter()
        .map(|line| {
            let mut changed = false;
            let words: Vec<EngineWord> = line
                .words
                .iter()
                .map(|w| {
                    if !w.text.chars().any(|c| c.is_ascii_alphabetic()) {
                        return w.clone();
                    }
                    let found = arabic.iter().flat_map(|l| &l.words).find(|a| {
                        overlap(a, w) > 0.5
                            && a.text.chars().any(|c| matches!(c, '\u{621}'..='\u{6D3}'))
                            && !a.text.chars().any(|c| c.is_ascii_alphabetic())
                            && (a.confidence >= 0.8 || (w.confidence < 0.6 && a.confidence + 0.05 >= w.confidence))
                    });
                    changed |= found.is_some();
                    found.unwrap_or(w).clone()
                })
                .collect();
            if !changed {
                return line;
            }
            let mut rebuilt = build_line(words, Some(line.polygon));
            rebuilt.paragraph = line.paragraph;
            rebuilt
        })
        .collect()
}

/// Parse Tesseract's TSV output into lines. Level 4 rows give line boxes, level 5
/// rows give words; rows with confidence -1 or blank text are layout rows or noise
/// and are skipped. Confidence is scaled from 0..100 to 0..1.
pub fn parse_tsv(tsv: &str) -> Result<Vec<EngineLine>> {
    let mut rows = tsv.lines();
    let header = rows
        .next()
        .ok_or_else(|| EngineError::BadOutput("empty TSV".into()))?;
    if !header.starts_with("level\tpage_num") {
        return Err(EngineError::BadOutput("unexpected TSV header".into()));
    }
    type Key = (u32, u32, u32);
    let mut order: Vec<Key> = Vec::new();
    let mut line_boxes: std::collections::HashMap<Key, Polygon> = Default::default();
    let mut line_words: std::collections::HashMap<Key, Vec<EngineWord>> = Default::default();
    for row in rows {
        let row = row.trim_end_matches('\r');
        if row.is_empty() {
            continue;
        }
        let f: Vec<&str> = row.splitn(12, '\t').collect();
        if f.len() < 11 {
            return Err(EngineError::BadOutput(format!("short TSV row: {row:?}")));
        }
        let num = |i: usize| -> Result<f32> {
            f[i].parse::<f32>()
                .map_err(|_| EngineError::BadOutput(format!("bad number {:?}", f[i])))
        };
        let level = num(0)? as u32;
        let key: Key = (num(2)? as u32, num(3)? as u32, num(4)? as u32);
        let (left, top, w, h) = (num(6)?, num(7)?, num(8)?, num(9)?);
        match level {
            4 => {
                line_boxes.insert(key, rect(left, top, w, h));
                if !order.contains(&key) {
                    order.push(key);
                }
            }
            5 => {
                let conf = num(10)?;
                let text = f.get(11).copied().unwrap_or("").trim();
                if conf < 0.0 || text.is_empty() || is_speck(text, conf) {
                    continue;
                }
                if !order.contains(&key) {
                    order.push(key);
                }
                line_words.entry(key).or_default().push(EngineWord {
                    text: charted_doc::nfc(text),
                    polygon: rect(left, top, w, h),
                    confidence: (conf / 100.0).clamp(0.0, 1.0),
                });
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    let mut paragraphs: Vec<(u32, u32)> = Vec::new();
    // Left and right edge of each block's words.
    let mut extents = std::collections::BTreeMap::<u32, (f32, f32)>::new();
    for (key, words) in &line_words {
        for b in words.iter().filter_map(|w| w.polygon.bbox()) {
            let e = extents.entry(key.0).or_insert((b.0, b.2));
            *e = (e.0.min(b.0), e.1.max(b.2));
        }
    }
    let built: Vec<((u32, u32), EngineLine)> = order
        .into_iter()
        .filter_map(|key| {
            let words = line_words.remove(&key)?;
            Some(((key.0, key.1), build_line(words, line_boxes.remove(&key)))) // (block, paragraph)
        })
        .collect();
    // A block is a list if at least two of its line breaks were clearly chosen.
    let mut chosen = std::collections::BTreeMap::<u32, u32>::new();
    for pair in built.windows(2) {
        let block = pair[1].0 .0;
        if pair[0].0 .0 == block && stops_early(&pair[0].1, &pair[1].1, extents.get(&block)) {
            *chosen.entry(block).or_default() += 1;
        }
    }
    for (par, mut line) in built {
        // Tesseract splits paragraphs beside pictures and highlights; lines that
        // are evenly set within one block stay together.
        let new_block = paragraphs.last().map(|p| p.0) != Some(par.0);
        let prev = out.last().filter(|_| !new_block);
        // In a list every widely spaced line is its own item.
        let item = chosen.get(&par.0).is_some_and(|n| *n >= 2)
            && prev.is_some_and(|p| widely_spaced(p, &line));
        let continues = prev.is_some_and(|p| follows(p, &line));
        if item || (paragraphs.last() != Some(&par) && !continues) {
            paragraphs.push(par);
        }
        line.paragraph = Some(paragraphs.len() as u32 - 1);
        out.push(line);
    }
    Ok(out)
}
