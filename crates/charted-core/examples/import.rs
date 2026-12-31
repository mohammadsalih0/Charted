//! cargo run -p charted-core --example import -- IMAGE [LANG]
use std::{path::PathBuf, sync::atomic::AtomicBool};

struct Dir(PathBuf);
impl charted_core::Platform for Dir {
    fn data_dir(&self) -> PathBuf {
        self.0.clone()
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().ok_or("usage: import IMAGE [LANG]")?;
    let lang = args.get(1).map(String::as_str).unwrap_or("en");
    let dir = Dir(std::env::temp_dir().join("charted-example"));
    let engine = charted_engine::tesseract::Tesseract::new("tesseract");
    let core = charted_core::Core::open(&dir, Box::new(engine))?;
    let id = core.import("Example", &[std::fs::read(path)?], &[lang], &AtomicBool::new(false), |_, _| {})?;
    let text = core.export(&id, charted_core::ExportFormat::Text)?;
    print!("{}", String::from_utf8(text)?);
    std::fs::write("example.pdf", core.export(&id, charted_core::ExportFormat::Pdf)?)?;
    Ok(())
}
