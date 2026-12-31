//! Charted on the command line. The desktop window drives this same program.
use charted_ffi::*;
use std::{collections::HashSet, env, error::Error, fs, path::{Path, PathBuf}, sync::Arc, thread, time::Duration};

type Res<T = ()> = Result<T, Box<dyn Error>>;

const HELP: &str = "charted-cli: offline document scanner (PNG and JPEG)
  scan PATH...   read files or folders   [-r] [--lang auto|en|ar|...] [--out DIR] [--format txt|pdf|both]
  watch DIR      read pictures as they arrive (same options)
  list [QUERY]   scans, or search them   [--trash] [--json]
  text ID        print the text
  export ID FILE searchable PDF
  trash ID | restore ID | empty-trash
  languages      languages with an installed model
  words ID | fix ID PAGE BLOCK LINE WORD TEXT | image ID FILE";

struct Opts { lang: String, out: Option<PathBuf>, format: String, recurse: bool, json: bool, trash: bool, args: Vec<String> }

fn options(mut it: impl Iterator<Item = String>) -> Res<Opts> {
    let mut o = Opts { lang: "auto".into(), out: None, format: "txt".into(), recurse: false, json: false, trash: false, args: vec![] };
    while let Some(a) = it.next() {
        let mut value = || it.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--lang" => o.lang = value()?,
            "--out" => o.out = Some(value()?.into()),
            "--format" => o.format = value()?,
            "-r" => o.recurse = true,
            "--json" => o.json = true,
            "--trash" => o.trash = true,
            "--" => o.args.extend(it.by_ref()),
            x if x.starts_with('-') => return Err(format!("unknown option {x}").into()),
            _ => o.args.push(a),
        }
    }
    if !["txt", "pdf", "both"].contains(&o.format.as_str()) { return Err("--format is txt, pdf or both".into()); }
    Ok(o)
}

fn tessdata() -> String {
    env::var("CHARTED_TESSDATA").ok().unwrap_or_else(|| {
        let exe = env::current_exe().unwrap_or_default();
        exe.parent().unwrap_or(Path::new(".")).join("../lib/charted/tessdata").to_string_lossy().into()
    })
}

fn open() -> Res<Arc<Charted>> {
    let data = env::var("XDG_DATA_HOME").map(PathBuf::from)
        .or_else(|_| env::var("HOME").map(|h| PathBuf::from(h).join(".local/share")))?
        .join("charted");
    fs::create_dir_all(&data)?;
    Ok(Charted::new(data.to_string_lossy().into(), tessdata(), None)?)
}

fn has(model: &str) -> bool { Path::new(&tessdata()).join(format!("{model}.traineddata")).exists() }

fn installed() -> Vec<&'static str> {
    charted_engine::lang::CERTIFIED.iter().copied()
        .filter(|c| charted_engine::lang::tesseract_code(c).is_some_and(has)).collect()
}

fn language(o: &Opts, image: &[u8]) -> String {
    if o.lang != "auto" { return o.lang.clone(); }
    let guess = detect_script(image.to_vec(), tessdata())
        .and_then(|s| detect_language(image.to_vec(), tessdata(), s)).unwrap_or_default();
    if guess.is_empty() {
        eprintln!("language not detected, reading as English (use --lang)");
        "en".into()
    } else { guess }
}

fn pictures(path: &Path, recurse: bool, out: &mut Vec<PathBuf>) -> Res {
    if !path.is_dir() { out.push(path.into()); return Ok(()); }
    let mut all: Vec<_> = fs::read_dir(path)?.filter_map(|e| e.ok().map(|e| e.path())).collect();
    all.sort();
    for p in all {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if p.is_dir() { if recurse && !p.is_symlink() { pictures(&p, recurse, out)?; } }
        else if ["png", "jpg", "jpeg"].contains(&ext.as_str()) { out.push(p); }
    }
    Ok(())
}

/// Never overwrites: a taken name gets a number.
fn free(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut p = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while p.exists() { p = dir.join(format!("{stem}-{n}.{ext}")); n += 1; }
    p
}

fn read_one(app: &Charted, o: &Opts, file: &Path) -> Res {
    let image = fs::read(file)?;
    let lang = language(o, &image);
    let scan = app.import_image(image, vec![lang])?;
    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("scan");
    app.rename(scan.id.clone(), stem.into())?;
    if let Some(dir) = &o.out {
        fs::create_dir_all(dir)?;
        if o.format != "pdf" { fs::write(free(dir, stem, "txt"), &scan.text)?; }
        if o.format != "txt" { fs::write(free(dir, stem, "pdf"), app.export_pdf(scan.id.clone())?)?; }
    }
    println!("{}\t{}", scan.id, file.display());
    Ok(())
}

fn quote(s: &str) -> String {
    let mut q = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => { q.push('\\'); q.push(c); }
            c if (c as u32) < 32 => q.push_str(&format!("\\u{:04x}", c as u32)),
            c => q.push(c),
        }
    }
    q + "\""
}

fn run() -> Res {
    let mut it = env::args().skip(1);
    let command = it.next().unwrap_or_default();
    let o = options(it)?;
    let arg = |i: usize| o.args.get(i).cloned().ok_or_else(|| format!("missing argument\n{HELP}"));
    match command.as_str() {
        "languages" => {
            let l = installed();
            if o.json { println!("[{}]", l.iter().map(|c| quote(c)).collect::<Vec<_>>().join(",")); }
            else { println!("{}", l.join(" ")); }
        }
        "scan" => {
            arg(0)?;
            let mut files = vec![];
            for p in &o.args { pictures(Path::new(p), o.recurse, &mut files)?; }
            let app = open()?;
            let mut failed = 0;
            for (i, f) in files.iter().enumerate() {
                eprintln!("[{}/{}] {}", i + 1, files.len(), f.display());
                if let Err(e) = read_one(&app, &o, f) { eprintln!("  failed: {e}"); failed += 1; }
            }
            if failed > 0 { return Err(format!("{failed} of {} failed", files.len()).into()); }
        }
        "watch" => {
            let dir = PathBuf::from(arg(0)?);
            if !dir.is_dir() { return Err("watch needs a folder".into()); }
            let app = open()?;
            // Only files that arrive after this starts, and only once their size has settled.
            let mut first = vec![];
            pictures(&dir, o.recurse, &mut first)?;
            let mut done: HashSet<PathBuf> = first.into_iter().collect();
            let mut sizes = std::collections::HashMap::new();
            eprintln!("watching {} (Ctrl+C to stop)", dir.display());
            loop {
                thread::sleep(Duration::from_secs(2));
                let mut now = vec![];
                pictures(&dir, o.recurse, &mut now)?;
                for f in now {
                    if done.contains(&f) { continue; }
                    let size = fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
                    if size > 0 && sizes.insert(f.clone(), size) == Some(size) {
                        if let Err(e) = read_one(&app, &o, &f) { eprintln!("{}: {e}", f.display()); }
                        done.insert(f);
                    }
                }
            }
        }
        "list" => {
            let scans = open()?.scans(o.trash, o.args.join(" "))?;
            let rows: Vec<String> = scans.iter().map(|s| {
                let name = if s.title.is_empty() { &s.preview } else { &s.title };
                if o.json { format!("{{\"id\":{},\"name\":{},\"created\":{}}}", quote(&s.id), quote(name), s.created) }
                else { format!("{}\t{name}", s.id) }
            }).collect();
            if o.json { println!("[{}]", rows.join(",")); } else { rows.iter().for_each(|r| println!("{r}")); }
        }
        "text" => print!("{}", open()?.text(arg(0)?)?),
        "export" => fs::write(arg(1)?, open()?.export_pdf(arg(0)?)?)?,
        "image" => fs::write(arg(1)?, open()?.page_image(arg(0)?)?)?,
        "trash" => open()?.trash(arg(0)?)?,
        "restore" => open()?.restore(arg(0)?)?,
        "empty-trash" => open()?.empty_trash()?,
        "words" => {
            let w: Vec<String> = open()?.words(arg(0)?)?.iter().map(|w| format!(
                "{{\"at\":[{},{},{},{}],\"text\":{},\"unsure\":{},\"rtl\":{}}}",
                w.page, w.block, w.line, w.word, quote(&w.text), w.unsure, w.right_to_left)).collect();
            println!("[{}]", w.join(","));
        }
        "fix" => open()?.correct_word(arg(0)?, arg(1)?.parse()?, arg(2)?.parse()?, arg(3)?.parse()?, arg(4)?.parse()?, arg(5)?)?,
        "help" | "--help" | "-h" => println!("{HELP}"),
        _ => return Err(HELP.into()),
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
