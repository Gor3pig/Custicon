mod support;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use custicon::error::CusticonError;
use custicon::input::os_error_text;
use custicon::registry::Backend;
use custicon::reports::{Repair, Reset, Snapshot, Status};
use custicon::service::{Service, Surroundings};
use custicon::settings::Settings;
use custicon::store::Store;
use serde_json::{Value, json};
use support::{Scratch, TestResult, decode_hex, golden_dir};

type Failure = Box<dyn std::error::Error>;
type Outcome = Result<Value, CusticonError>;

struct World {
    root: PathBuf,
    theme: Rc<RefCell<String>>,
    accent: Rc<RefCell<String>>,
    service: Service,
    saved: Option<Snapshot>,
}

fn status_name(status: Status) -> &'static str {
    match status {
        Status::Ok => "ok",
        Status::FolderMissing => "folder-missing",
        Status::IconChanged => "icon-changed",
        Status::IconFileMissing => "icon-file-missing",
        Status::Unreadable => "unreadable",
    }
}

fn repair_name(repair: Repair) -> &'static str {
    match repair {
        Repair::Regenerate => "regenerate",
        Repair::TakeBack => "take-back",
        Repair::Forget => "forget",
    }
}

fn reset_name(reset: Reset) -> &'static str {
    match reset {
        Reset::Restored => "restored",
        Reset::KeptUserIcon => "kept-user-icon",
        Reset::FolderMissing => "folder-missing",
        Reset::Unknown => "unknown",
    }
}

fn listing(path: &Path) -> Vec<String> {
    let items = fs::read_dir(path).into_iter().flatten().flatten();
    let mut names: Vec<String> = items
        .filter_map(|item| item.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

fn same(expected: &Value, actual: &Value) -> bool {
    match (expected, actual) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, a)| b.get(key).is_some_and(|b| same(a, b)))
        }
        _ => expected == actual,
    }
}

fn without_orphans(expected: &Value, actual: &Value, entries: &Value) -> bool {
    let texts = |value: &Value| -> Vec<String> {
        let items = value.as_array().into_iter().flatten();
        items.filter_map(Value::as_str).map(str::to_owned).collect()
    };
    let used: Vec<&str> = entries
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry["settings"]["glyph_copy"].as_str())
        .collect();
    let actual = texts(actual);
    let expected = texts(expected);
    actual.iter().all(|name| expected.contains(name))
        && expected
            .iter()
            .all(|name| actual.contains(name) || !used.contains(&name.as_str()))
}

impl World {
    fn new(root: &Path, files: &Value, folders: &Value) -> Result<Self, Failure> {
        for (name, data) in files.as_object().ok_or("files")? {
            let path = root.join(name);
            fs::create_dir_all(path.parent().ok_or("parent")?)?;
            fs::write(path, decode_hex(data.as_str().ok_or("hex")?)?)?;
        }
        for name in folders.as_array().ok_or("folders")? {
            fs::create_dir_all(root.join("folders").join(name.as_str().ok_or("name")?))?;
        }
        std::os::unix::fs::symlink(root.join("folders/alpha"), root.join("folders/link"))?;
        let theme = Rc::new(RefCell::new("Blue".to_owned()));
        let accent = Rc::new(RefCell::new("#3584e4".to_owned()));
        let shared = |value: &Rc<RefCell<String>>| {
            let value = Rc::clone(value);
            Box::new(move || value.borrow().clone())
        };
        let around = Surroundings {
            theme_name: shared(&theme),
            accent_color: shared(&accent),
            search_dirs: Some(vec![root.join("themes")]),
            backend: Backend::Directory,
            icon_sets: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/custicon"),
        };
        Ok(Self {
            service: Service::new(Store::new(root.join("data")), around),
            root: root.to_path_buf(),
            theme,
            accent,
            saved: None,
        })
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join("folders").join(name)
    }

    fn settings(&self, step: &Value) -> Result<Settings, CusticonError> {
        Settings::from_stored(step["settings"].as_object().unwrap_or(&Default::default()))
    }

    fn run(&mut self, step: &Value) -> Result<Outcome, Failure> {
        let text = |name: &str| step[name].as_str().unwrap_or_default();
        let folder = self.path(text("folder"));
        let key = folder.to_str().ok_or("key")?;
        let folders: Vec<PathBuf> = step["folders"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|name| Some(self.path(name.as_str()?)))
            .collect();
        let nothing = Ok(Value::Null);
        let slug = text("name").to_lowercase();
        let backup = self.root.join("backup.json");
        let service = &self.service;
        Ok(match text("op") {
            "apply" => {
                let settings = self.settings(step);
                settings.and_then(|settings| Ok(json!(service.apply(&folder, &settings)?.digest)))
            }
            "apply_many" => self.settings(step).map(|settings| {
                let report = service.apply_many(&folders, &settings);
                json!({"applied": report.applied, "failed": report.failed.as_slice()})
            }),
            "reset" => service.reset(&folder).map(|reset| json!(reset_name(reset))),
            "reset_all" | "reset_many" => {
                let report = if text("op") == "reset_all" {
                    service.reset_all()
                } else {
                    Ok(service.reset_many(&folders))
                };
                report.map(|r| {
                    json!({"restored": r.restored, "kept": r.kept, "missing": r.missing, "failed": r.failed.as_slice()})
                })
            }
            "forget" => service.forget(&folder).map(|()| Value::Null),
            "regenerate_all" => service.regenerate_all().map(|report| {
                let skipped: Vec<_> = report
                    .skipped
                    .iter()
                    .map(|(folder, status)| (folder, status_name(*status)))
                    .collect();
                json!({"updated": report.updated, "unchanged": report.unchanged, "skipped": skipped, "failed": report.failed.as_slice()})
            }),
            "repair" => {
                let keys: Vec<String> = folders
                    .iter()
                    .map(|folder| folder.to_string_lossy().into_owned())
                    .collect();
                service.repair(&keys).map(|r| {
                    json!({"regenerated": r.regenerated, "taken_back": r.taken_back, "forgotten": r.forgotten, "skipped": r.skipped, "failed": r.failed.as_slice()})
                })
            }
            "relocate" => service
                .relocate(key, &self.path(text("to")))
                .map(|entry| json!(entry.digest)),
            "snapshot" => match service.snapshot(key) {
                Ok(snapshot) => {
                    self.saved = snapshot.or_else(|| self.saved.take());
                    nothing
                }
                Err(error) => Err(error),
            },
            "restore" => match &self.saved {
                Some(saved) => service.restore(saved).map(|entry| json!(entry.digest)),
                None => nothing,
            },
            "theme" => {
                self.theme.replace(text("value").to_owned());
                nothing
            }
            "accent" => {
                self.accent.replace(text("value").to_owned());
                nothing
            }
            "mark" | "unmark" if folder.is_dir() => {
                let file = folder.join(".directory");
                if text("op") == "mark" {
                    fs::write(file, text("value"))?;
                } else {
                    let _ = fs::remove_file(file);
                }
                nothing
            }
            "lose_icon" => {
                if let Some(entry) = service.store().get(key)? {
                    let _ = fs::remove_file(service.store().icon_path(&entry.digest));
                }
                nothing
            }
            "delete" if folder.is_dir() && !folder.is_symlink() => {
                fs::remove_dir_all(&folder)?;
                nothing
            }
            "create" if !folder.is_symlink() => {
                fs::create_dir_all(&folder)?;
                nothing
            }
            "export" => service.export_backup(&backup).map(|summary| {
                json!({"folders": summary.folders, "styles": summary.styles, "pictograms": summary.pictograms})
            }),
            "import" => service.inspect_backup(&backup).and_then(|count| {
                let r = service.import_backup(&backup)?;
                Ok(json!([count, {"restored": r.restored, "kept": r.kept, "missing": r.missing, "failed": r.failed.as_slice(), "styles_added": r.styles_added, "styles_rejected": r.styles_rejected}]))
            }),
            "save_style" => {
                let appearance = step["settings"].as_object().ok_or("settings")?;
                let saved = service.save_style(text("name"), appearance);
                saved.map(|()| Value::Null)
            }
            "delete_style" => service.delete_style(text("name")).map(|()| Value::Null),
            "remember" => {
                if let Ok(settings) = self.settings(step) {
                    service.remember_appearance(&settings);
                }
                nothing
            }
            "glyph" => Ok(json!(service.remember_glyph(text("name")))),
            "favorite" => {
                let on = step["on"].as_bool().ok_or("on")?;
                Ok(json!(service.set_favorite(text("name"), on)))
            }
            "import_set" => {
                let report = service.import_set(&self.root.join("icons"), text("name"));
                report.map(|r| {
                    json!({"slug": r.slug, "name": r.name, "added": r.added, "ignored": r.ignored, "replaced": r.replaced})
                })
            }
            "remove_set" => service.remove_set(&slug).map(|()| Value::Null),
            "add_icon" => {
                let file = self.root.join(format!("extra/{}.svg", text("icon")));
                service.add_icons(&slug, &[file]).map(
                    |r| json!({"added": r.added, "replaced": r.replaced, "ignored": r.ignored}),
                )
            }
            "remove_icon" => service.remove_icon(&slug, text("icon")).map(|()| Value::Null),
            "cleanup" => Ok(json!(service.cleanup())),
            "file" => {
                let target = self.root.join("files").join(text("name"));
                if step["on"] == json!(true) {
                    let copy = format!("files/copy-{}", text("name"));
                    fs::copy(self.root.join(copy), target)?;
                } else {
                    let _ = fs::remove_file(target);
                }
                nothing
            }
            _ => nothing,
        })
    }

    fn state(&self, names: &[String]) -> Result<Value, Failure> {
        let known = self.service.customized()?;
        let entries: Vec<Value> = known
            .iter()
            .map(|item| {
                let entry = &item.entry;
                json!({
                    "folder": entry.folder, "digest": entry.digest, "theme": entry.theme,
                    "color": entry.color, "settings": entry.settings, "previous": entry.previous,
                    "backend": entry.backend.name(), "directory_created": entry.directory_created,
                    "status": status_name(item.status),
                })
            })
            .collect();
        let problems: Vec<Value> = self
            .service
            .problems(&known)
            .iter()
            .map(|p| json!({"folder": p.folder, "status": status_name(p.status), "action": repair_name(p.action)}))
            .collect();
        let marks: BTreeMap<&String, Option<String>> = names
            .iter()
            .map(|name| {
                (
                    name,
                    fs::read_to_string(self.path(name).join(".directory")).ok(),
                )
            })
            .collect();
        let styles: Vec<Value> = self
            .service
            .styles()
            .iter()
            .map(|style| json!({"name": style.name, "appearance": style.appearance}))
            .collect();
        let picker = self.service.picker_memory();
        Ok(json!({
            "entries": entries,
            "icons": listing(&self.service.store().icons_dir()),
            "glyphs": listing(&self.service.store().glyphs_dir()),
            "marks": marks,
            "outdated": self.service.outdated(&known),
            "problems": problems,
            "styles": styles,
            "picker": {"recent": picker.recent, "favorites": picker.favorites},
            "appearance": self.service.remembered_appearance(),
        }))
    }
}

#[test]
fn random_histories_end_like_the_reference() -> TestResult {
    let Some(directory) = golden_dir()? else {
        return Ok(());
    };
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
    let fixtures: Value =
        serde_json::from_slice(&fs::read(directory.join("fixtures-service.json"))?)?;
    let absent = os_error_text(&std::io::Error::from_raw_os_error(2));
    let mut failures = Vec::new();
    for (number, sequence) in fixtures["sequences"]
        .as_array()
        .ok_or("list")?
        .iter()
        .enumerate()
    {
        let scratch = Scratch::new(&format!("service-{number}"))?;
        let root = scratch.path().to_str().ok_or("root")?.to_owned();
        let mut world = World::new(scratch.path(), &fixtures["files"], &fixtures["folders"])?;
        for (position, line) in sequence.as_array().ok_or("steps")?.iter().enumerate() {
            let line: Value = serde_json::from_str(
                &line
                    .to_string()
                    .replace("@ROOT@", &root)
                    .replace("No such file or directory", &absent),
            )?;
            let outcome = match world.run(&line[0])? {
                Ok(value) => json!({"ok": value}),
                Err(error) => json!({"err": error.to_string(), "kind": error.kind()}),
            };
            let marks = line[2]["marks"].as_object().ok_or("marks")?;
            let names: Vec<String> = marks.keys().cloned().collect();
            let state = world.state(&names)?;
            let mut different: Vec<String> = Vec::new();
            let cleaned = line[0]["op"] == json!("cleanup")
                && without_orphans(&line[1]["ok"], &outcome["ok"], &state["entries"]);
            if !cleaned && !same(&line[1], &outcome) {
                different.push(format!("result\n    {}\n    {outcome}", line[1]));
            }
            for (part, expected) in line[2].as_object().ok_or("state")? {
                let accepted = match part.as_str() {
                    "glyphs" => without_orphans(expected, &state[part], &state["entries"]),
                    _ => same(expected, &state[part]),
                };
                if !accepted {
                    different.push(format!("{part}\n    {expected}\n    {}", state[part]));
                }
            }
            if !different.is_empty() {
                failures.push(format!(
                    "{number}.{position} {}\n  {}",
                    line[0],
                    different.join("\n  ")
                ));
                break;
            }
        }
    }
    let count = failures.len();
    failures.truncate(6);
    assert!(
        count == 0,
        "{count} histories differ\n{}",
        failures.join("\n")
    );
    Ok(())
}
