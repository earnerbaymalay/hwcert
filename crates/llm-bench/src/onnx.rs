//! ONNX Runtime backend placeholder for LLM benchmarking.
//! Legacy `onnxruntime` 0.0.14 was removed due to broken upstream binary downloads
//! and vulnerable transitive `zip 0.5` / `time 0.1` crates.

use crate::{BenchConfig, BenchError, Result};

pub struct OnnxRunner {
    config: BenchConfig,
}

impl OnnxRunner {
    pub fn new(config: BenchConfig) -> Result<Self> {
        let _ = &config;
        Err(BenchError::Config(
            "ONNX Runtime backend is currently unavailable; use the ollama backend".to_string(),
        ))
    }

    pub async fn run_benchmark(&mut self) -> Result<BenchConfig> {
        Ok(self.config.clone())
    }
}
