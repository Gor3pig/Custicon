mod support;

use std::path::Path;

use custicon::preferences::{dump_styles, parse_styles};
use custicon::registry;
use custicon::store::Store;
use serde_json::{Value, json};
use support::{Scratch, TestResult, golden_dir};

const DIGEST: &str = "0123456789abcdef0123456789abcdef";

fn read_json(path: &Path) -> Result<Value, Box<dyn std::error::Error>> {
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

fn outcome(kind: &str, text: &str, root: &Path) -> Result<Value, Box<dyn std::error::Error>> {
    std::fs::write(root.join(format!("{kind}.json")), text)?;
    let store = Store::new(root);
    Ok(match kind {
        "registry" => match store.all() {
            Ok(entries) => json!({"ok": String::from_utf8(registry::serialize(&entries)?)?}),
            Err(_) => json!({"err": true}),
        },
        "defaults" => json!({"ok": store.load_defaults()}),
        "picker" => {
            let memory = store.load_picker();
            json!({"ok": {"recent": memory.recent, "favorites": memory.favorites}})
        }
        "window" => json!({"ok": store.load_window().map(
            |state| json!({"width": state.width, "height": state.height, "maximized": state.maximized})
        )}),
        "appearance" => json!({"ok": store.load_color_scheme().name()}),
        "styles" => {
            let dumped = dump_styles(&store.load_styles())?;
            assert_eq!(parse_styles(&dumped)?, store.load_styles());
            json!({"ok": String::from_utf8(dumped)?})
        }
        other => return Err(format!("unknown kind {other}").into()),
    })
}

#[test]
fn stored_documents_are_read_and_written_like_the_reference() -> TestResult {
    let Some(root) = golden_dir()? else {
        return Ok(());
    };
    let fixtures = read_json(&root.join("fixtures-stockage.json"))?;
    let scratch = Scratch::new("documents")?;
    let mut failures = Vec::new();
    let documents = fixtures["documents"].as_array().ok_or("documents")?;
    for line in documents {
        let kind = line["kind"].as_str().ok_or("kind")?;
        let text = line["text"].as_str().ok_or("text")?;
        let actual = outcome(kind, text, scratch.path())?;
        if actual != line["result"] {
            failures.push(format!(
                "{kind}: {text}\n  expected {}\n  got {actual}",
                line["result"]
            ));
        }
    }
    assert!(documents.len() > 3000);
    assert!(
        failures.is_empty(),
        "{} differences\n{}",
        failures.len(),
        failures.join("\n")
    );
    Ok(())
}

#[test]
fn the_registry_keeps_the_reference_bytes() -> TestResult {
    let Some(root) = golden_dir()? else {
        return Ok(());
    };
    let fixtures = read_json(&root.join("fixtures-texte.json"))?;
    let expected = fixtures["registre"]["serialize"].as_str().ok_or("text")?;
    let entries = registry::parse(expected.as_bytes())?;
    assert_eq!(entries.len(), 2);
    assert_eq!(String::from_utf8(registry::serialize(&entries)?)?, expected);
    Ok(())
}

#[test]
fn icon_addresses_match_the_reference() -> TestResult {
    let Some(root) = golden_dir()? else {
        return Ok(());
    };
    let fixtures = read_json(&root.join("fixtures-stockage.json"))?;
    let addresses = fixtures["uris"].as_object().ok_or("uris")?;
    assert!(!addresses.is_empty());
    for (path, uri) in addresses {
        let store = Store::new(path);
        assert_eq!(uri.as_str(), Some(store.icon_uri(DIGEST).as_str()));
        assert!(store.owns_uri(&store.icon_uri(DIGEST)));
    }
    Ok(())
}
