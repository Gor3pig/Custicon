#![allow(dead_code)]

use std::error::Error;
use std::path::PathBuf;

use sha2::{Digest, Sha256};

pub type TestResult = Result<(), Box<dyn Error>>;

pub fn golden_dir() -> Result<Option<PathBuf>, Box<dyn Error>> {
    let directory = std::env::var_os("CUSTICON_GOLDEN_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("_local/caracterisation")
        });
    if directory.is_dir() {
        return Ok(Some(directory));
    }
    if std::env::var_os("CUSTICON_REQUIRE_GOLDEN").is_some() {
        return Err(format!("golden data missing: {}", directory.display()).into());
    }
    Ok(None)
}

pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
