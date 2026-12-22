use std::fs;
use std::path::PathBuf;

use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::{Value, json};

use crate::{Outcome, project};

const REGISTRY: &str = "registry+https://github.com/rust-lang/crates.io-index";
const VENDOR: &str = "cargo/vendor";
const CONFIG: &str = "[source.crates-io]
replace-with = \"vendored-sources\"

[source.vendored-sources]
directory = \"/run/build/custicon/cargo/vendor\"
";

fn text_of<'a>(package: &'a toml::Value, key: &str) -> Outcome<&'a str> {
    let text = package.get(key).and_then(toml::Value::as_str);
    Ok(text.ok_or_else(|| format!("a package of Cargo.lock has no {key}"))?)
}

pub fn sources(lock: &str) -> Outcome<String> {
    let lock: toml::Value = toml::from_str(lock)?;
    let packages = lock.get("package").and_then(toml::Value::as_array);
    let mut found: Vec<Value> = Vec::new();
    for package in packages.ok_or("Cargo.lock lists no package")? {
        let Some(origin) = package.get("source") else {
            continue;
        };
        let (name, version) = (text_of(package, "name")?, text_of(package, "version")?);
        if origin.as_str() != Some(REGISTRY) {
            return Err(format!("{name} {version} does not come from crates.io: {origin}").into());
        }
        let checksum = text_of(package, "checksum")?;
        let folder = format!("{VENDOR}/{name}-{version}");
        found.push(json!({
            "type": "archive",
            "archive-type": "tar-gzip",
            "url": format!("https://static.crates.io/crates/{name}/{name}-{version}.crate"),
            "sha256": checksum,
            "dest": folder,
        }));
        found.push(json!({
            "type": "inline",
            "contents": format!("{{\"package\": \"{checksum}\", \"files\": {{}}}}"),
            "dest": folder,
            "dest-filename": ".cargo-checksum.json",
        }));
    }
    found.push(json!({
        "type": "inline",
        "contents": CONFIG,
        "dest": "cargo",
        "dest-filename": "config.toml",
    }));
    let mut output = Vec::new();
    let formatter = PrettyFormatter::with_indent(b" ");
    let mut serializer = Serializer::with_formatter(&mut output, formatter);
    serde::Serialize::serialize(&found, &mut serializer)?;
    output.push(b'\n');
    Ok(String::from_utf8(output)?)
}

fn target() -> PathBuf {
    project().join("build-aux/cargo-sources.json")
}

fn wanted() -> Outcome<String> {
    sources(&fs::read_to_string(project().join("Cargo.lock"))?)
}

pub fn update() -> Outcome<()> {
    Ok(fs::write(target(), wanted()?)?)
}

pub fn check() -> Outcome<()> {
    if fs::read_to_string(target()).unwrap_or_default() == wanted()? {
        return Ok(());
    }
    Err("build-aux/cargo-sources.json does not match Cargo.lock: run the cargo-sources tool".into())
}
