#[path = "support/workspace.rs"]
mod workspace;

mod support;

use std::error::Error;
use std::fs;
use std::path::Path;

use custicon::backup::{self, MAX_BYTES, MAX_FOLDERS};
use custicon::dotdirectory::{read_icon, write_icon};
use custicon::error::CusticonError;
use custicon::layout::MAX_FILE_BYTES;
use custicon::preferences::{MAX_STYLE_NAME, MAX_STYLES};
use custicon::registry::Backend;
use custicon::service::Service;
use custicon::settings::Settings;
use serde_json::{Value, json};
use support::TestResult;
use workspace::{PLAIN, Workspace};

type Failure = Box<dyn Error>;

const HEADER: &str = "{\"format\": \"custicon-backup\", \"version\": 1}";

fn star() -> Settings {
    Settings::named("star-symbolic")
}

fn second(workspace: &Workspace) -> Result<Service, Failure> {
    let place = workspace.0.join("data");
    let kept = workspace.0.join("first");
    let _ = fs::remove_dir_all(&kept);
    fs::rename(place, kept)?;
    Ok(workspace.service(Backend::Directory))
}

fn names(service: &Service) -> Vec<String> {
    service
        .styles()
        .into_iter()
        .map(|style| style.name)
        .collect()
}

fn read(file: &Path) -> Result<Value, Failure> {
    Ok(serde_json::from_slice(&fs::read(file)?)?)
}

fn filled(workspace: &Workspace) -> Result<Service, Failure> {
    let service = workspace.service(Backend::Directory);
    let badge = Settings {
        badge_glyph: Some("heart-symbolic".to_owned()),
        badge_corner: "tl".to_owned(),
        ..star()
    };
    service.apply(&workspace.folder("Écoles")?, &badge)?;
    let letters = Settings {
        glyph_text: Some("AB".to_owned()),
        folder_tint: Some("#e01b24".to_owned()),
        ..Settings::default()
    };
    service.apply(&workspace.folder("docs")?, &letters)?;
    let big = Settings {
        size: 1.5,
        ..star()
    };
    service.save_style("Big", &big.appearance())?;
    assert!(service.remember_glyph("star-symbolic"));
    assert!(service.set_favorite("heart-symbolic", true));
    let usual = Settings {
        size: 1.25,
        ..star()
    };
    assert!(service.remember_appearance(&usual));
    Ok(service)
}

fn a_backup_brings_everything_back() -> TestResult {
    let workspace = Workspace::new("backup")?;
    let file = workspace.0.join("backup.json");
    let empty = workspace.service(Backend::Directory);
    assert_eq!(empty.export_backup(&file)?.folders, 0);
    let service = filled(&workspace)?;
    let summary = service.export_backup(&file)?;
    assert_eq!(
        (summary.folders, summary.styles, summary.pictograms),
        (2, 1, 2)
    );
    assert_eq!(service.inspect_backup(&file)?, 2);
    let text = fs::read_to_string(&file)?;
    assert!(text.contains("Écoles") && text.contains("\"badge_corner\""));
    for internal in ["<svg", "base64", "glyph_copy"] {
        assert!(!text.contains(internal), "{internal}");
    }
    let document = read(&file)?;
    assert_eq!(
        (&document["format"], &document["version"]),
        (&json!("custicon-backup"), &json!(1))
    );
    let plain = document["folders"].as_array().ok_or("folders")?;
    let docs = plain.iter().find(|item| {
        item["folder"]
            .as_str()
            .is_some_and(|path| path.ends_with("docs"))
    });
    assert_eq!(docs.ok_or("docs")?["settings"].get("badge_glyph"), None);
    let before = service.store().all()?;
    for folder in before.keys() {
        fs::remove_file(Path::new(folder).join(".directory"))?;
    }
    let fresh = second(&workspace)?;
    let report = fresh.import_backup(&file)?;
    let folders: Vec<String> = before.keys().cloned().collect();
    assert_eq!(report.restored, folders);
    assert!(report.kept.is_empty() && report.missing.is_empty());
    assert!(report.failed.as_slice().is_empty());
    assert_eq!((report.styles_added, report.styles_rejected), (1, 0));
    assert_eq!(fresh.store().all()?, before);
    for (folder, entry) in &before {
        assert!(fresh.store().icon_path(&entry.digest).is_file());
        let mark = read_icon(Path::new(folder))?;
        assert_eq!(mark, Some(fresh.store().icon_uri(&entry.digest)));
    }
    assert_eq!(names(&fresh), ["Big"]);
    assert_eq!(fresh.remembered_appearance()["size"], json!(1.25));
    assert_eq!(
        fresh.picker_memory(),
        service_memory(&["star-symbolic"], &["heart-symbolic"])
    );
    let again = fresh.import_backup(&file)?;
    assert_eq!((again.restored.len(), again.styles_added), (2, 0));
    assert_eq!(fresh.store().all()?, before);
    assert_eq!(fresh.picker_memory().favorites.len(), 1);
    Ok(())
}

fn service_memory(recent: &[&str], favorites: &[&str]) -> custicon::preferences::PickerMemory {
    let owned = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    custicon::preferences::PickerMemory {
        recent: owned(recent),
        favorites: owned(favorites),
    }
}

fn a_restoration_is_careful() -> TestResult {
    let workspace = Workspace::new("careful")?;
    let file = workspace.0.join("backup.json");
    let service = filled(&workspace)?;
    let picture = workspace.0.join("picture.svg");
    fs::write(&picture, PLAIN)?;
    let mine = Settings {
        glyph_file: Some(picture.to_string_lossy().into_owned()),
        ..Settings::default()
    };
    let own = service.apply(&workspace.folder("own")?, &mine)?.folder;
    let gone = service.apply(&workspace.folder("gone")?, &star())?.folder;
    let bad = service.apply(&workspace.folder("bad")?, &star())?.folder;
    service.export_backup(&file)?;
    let changed = workspace
        .0
        .join("folders/docs")
        .to_string_lossy()
        .into_owned();
    write_icon(
        Path::new(&changed),
        Some("file:///usr/share/other.png"),
        false,
    )?;
    assert_eq!(service.import_backup(&file)?.kept, [changed.as_str()]);
    let mark = read_icon(Path::new(&changed))?;
    assert_eq!(mark.as_deref(), Some("file:///usr/share/other.png"));
    fs::remove_file(&picture)?;
    fs::remove_dir_all(&gone)?;
    let mut document = read(&file)?;
    let items = document["folders"].as_array_mut().ok_or("folders")?;
    for item in items.iter_mut().filter(|item| item["folder"] == json!(bad)) {
        item["settings"]["size"] = json!(99);
    }
    let styles = document["styles"].as_array_mut().ok_or("styles")?;
    styles.extend([json!({"name": "", "appearance": {}}), json!("nonsense")]);
    fs::write(&file, document.to_string())?;
    let fresh = second(&workspace)?;
    let small = Settings {
        size: 0.8,
        ..star()
    };
    fresh.save_style("Mine", &small.appearance())?;
    assert!(fresh.remember_appearance(&small));
    assert!(fresh.set_favorite("other-symbolic", true));
    let report = fresh.import_backup(&file)?;
    let failed: Vec<&str> = report
        .failed
        .as_slice()
        .iter()
        .map(|(folder, _)| folder.as_str())
        .collect();
    assert_eq!(failed, [bad.as_str(), own.as_str()]);
    assert_eq!(report.missing, [gone.as_str()]);
    assert_eq!(report.restored.len(), 2);
    assert_eq!((report.styles_added, report.styles_rejected), (1, 2));
    assert_eq!(names(&fresh), ["Mine", "Big"]);
    assert_eq!(fresh.remembered_appearance()["size"], json!(0.8));
    assert_eq!(
        fresh.picker_memory().favorites,
        ["other-symbolic", "heart-symbolic"]
    );
    Ok(())
}

fn only_real_backups_are_read() -> TestResult {
    let reason = |data: &[u8]| {
        backup::parse(data)
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default()
    };
    let refused = [
        "",
        "not json",
        "[]",
        "{\"format\": \"other\", \"version\": 1}",
        "{\"format\": \"custicon-backup\"}",
        "{\"format\": \"custicon-backup\", \"version\": \"1\"}",
        "{\"format\": \"custicon-backup\", \"version\": true}",
        "{\"format\": \"custicon-backup\", \"version\": 0}",
        "{\"format\": \"custicon-backup\", \"version\": 1, \"folders\": \"x\"}",
        &"[".repeat(100_000),
    ];
    for text in refused {
        assert!(!reason(text.as_bytes()).is_empty(), "{text:.40}");
    }
    assert!(!reason(b"\xff\xfe\x00\x00").is_empty());
    let newer = reason(b"{\"format\": \"custicon-backup\", \"version\": 2, \"folders\": []}");
    assert!(newer.contains("newer version"), "{newer}");
    let mut exact = HEADER.as_bytes().to_vec();
    exact.resize(MAX_BYTES, b' ');
    assert_eq!(backup::parse(&exact)?["version"], json!(1));
    let workspace = Workspace::new("parse")?;
    let service = workspace.service(Backend::Directory);
    let file = workspace.0.join("backup.json");
    fs::write(&file, &exact)?;
    assert_eq!(service.import_backup(&file)?, Default::default());
    exact.push(b' ');
    assert!(reason(&exact).contains("too large"));
    fs::write(&file, &exact)?;
    let refused = service
        .import_backup(&file)
        .err()
        .map(|error| error.to_string());
    assert!(refused.is_some_and(|text| text.contains("too large")));
    for (count, accepted) in [(MAX_FOLDERS, true), (MAX_FOLDERS + 1, false)] {
        let folders = vec![json!({}); count];
        let document = json!({"format": "custicon-backup", "version": 1, "folders": folders});
        assert_eq!(
            backup::parse(document.to_string().as_bytes()).is_ok(),
            accepted
        );
    }
    let items = json!({"folders": ["x", {"folder": 3, "settings": {}}, {"folder": "", "settings": {}}, {"folder": "/a\u{0}b", "settings": {}}, {"folder": "/x", "settings": "s"}, {"folder": "/a", "settings": {"x": 1}}, {"folder": "/b", "settings": {}}]});
    let kept: Vec<(&str, usize)> = backup::folder_items(&items)
        .map(|(folder, settings)| (folder, settings.len()))
        .collect();
    assert_eq!(kept, [("/a", 1), ("/b", 0)]);
    Ok(())
}

fn styles_are_kept_limited_and_exchanged() -> TestResult {
    let workspace = Workspace::new("styles")?;
    let service = workspace.service(Backend::Directory);
    let blue = Settings {
        color: Some("#3366cc".to_owned()),
        size: 1.5,
        ..star()
    }
    .appearance();
    let accent = Settings {
        accent: true,
        ..star()
    }
    .appearance();
    for name in ["B", "Blue", "A"] {
        service.save_style(name, &blue)?;
    }
    service.save_style("  blue ", &accent)?;
    assert_eq!(names(&service), ["B", "A", "blue"]);
    assert_eq!(service.styles()[2].appearance, accent);
    let mut odd = blue.clone();
    odd.insert("glyph_name".to_owned(), json!("star-symbolic"));
    service.save_style("B", &odd)?;
    assert!(
        service
            .styles()
            .iter()
            .any(|style| style.name == "B" && style.appearance == blue)
    );
    for name in ["", "   ", &"x".repeat(MAX_STYLE_NAME + 1)] {
        let refused = service.save_style(name, &blue);
        assert!(
            matches!(refused, Err(CusticonError::InvalidSettings(_))),
            "{name:?}"
        );
    }
    service.save_style(&"x".repeat(MAX_STYLE_NAME), &blue)?;
    for damaged in [
        json!({"size": 99}),
        json!({"color": "red"}),
        json!({"tint": "yes"}),
        json!({"color": "#112233", "accent": true}),
    ] {
        let values = damaged.as_object().ok_or("object")?;
        assert!(service.save_style("Bad", values).is_err(), "{damaged}");
    }
    let file = workspace.0.join("styles.json");
    assert_eq!(service.export_styles(&file)?, 4);
    let saved = service.styles();
    let fresh = second(&workspace)?;
    let import = |document: Value| -> Result<(usize, usize), Failure> {
        let place = workspace.0.join("in.json");
        fs::write(&place, document.to_string())?;
        Ok(fresh.import_styles(&place)?)
    };
    assert_eq!(
        import(json!({"styles": [{"name": "", "appearance": blue}]}))?,
        (0, 1)
    );
    assert!(!fresh.store().root().join("styles.json").exists());
    assert_eq!(fresh.import_styles(&file)?, (4, 0));
    assert_eq!(fresh.styles(), saved);
    let items = json!([{"name": " BLUE ", "appearance": blue}, {"name": "Bad", "appearance": {"size": 99}}, {"name": "Nothing"}, 5, {"name": "Nested", "appearance": {"size": [1]}}]);
    assert_eq!(import(json!({"styles": items}))?, (1, 4));
    assert!(names(&fresh).contains(&"BLUE".to_owned()));
    let many: Vec<Value> = (0..MAX_STYLES)
        .map(|number| json!({"name": format!("s{number}"), "appearance": blue}))
        .collect();
    assert_eq!(import(json!({"styles": many}))?, (MAX_STYLES - 4, 4));
    assert_eq!(fresh.styles().len(), MAX_STYLES);
    let huge = workspace.0.join("huge.json");
    let mut content = b"{\"styles\": []}".to_vec();
    content.resize(MAX_FILE_BYTES as usize, b' ');
    fs::write(&huge, &content)?;
    assert_eq!(fresh.import_styles(&huge)?, (0, 0));
    content.push(b' ');
    fs::write(&huge, &content)?;
    assert!(fresh.import_styles(&huge).is_err());
    let good = json!({"name": "A", "appearance": {}});
    let file = fresh.store().root().join("styles.json");
    let unusable = [
        json!("{broken"),
        json!([]),
        json!({"version": 2, "styles": [good]}),
        json!({"styles": [good]}),
        json!({"version": 1, "styles": {}}),
        json!({"version": 1, "styles": [good, {"name": "a", "appearance": {}}]}),
        json!({"version": 1, "styles": [{"name": " A ", "appearance": {}}]}),
        json!({"version": 1, "styles": [{"name": 3, "appearance": {}}]}),
        json!({"version": 1, "styles": [{"name": "A", "appearance": {"size": [1]}}]}),
    ];
    for document in unusable {
        fs::write(
            &file,
            document
                .as_str()
                .map_or(document.to_string(), str::to_owned),
        )?;
        assert!(names(&fresh).is_empty(), "{document}");
    }
    fs::write(
        &file,
        json!({"version": 1, "styles": [good, {"name": "Bad", "appearance": {"size": 99}}]})
            .to_string(),
    )?;
    assert_eq!(names(&fresh), ["A"]);
    Ok(())
}

#[test]
fn data_is_exchanged_without_loss() -> TestResult {
    only_real_backups_are_read()?;
    styles_are_kept_limited_and_exchanged()?;
    if custicon::themes::ThemeCache::new(None)
        .get("Adwaita")
        .is_err()
    {
        assert!(
            std::env::var_os("CUSTICON_REQUIRE_DISPLAY").is_none(),
            "no display"
        );
        return Ok(());
    }
    a_backup_brings_everything_back()?;
    a_restoration_is_careful()
}
