//! `report.md` and `report.csv` from a results directory, laid out like the Python kit's report.

use crate::runner::Record;
use std::collections::BTreeMap;
use std::path::Path;

fn round4(x: f64) -> f64 {
    (x * 10_000.0).round() / 10_000.0
}

fn mean(v: impl Iterator<Item = Option<f64>>) -> Option<f64> {
    let v: Vec<f64> = v.flatten().collect();
    if v.is_empty() {
        None
    } else {
        Some(round4(v.iter().sum::<f64>() / v.len() as f64))
    }
}

fn median(v: impl Iterator<Item = Option<f64>>) -> Option<f64> {
    let mut v: Vec<f64> = v.flatten().collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    Some(round4(if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }))
}

fn cell(v: Option<f64>) -> String {
    v.map_or(String::new(), |x| x.to_string())
}

fn table(header: &[String], rows: &[Vec<String>]) -> String {
    let mut out = vec![
        format!("| {} |", header.join(" | ")),
        format!("|{}", "---|".repeat(header.len())),
    ];
    out.extend(rows.iter().map(|r| format!("| {} |", r.join(" | "))));
    out.join("\n")
}

pub fn read_results(dir: &Path) -> std::io::Result<Vec<Record>> {
    let mut paths: Vec<_> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().map_or(false, |x| x == "jsonl"))
        .collect();
    paths.sort();
    let mut out = Vec::new();
    for p in paths {
        for (i, l) in std::fs::read_to_string(&p)?
            .lines()
            .enumerate()
            .filter(|(_, l)| !l.trim().is_empty())
        {
            let r: Record = serde_json::from_str(l).map_err(|e| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("{} line {}: {e}", p.display(), i + 1),
                )
            })?;
            out.push(r);
        }
    }
    Ok(out)
}

/// Returns (markdown, csv).
pub fn build(records: &[Record]) -> (String, String) {
    let mut by_engine: BTreeMap<&str, Vec<&Record>> = BTreeMap::new();
    for r in records {
        by_engine.entry(r.engine.as_str()).or_default().push(r);
    }
    let engines: Vec<&str> = by_engine.keys().copied().collect();
    let ok = |e: &str| -> Vec<&Record> {
        by_engine[e]
            .iter()
            .copied()
            .filter(|r| r.error.is_none() && r.metrics.is_some())
            .collect()
    };

    let mut md = vec![
        "# Bake-off report".to_string(),
        String::new(),
        "CER = character error rate (lower is better). CER-ns ignores spaces (use it for Chinese, Japanese, Thai). \
         WER is meaningless for languages without spaces. Dig = digit error rate. \
         Ratio = output length / reference length (far from 1 suggests missing or invented text)."
            .to_string(),
        String::new(),
    ];
    let header: Vec<String> = [
        "engine",
        "samples",
        "errors",
        "CER mean",
        "CER median",
        "CER-ns",
        "Dig",
        "Ratio",
        "Latin+Cyrillic words",
        "sec/sample",
        "peak MB (children)",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let rows: Vec<Vec<String>> = engines
        .iter()
        .map(|e| {
            let good = ok(e);
            let all = &by_engine[e];
            let m = |f: fn(&crate::Metrics) -> Option<f64>| {
                good.iter().map(move |r| r.metrics.as_ref().and_then(f))
            };
            vec![
                e.to_string(),
                all.len().to_string(),
                (all.len() - good.len()).to_string(),
                cell(mean(m(|x| Some(x.cer)))),
                cell(median(m(|x| Some(x.cer)))),
                cell(mean(m(|x| Some(x.cer_nospace)))),
                cell(mean(m(|x| x.digit_cer))),
                cell(mean(m(|x| Some(x.len_ratio)))),
                good.iter()
                    .map(|r| r.metrics.as_ref().map_or(0, |x| x.homoglyph_words))
                    .sum::<usize>()
                    .to_string(),
                cell(mean(all.iter().map(|r| Some(r.seconds)))),
                all.iter()
                    .map(|r| r.peak_children_rss_mb)
                    .fold(0.0, f64::max)
                    .to_string(),
            ]
        })
        .collect();
    md.push("## Overall".into());
    md.push(table(&header, &rows));
    md.push(String::new());

    let mut csv = vec!["view,group,engine,n,mean_cer".to_string()];
    type KeyFn = fn(&Record) -> Vec<String>;
    let views: [(&str, KeyFn); 2] = [
        ("By language group", |r| {
            let mut l = r.langs.clone();
            l.sort();
            vec![l.join("+")]
        }),
        ("By tag", |r| {
            if r.tags.is_empty() {
                vec!["(none)".into()]
            } else {
                r.tags.clone()
            }
        }),
    ];
    for (title, keyf) in views {
        let mut keys: Vec<String> = records.iter().flat_map(|r| keyf(r)).collect();
        keys.sort();
        keys.dedup();
        let mut trs = Vec::new();
        for k in &keys {
            let mut row = vec![k.clone()];
            for e in &engines {
                let v: Vec<&Record> = ok(e).into_iter().filter(|r| keyf(r).contains(k)).collect();
                let m = mean(v.iter().map(|r| r.metrics.as_ref().map(|x| x.cer)));
                row.push(m.map_or("-".into(), |x| x.to_string()));
                csv.push(format!(
                    "{title},{},{e},{},{}",
                    csv_field(k),
                    v.len(),
                    cell(m)
                ));
            }
            trs.push(row);
        }
        let mut h = vec!["group".to_string()];
        h.extend(engines.iter().map(|e| e.to_string()));
        md.push(format!("## {title} (mean CER)"));
        md.push(table(&h, &trs));
        md.push(String::new());
    }
    for e in &engines {
        let mut worst = ok(e);
        worst.sort_by(|a, b| {
            b.metrics
                .as_ref()
                .unwrap()
                .cer
                .partial_cmp(&a.metrics.as_ref().unwrap().cer)
                .unwrap()
        });
        let rows: Vec<Vec<String>> = worst
            .iter()
            .take(10)
            .map(|r| {
                let m = r.metrics.as_ref().unwrap();
                vec![
                    r.id.clone(),
                    ((m.cer * 1000.0).round() / 1000.0).to_string(),
                    ((m.len_ratio * 100.0).round() / 100.0).to_string(),
                ]
            })
            .collect();
        md.push(format!("## Worst 10: {e}"));
        md.push(table(&["id".into(), "CER".into(), "ratio".into()], &rows));
        md.push(String::new());
        let errs: Vec<String> = by_engine[e]
            .iter()
            .filter_map(|r| {
                r.error
                    .as_ref()
                    .map(|m| format!("{}: {}", r.id, m.chars().take(80).collect::<String>()))
            })
            .take(10)
            .collect();
        if !errs.is_empty() {
            md.push(format!("Errors for {e}: {}", errs.join("; ")));
            md.push(String::new());
        }
    }
    (md.join("\n"), csv.join("\n") + "\n")
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn write_report(dir: &Path) -> std::io::Result<()> {
    let (md, csv) = build(&read_results(dir)?);
    std::fs::write(dir.join("report.md"), md)?;
    std::fs::write(dir.join("report.csv"), csv)
}
