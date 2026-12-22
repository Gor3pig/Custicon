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

#[derive(Debug)]
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(label: &str) -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("custicon-{label}-{}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn decode_hex(text: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    (0..text.len())
        .step_by(2)
        .map(|start| {
            Ok(u8::from_str_radix(
                text.get(start..start + 2).ok_or("odd length")?,
                16,
            )?)
        })
        .collect()
}
