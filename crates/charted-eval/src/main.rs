//! charted-eval: score engines on a dataset.
//!
//!   charted-eval run    --dataset DIR --out DIR [--engine tesseract[:psm]]... [--merged] [--force]
//!   charted-eval report DIR
//!
//! Dataset layout and result files are the same as the Python bake-off kit's.
//! With several `--engine` flags each engine is scored alone; add `--merged` to
//! also score the merged output of all of them.

use charted_engine::tesseract::Tesseract;
use charted_engine::Engine;
use charted_eval::report::write_report;
use charted_eval::{load_manifest, run_combined, run_engine, RunOptions};
use charted_merge::MergeConfig;
use std::path::PathBuf;

fn usage() -> ! {
    eprintln!("usage:\n  charted-eval run --dataset DIR --out DIR [--engine tesseract[:PSM]]... [--merged] [--force]\n  charted-eval report DIR");
    std::process::exit(2);
}

fn build_engine(spec: &str) -> Result<(String, Box<dyn Engine>), String> {
    let (kind, arg) = spec
        .split_once(':')
        .map_or((spec, None), |(k, a)| (k, Some(a)));
    match kind {
        "tesseract" => {
            let mut t = Tesseract::default();
            if let Some(a) = arg {
                t.psm = a.parse().map_err(|_| format!("bad psm in {spec:?}"))?;
            }
            Ok((spec.replace(':', "_psm"), Box::new(t)))
        }
        other => Err(format!("unknown engine {other:?} (available: tesseract)")),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("report") if args.len() == 2 => {
            if let Err(e) = write_report(&PathBuf::from(&args[1])) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            println!("wrote {}/report.md and report.csv", args[1]);
        }
        Some("run") => {
            let (mut dataset, mut out, mut engines, mut merged, mut force) =
                (None, None, Vec::new(), false, false);
            let mut it = args[1..].iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--dataset" => dataset = it.next().map(PathBuf::from),
                    "--out" => out = it.next().map(PathBuf::from),
                    "--engine" => engines.push(it.next().cloned().unwrap_or_else(|| usage())),
                    "--merged" => merged = true,
                    "--force" => force = true,
                    _ => usage(),
                }
            }
            let (Some(dataset), Some(out)) = (dataset, out) else {
                usage()
            };
            if engines.is_empty() {
                engines.push("tesseract".into());
            }
            let samples = load_manifest(&dataset).unwrap_or_else(|e| {
                eprintln!("error: {e}");
                std::process::exit(1)
            });
            let built: Vec<(String, Box<dyn Engine>)> = engines
                .iter()
                .map(|s| {
                    build_engine(s).unwrap_or_else(|e| {
                        eprintln!("error: {e}");
                        std::process::exit(2)
                    })
                })
                .collect();
            let opts = RunOptions {
                dataset: &dataset,
                out: &out,
                force,
                merge: MergeConfig::default(),
            };
            for (name, e) in &built {
                report_run(name, run_engine(name, e.as_ref(), &opts, &samples));
            }
            if merged {
                let refs: Vec<(&str, &dyn Engine)> = built
                    .iter()
                    .map(|(n, e)| (n.as_str(), e.as_ref()))
                    .collect();
                let name = format!(
                    "merged({})",
                    built
                        .iter()
                        .map(|(n, _)| n.as_str())
                        .collect::<Vec<_>>()
                        .join("+")
                );
                report_run(&name, run_combined(&name, &refs, &opts, &samples));
            }
        }
        _ => usage(),
    }
}

fn report_run(name: &str, r: std::io::Result<Vec<charted_eval::Record>>) {
    match r {
        Ok(recs) => {
            for rec in &recs {
                println!(
                    "{name} {} {} {}",
                    rec.id,
                    rec.metrics
                        .as_ref()
                        .map_or("-".into(), |m| format!("{:.4}", m.cer)),
                    rec.error.as_deref().unwrap_or("")
                );
            }
        }
        Err(e) => {
            eprintln!("error running {name}: {e}");
            std::process::exit(1);
        }
    }
}
