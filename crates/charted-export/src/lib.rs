//! Exports: TXT, Markdown, searchable PDF and DOCX. Every export is built from a
//! `ChartedDoc` with its corrections applied, never from raw engine output.
//! Output is deterministic (no timestamps), so files can be compared in tests.

mod docx;
mod items;
mod markdown;
mod pdf;
mod text;
mod zip;

pub use docx::to_docx;
pub use markdown::to_markdown;
pub use pdf::{to_pdf, PdfOptions};
pub use text::{to_reading_text, to_txt};

#[derive(Debug)]
pub enum ExportError {
    /// The document has more distinct characters than a PDF font can address.
    TooManyGlyphs,
    /// More than 65,535 files or a part larger than 4 GiB.
    TooLarge,
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExportError::TooManyGlyphs => write!(
                f,
                "document has too many distinct characters for one PDF font"
            ),
            ExportError::TooLarge => write!(f, "export is too large"),
        }
    }
}

impl std::error::Error for ExportError {}

#[cfg(test)]
mod tests;
