//! Evaluation: score OCR engines (alone and merged) on a dataset, with the same
//! metrics and file formats as the Python bake-off kit, so the two tools can read
//! each other's results.

pub mod dataset;
pub mod metrics;
pub mod report;
pub mod runner;

pub use dataset::{load_manifest, Sample};
pub use metrics::{score, Metrics};
pub use runner::{run_combined, run_engine, Record, RunOptions};

#[cfg(test)]
mod tests;
