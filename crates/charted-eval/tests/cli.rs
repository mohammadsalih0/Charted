//! The command-line tool on a dataset built from a synthetic page, with real Tesseract.

use std::path::Path;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_charted-eval"))
}

fn have_tesseract_en() -> bool {
    Command::new("tesseract")
        .arg("--list-langs")
        .output()
        .map_or(false, |o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .any(|l| l.trim() == "eng")
        })
}

#[test]
fn run_and_report_on_a_real_page() {
    if !have_tesseract_en() {
        return eprintln!("SKIPPED: tesseract with eng not available");
    }
    let d = tempfile::tempdir().unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../charted-engine/tests/fixtures");
    std::fs::create_dir_all(d.path().join("images")).unwrap();
    std::fs::create_dir_all(d.path().join("texts")).unwrap();
    std::fs::copy(fixtures.join("eng.pgm"), d.path().join("images/eng.pgm")).unwrap();
    std::fs::write(
        d.path().join("texts/eng.txt"),
        "Invoice number 48213\nTotal due: 1250 dollars\nThank you for your business\n",
    )
    .unwrap();
    std::fs::write(
        d.path().join("manifest.jsonl"),
        "{\"id\":\"eng\",\"image\":\"images/eng.pgm\",\"text\":\"texts/eng.txt\",\"langs\":[\"en\"],\"tags\":[\"synthetic\"]}\n",
    )
    .unwrap();
    let out = d.path().join("results");
    let run = bin()
        .args([
            "run",
            "--dataset",
            d.path().to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--engine",
            "tesseract",
            "--engine",
            "tesseract:6",
            "--merged",
        ])
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("tesseract eng 0.0000"), "{stdout}");
    assert!(
        stdout.contains("merged(tesseract+tesseract_psm6) eng"),
        "{stdout}"
    );
    let rep = bin()
        .args(["report", out.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        rep.status.success(),
        "{}",
        String::from_utf8_lossy(&rep.stderr)
    );
    let md = std::fs::read_to_string(out.join("report.md")).unwrap();
    assert!(
        md.contains("| tesseract |") && md.contains("synthetic"),
        "{md}"
    );
    // Second run resumes: nothing new is printed for finished samples.
    let again = bin()
        .args([
            "run",
            "--dataset",
            d.path().to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--engine",
            "tesseract",
        ])
        .output()
        .unwrap();
    assert!(again.status.success());
    assert!(String::from_utf8_lossy(&again.stdout).trim().is_empty());
}

#[test]
fn bad_usage_and_bad_inputs_exit_with_an_error() {
    assert!(!bin().output().unwrap().status.success());
    assert!(!bin().args(["run"]).output().unwrap().status.success());
    let r = bin()
        .args([
            "run",
            "--dataset",
            "/nonexistent",
            "--out",
            "/tmp/x-eval-out",
        ])
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("manifest.jsonl"));
    let r = bin()
        .args([
            "run",
            "--dataset",
            "/nonexistent",
            "--out",
            "/tmp/x",
            "--engine",
            "nope",
        ])
        .output()
        .unwrap();
    assert!(!r.status.success());
}
