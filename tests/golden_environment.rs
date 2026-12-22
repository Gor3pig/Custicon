mod support;

use custicon::environment::{Desktop, FLATPAK_COMMAND, FileManager};
use custicon::inifile::{Dialect, IniFile};
use custicon::registry::Backend;
use serde_json::{Value, json};
use support::{TestResult, golden_dir};

type Failure = Box<dyn std::error::Error>;

fn fixtures() -> Result<Option<Value>, Failure> {
    let Some(root) = golden_dir()? else {
        return Ok(None);
    };
    let data = std::fs::read(root.join("fixtures-environnement.json"))?;
    Ok(Some(serde_json::from_slice(&data)?))
}

fn values(text: &str, dialect: Dialect) -> Value {
    let Some(file) = IniFile::parse(text, dialect) else {
        return json!("erreur");
    };
    let found: Vec<Option<&str>> = ["Icons", "General", "DEFAULT"]
        .iter()
        .flat_map(|section| ["Theme", "theme", "icon_theme"].map(|key| (section, key)))
        .map(|(section, key)| file.get(section, key))
        .collect();
    json!(found)
}

#[test]
fn configuration_files_are_read_like_the_reference() -> TestResult {
    let Some(fixtures) = fixtures()? else {
        return Ok(());
    };
    let mut failures = Vec::new();
    for line in fixtures["ini"].as_array().ok_or("ini")? {
        let text = line["text"].as_str().ok_or("text")?;
        let dialect = match line["dialect"].as_str() {
            Some("desktop") => Dialect::Desktop,
            Some("desktop-any-case") => Dialect::DesktopAnyCase,
            _ => Dialect::Flatpak,
        };
        let actual = values(text, dialect);
        if actual != line["values"] {
            failures.push(format!(
                "{dialect:?} {text:?}\n  {}\n  {actual}",
                line["values"]
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} differences\n{}",
        failures.len(),
        failures.join("\n")
    );
    Ok(())
}

#[test]
fn desktops_are_recognized_like_the_reference() -> TestResult {
    let Some(fixtures) = fixtures()? else {
        return Ok(());
    };
    assert_eq!(fixtures["commande"], FLATPAK_COMMAND);
    for line in fixtures["bureaux"].as_array().ok_or("bureaux")? {
        let manager = match line["manager"][0].as_str() {
            Some("Dolphin") => Some(("Dolphin", Backend::Directory)),
            Some("PCManFM-Qt") => Some(("PCManFM-Qt", Backend::Directory)),
            Some("Nemo") => Some(("Nemo", Backend::Gvfs)),
            _ => None,
        }
        .map(|(name, backend)| FileManager { name, backend });
        let names = line["names"].as_str().ok_or("names")?;
        let desktop = Desktop::with_known(names, line["portal"] == true, manager);
        let actual = json!([
            desktop.is_kde(),
            desktop.backend().name(),
            desktop.file_manager_name(),
            desktop.unsupported_file_manager()
        ]);
        let expected = json!([
            line["kde"],
            line["backend"],
            line["name"],
            line["unsupported"]
        ]);
        assert_eq!(actual, expected, "{line}");
    }
    Ok(())
}
