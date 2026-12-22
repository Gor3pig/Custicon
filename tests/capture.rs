#![cfg(feature = "capture")]

mod support;

use std::fs;
use std::process::Command;

use support::{Scratch, TestResult};

#[test]
fn a_screen_is_captured_without_leaving_anything_behind() -> TestResult {
    let scratch = Scratch::new("capture")?;
    let work = scratch.path().join("work");
    fs::create_dir_all(&work)?;
    let image = scratch.path().join("screen.png");
    let run = |arguments: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_custicon"))
            .args(arguments)
            .env("TMPDIR", &work)
            .env("XDG_DATA_HOME", scratch.path().join("data"))
            .output()
    };
    let out = image.to_str().ok_or("not UTF-8")?;
    for arguments in [
        ["--capture", "nothing", "--out", out].as_slice(),
        &["--capture", "main"],
        &["--capture", "main", "--out"],
        &["--out", out, "--capture"],
    ] {
        let output = run(arguments)?;
        assert_eq!(output.status.code(), Some(1), "{arguments:?}");
        assert!(!image.exists());
    }
    if std::env::var_os("CUSTICON_REQUIRE_DISPLAY").is_some() {
        let output = run(&["--capture", "about", "--out", out])?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(fs::read(&image)?.starts_with(b"\x89PNG"));
    }
    let left: Vec<_> = fs::read_dir(&work)?
        .flatten()
        .map(|item| item.file_name())
        .collect();
    assert!(left.is_empty(), "{left:?}");
    Ok(())
}
