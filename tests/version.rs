use std::error::Error;
use std::fs;

fn between(text: &str, start: &str, end: &str) -> Option<String> {
    let from = text.find(start)? + start.len();
    let length = text[from..].find(end)?;
    Some(text[from..from + length].to_owned())
}

#[test]
fn crate_version_matches_the_packaged_version() -> Result<(), Box<dyn Error>> {
    let meson = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/meson.build"))?;
    let packaged = between(&meson, "version: '", "'").ok_or("no version in meson.build")?;
    assert_eq!(custicon::VERSION, packaged);
    Ok(())
}
