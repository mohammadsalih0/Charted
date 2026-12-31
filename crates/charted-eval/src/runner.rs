use crate::dataset::{load_image, read_reference, Sample};
use crate::metrics::{score, Metrics};
use charted_engine::{to_hypothesis, Engine, EngineLine};
use charted_merge::{group_by_overlap, merge_line, MergeConfig, DEFAULT_GROUP_IOU};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Write;
use std::path::Path;
use std::time::Instant;

/// One result line in `<engine>.jsonl`. Same fields as the Python kit writes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub langs: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub engine: String,
    #[serde(flatten)]
    pub metrics: Option<Metrics>,
    #[serde(default)]
    pub hyp: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub seconds: f64,
    #[serde(default)]
    pub peak_children_rss_mb: f64,
}

pub struct RunOptions<'a> {
    pub dataset: &'a Path,
    /// Output directory for `<name>.jsonl`.
    pub out: &'a Path,
    /// Redo samples that already have a result.
    pub force: bool,
    pub merge: MergeConfig,
}

fn peak_children_rss_mb() -> f64 {
    #[cfg(unix)]
    {
        let mut u: libc::rusage = unsafe { std::mem::zeroed() };
        if unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, &mut u) } == 0 {
            return ((u.ru_maxrss as f64) / 1024.0 * 10.0).round() / 10.0;
        }
    }
    0.0
}

/// Lines in reading order: top to bottom, then left to right.
fn sorted(mut lines: Vec<EngineLine>) -> Vec<EngineLine> {
    let key = |l: &EngineLine| l.polygon.bbox().map_or((0.0, 0.0), |b| (b.1, b.0));
    lines.sort_by(|a, b| {
        key(a)
            .partial_cmp(&key(b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    lines
}

fn page_text(lines: &[EngineLine]) -> String {
    lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Run one engine over the dataset, appending to `<out>/<name>.jsonl`. Samples
/// that fail are recorded with their error, never skipped silently. Returns the
/// records written in this call.
pub fn run_engine(
    name: &str,
    engine: &dyn Engine,
    opts: &RunOptions<'_>,
    samples: &[Sample],
) -> std::io::Result<Vec<Record>> {
    run_with(name, opts, samples, |img, langs| {
        Ok(page_text(&sorted(
            engine
                .recognize_page(img, langs)
                .map_err(|e| e.to_string())?,
        )))
    })
}

/// Run several engines on each page, merge their lines (grouped by polygon
/// overlap, then voted), and score the merged text. This measures whether
/// combining engines helps. With one engine it only exercises the merge path.
pub fn run_combined(
    name: &str,
    engines: &[(&str, &dyn Engine)],
    opts: &RunOptions<'_>,
    samples: &[Sample],
) -> std::io::Result<Vec<Record>> {
    run_with(name, opts, samples, |img, langs| {
        let mut hyps = Vec::new();
        for (ename, e) in engines {
            let lines = e
                .recognize_page(img, langs)
                .map_err(|err| format!("{ename}: {err}"))?;
            hyps.extend(lines.iter().map(|l| to_hypothesis(ename, l)));
        }
        let mut lines: Vec<(f32, f32, String)> = Vec::new();
        for g in group_by_overlap(&hyps, DEFAULT_GROUP_IOU) {
            let cands: Vec<_> = g.iter().map(|&i| hyps[i].candidate.clone()).collect();
            let merged = merge_line(&cands, &opts.merge).ok_or("empty group")?;
            let (x, y) = hyps[g[0]].polygon.bbox().map_or((0.0, 0.0), |b| (b.0, b.1));
            lines.push((y, x, merged.text));
        }
        lines.sort_by(|a, b| {
            (a.0, a.1)
                .partial_cmp(&(b.0, b.1))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        Ok(lines
            .into_iter()
            .map(|l| l.2)
            .collect::<Vec<_>>()
            .join("\n"))
    })
}

fn run_with(
    name: &str,
    opts: &RunOptions<'_>,
    samples: &[Sample],
    mut read: impl FnMut(&charted_engine::GrayImage, &[&str]) -> Result<String, String>,
) -> std::io::Result<Vec<Record>> {
    std::fs::create_dir_all(opts.out)?;
    let path = opts.out.join(format!("{name}.jsonl"));
    let mut done: HashSet<String> = HashSet::new();
    if path.exists() && !opts.force {
        for l in std::fs::read_to_string(&path)?
            .lines()
            .filter(|l| !l.trim().is_empty())
        {
            if let Ok(r) = serde_json::from_str::<Record>(l) {
                done.insert(r.id);
            }
        }
    } else if path.exists() {
        std::fs::remove_file(&path)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    let mut written = Vec::new();
    for s in samples.iter().filter(|s| !done.contains(&s.id)) {
        let t0 = Instant::now();
        let outcome: Result<(Metrics, String), String> = (|| {
            let reference = read_reference(opts.dataset, s).map_err(|e| e.to_string())?;
            let img = load_image(opts.dataset, s).map_err(|e| e.to_string())?;
            let langs: Vec<&str> = s.langs.iter().map(String::as_str).collect();
            let hyp = read(&img, &langs)?;
            Ok((score(&reference, &hyp), hyp))
        })();
        let (metrics, hyp, error) = match outcome {
            Ok((m, h)) => (Some(m), Some(h), None),
            Err(e) => (None, None, Some(e.chars().take(500).collect())),
        };
        let rec = Record {
            id: s.id.clone(),
            langs: s.langs.clone(),
            tags: s.tags.clone(),
            engine: name.to_string(),
            metrics,
            hyp,
            error,
            seconds: (t0.elapsed().as_secs_f64() * 1000.0).round() / 1000.0,
            peak_children_rss_mb: peak_children_rss_mb(),
        };
        writeln!(
            file,
            "{}",
            serde_json::to_string(&rec).expect("record serializes")
        )?;
        file.flush()?;
        written.push(rec);
    }
    Ok(written)
}
