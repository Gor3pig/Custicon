mod support;

use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

use custicon::atomic::FileLock;
use custicon::error::CusticonError;
use custicon::preferences::{
    ColorScheme, MAX_FAVORITES, MAX_RECENT, PickerMemory, Style, WindowState,
};
use custicon::registry::{Backend, Entry};
use custicon::store::{GlyphFormat, Store};
use serde_json::json;
use support::{Scratch, TestResult};

const WORKER_ROOT: &str = "CUSTICON_TEST_STORE_ROOT";
const WORKER_NAME: &str = "CUSTICON_TEST_STORE_WORKER";
const WRITES: usize = 60;

fn digest(number: u32) -> String {
    format!("{number:032x}")
}

fn entry(folder: &str, digest: &str) -> Entry {
    Entry {
        folder: folder.to_owned(),
        digest: digest.to_owned(),
        theme: "Adwaita".to_owned(),
        color: "#438de6".to_owned(),
        settings: json!({"glyph_name": "star-symbolic"})
            .as_object()
            .cloned()
            .unwrap_or_default(),
        previous: None,
        backend: Backend::Gvfs,
        directory_created: false,
    }
}

fn message<T>(result: Result<T, CusticonError>) -> String {
    result
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default()
}

fn files(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|item| item.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn backup(store: &Store) -> PathBuf {
    store.root().join("registry.json.bak")
}

fn two_folders(store: &Store) -> TestResult {
    let writer = store.begin()?;
    writer.put(entry("/a", &digest(1)))?;
    writer.put(entry("/b", &digest(2)))?;
    Ok(())
}

#[test]
fn reading_an_absent_store_gives_nothing_and_creates_nothing() -> TestResult {
    let scratch = Scratch::new("absent")?;
    let store = Store::new(scratch.path().join("data"));
    assert!(store.all()?.is_empty());
    assert_eq!(store.get("/a")?, None);
    assert_eq!(store.load_defaults(), None);
    assert_eq!(store.load_picker(), PickerMemory::default());
    assert_eq!(store.load_color_scheme(), ColorScheme::System);
    assert!(store.load_styles().is_empty());
    assert!(!store.root().exists());
    assert_eq!(store.begin()?.prune()?, Vec::<String>::new());
    Ok(())
}

#[test]
fn icons_are_stored_once_and_a_damaged_copy_is_repaired() -> TestResult {
    let scratch = Scratch::new("icons")?;
    let store = Store::new(scratch.path());
    let writer = store.begin()?;
    let name = writer.save_icon("<svg>é</svg>")?;
    let path = store.icon_path(&name);
    let before = fs::metadata(&path)?.modified()?;
    assert_eq!(writer.save_icon("<svg>é</svg>")?, name);
    assert_eq!(fs::metadata(&path)?.modified()?, before);
    assert_eq!(fs::read_to_string(&path)?, "<svg>é</svg>");
    assert_eq!(files(&store.icons_dir()).len(), 1);
    File::create(&path)?;
    writer.save_icon("<svg>é</svg>")?;
    assert_eq!(fs::read_to_string(&path)?, "<svg>é</svg>");
    assert_ne!(writer.save_icon("<svg/>")?, name);
    let glyph = writer.save_glyph(b"data", GlyphFormat::Png)?;
    assert!(glyph.ends_with(".png"));
    let kept = store.glyph_path(&glyph).ok_or("glyph path")?;
    assert_eq!(fs::read(kept)?, b"data");
    assert_eq!(store.glyph_path("../registry.json"), None);
    assert_eq!(store.glyph_path(&glyph.replace(".png", ".exe")), None);
    Ok(())
}

#[test]
fn only_addresses_of_stored_icons_are_owned() {
    let store = Store::new("/data/é");
    let uri = store.icon_uri(&digest(1));
    assert_eq!(uri, format!("file:///data/%C3%A9/icons/{}.svg", digest(1)));
    assert!(store.owns_uri(&uri));
    for foreign in [
        "",
        "file:///somewhere/else.svg",
        "file:///data/%C3%A9/icons",
        "file:///data/%C3%A9/icons/x.svg",
        &uri.replace(".svg", ".png"),
        &uri.replace("icons/", "icons"),
    ] {
        assert!(!store.owns_uri(foreign), "{foreign}");
    }
}

#[test]
fn entries_are_added_replaced_and_removed() -> TestResult {
    let scratch = Scratch::new("entries")?;
    let store = Store::new(scratch.path());
    two_folders(&store)?;
    let mut item = entry("/a", &digest(3));
    item.previous = Some("file:///old.png".to_owned());
    item.backend = Backend::Directory;
    item.directory_created = true;
    let writer = store.begin()?;
    writer.put(item.clone())?;
    assert_eq!(Store::new(scratch.path()).get("/a")?, Some(item.clone()));
    assert_eq!(writer.remove("/a")?, Some(item));
    assert_eq!(writer.remove("/a")?, None);
    assert_eq!(store.all()?.into_keys().collect::<Vec<_>>(), ["/b"]);
    Ok(())
}

#[test]
fn unusable_entries_are_refused_before_the_registry_is_touched() -> TestResult {
    let scratch = Scratch::new("refused")?;
    let store = Store::new(scratch.path());
    two_folders(&store)?;
    let before = fs::read(store.registry_path())?;
    let mut nested = entry("/c", &digest(3));
    nested.settings.insert("list".to_owned(), json!([1]));
    for bad in [entry("relative", &digest(1)), entry("/c", "abc"), nested] {
        assert!(store.begin()?.put(bad).is_err());
    }
    assert_eq!(fs::read(store.registry_path())?, before);
    Ok(())
}

#[test]
fn a_damaged_registry_is_recovered_from_its_backup() -> TestResult {
    let scratch = Scratch::new("recover")?;
    let store = Store::new(scratch.path());
    two_folders(&store)?;
    let good = fs::read(backup(&store))?;
    fs::write(store.registry_path(), "{not json")?;
    assert_eq!(store.all()?.into_keys().collect::<Vec<_>>(), ["/a"]);
    store.begin()?.put(entry("/c", &digest(3)))?;
    assert_eq!(fs::read(backup(&store))?, good);
    assert_eq!(store.all()?.into_keys().collect::<Vec<_>>(), ["/a", "/c"]);
    fs::remove_file(store.registry_path())?;
    assert_eq!(store.all()?.len(), 1);
    Ok(())
}

#[test]
fn an_unchanged_entry_is_not_written_again_but_a_damaged_registry_is_repaired() -> TestResult {
    let scratch = Scratch::new("unchanged")?;
    let store = Store::new(scratch.path().join("data"));
    two_folders(&store)?;
    let before = fs::metadata(store.registry_path())?.modified()?;
    store.begin()?.put(entry("/a", &digest(1)))?;
    assert_eq!(fs::metadata(store.registry_path())?.modified()?, before);
    fs::write(store.registry_path(), "damaged")?;
    store.begin()?.put(entry("/a", &digest(1)))?;
    assert!(fs::read_to_string(store.registry_path())?.contains("\"/a\""));
    Ok(())
}

#[test]
fn a_registry_that_cannot_be_read_is_reported_and_left_alone() -> TestResult {
    let scratch = Scratch::new("unreadable")?;
    let store = Store::new(scratch.path());
    fs::write(store.registry_path(), "[]")?;
    fs::write(backup(&store), "also broken")?;
    let problem = message(store.all());
    assert!(
        problem.starts_with(
            "unreadable registry: registry.json: unsupported registry; registry.json.bak: "
        ),
        "{problem}"
    );
    let writer = store.begin()?;
    let icon = writer.save_icon("<svg/>")?;
    assert!(writer.put(entry("/a", &digest(1))).is_err());
    assert!(writer.prune().is_err());
    writer.release_icon(&icon);
    assert!(store.icon_path(&icon).exists());
    assert_eq!(fs::read(store.registry_path())?, b"[]");
    Ok(())
}

#[test]
fn unused_files_are_removed_and_used_ones_kept() -> TestResult {
    let scratch = Scratch::new("prune")?;
    let store = Store::new(scratch.path());
    let writer = store.begin()?;
    let kept = writer.save_icon("<svg>kept</svg>")?;
    let lost = writer.save_icon("<svg>lost</svg>")?;
    let glyph = writer.save_glyph(b"kept", GlyphFormat::Svg)?;
    let stray = writer.save_glyph(b"stray", GlyphFormat::Svg)?;
    let mut item = entry("/a", &kept);
    item.settings.insert("glyph_copy".to_owned(), json!(glyph));
    writer.put(item.clone())?;
    writer.put(Entry {
        folder: "/b".to_owned(),
        ..item
    })?;
    assert_eq!(writer.prune()?, [lost, stray]);
    writer.remove("/a")?;
    writer.release_icon(&kept);
    writer.release_glyph(&glyph);
    let outside = scratch.path().join("outside.svg");
    File::create(&outside)?;
    writer.release_icon("../outside");
    assert!(outside.exists());
    assert!(store.icon_path(&kept).exists());
    assert_eq!(files(&store.glyphs_dir()), std::slice::from_ref(&glyph));
    writer.remove("/b")?;
    writer.release_icon(&kept);
    writer.release_glyph(&glyph);
    assert!(files(&store.icons_dir()).is_empty() && files(&store.glyphs_dir()).is_empty());
    Ok(())
}

#[test]
fn nothing_is_pruned_from_an_outdated_backup() -> TestResult {
    let scratch = Scratch::new("outdated")?;
    let store = Store::new(scratch.path());
    let writer = store.begin()?;
    writer.put(entry("/a", &digest(1)))?;
    let recent = writer.save_icon("<svg>recent</svg>")?;
    writer.put(entry("/b", &recent))?;
    fs::write(store.registry_path(), "")?;
    assert_eq!(writer.prune()?, Vec::<String>::new());
    assert!(store.icon_path(&recent).exists());
    Ok(())
}

#[test]
fn only_abandoned_temporary_files_are_removed() -> TestResult {
    let scratch = Scratch::new("temporary")?;
    let store = Store::new(scratch.path());
    two_folders(&store)?;
    fs::create_dir_all(store.icons_dir())?;
    let old = [
        scratch.path().join("registry.json.tmp"),
        store.icons_dir().join("x.svg.1-1.tmp"),
    ];
    for path in &old {
        File::create(path)?.set_modified(SystemTime::now() - Duration::from_secs(120))?;
    }
    let active = scratch.path().join("window.json.9-9.tmp");
    File::create(&active)?;
    store.begin()?.remove_temporary_files();
    assert!(!old.iter().any(|path| path.exists()));
    assert!(active.exists());
    assert!(store.registry_path().exists());
    Ok(())
}

#[test]
fn failed_writes_are_reported_and_leave_nothing_behind() -> TestResult {
    let scratch = Scratch::new("failures")?;
    let blocker = scratch.path().join("blocker");
    File::create(&blocker)?;
    let blocked = Store::new(blocker.join("inside"));
    assert!(message(blocked.begin()).starts_with("cannot lock the registry: "));
    let state = WindowState {
        width: 800,
        height: 600,
        maximized: false,
    };
    assert!(message(blocked.save_window(state)).starts_with("cannot write window.json: "));
    let store = Store::new(scratch.path());
    fs::create_dir(scratch.path().join("window.json"))?;
    let problem = message(store.save_window(state));
    assert!(
        problem.starts_with("cannot write window.json: "),
        "{problem}"
    );
    assert!(!problem.contains("os error"), "{problem}");
    assert_eq!(files(scratch.path()), ["blocker", "window.json"]);
    Ok(())
}

#[test]
fn a_read_only_store_keeps_its_content() -> TestResult {
    let scratch = Scratch::new("readonly")?;
    let store = Store::new(scratch.path().join("data"));
    two_folders(&store)?;
    fs::set_permissions(store.root(), fs::Permissions::from_mode(0o500))?;
    let probe = File::create(store.root().join("probe")).is_ok();
    let result = store.begin()?.put(entry("/c", &digest(3)));
    fs::set_permissions(store.root(), fs::Permissions::from_mode(0o700))?;
    if !probe {
        assert!(message(result).starts_with("cannot back up the registry: "));
        assert_eq!(store.all()?.len(), 2);
    }
    Ok(())
}

#[test]
fn a_busy_lock_is_reported_after_the_wait_and_freed_afterwards() -> TestResult {
    let scratch = Scratch::new("lock")?;
    let path = scratch.path().join("registry.lock");
    let held = FileLock::acquire(&path, Duration::ZERO)?;
    let patience = Duration::from_millis(50);
    let started = Instant::now();
    let refused = FileLock::acquire(&path, patience)
        .err()
        .map(|error| error.kind());
    assert_eq!(refused, Some(std::io::ErrorKind::TimedOut));
    assert!(started.elapsed() >= patience);
    drop(held);
    FileLock::acquire(&path, Duration::ZERO)?;
    Ok(())
}

#[test]
fn store_worker() -> TestResult {
    let (Ok(root), Ok(name)) = (std::env::var(WORKER_ROOT), std::env::var(WORKER_NAME)) else {
        return Ok(());
    };
    let store = Store::new(root);
    for number in 0..WRITES {
        let writer = store.begin()?;
        let icon = writer.save_icon(&format!("<svg>{name}{number}</svg>"))?;
        writer.put(entry(&format!("/{name}/{number}"), &icon))?;
        writer.prune()?;
        drop(writer);
        store.save_defaults(&entry("/x", "").settings)?;
        if number % 20 == 0 {
            store.begin()?.remove_temporary_files();
        }
    }
    Ok(())
}

#[test]
fn simultaneous_processes_lose_nothing() -> TestResult {
    let scratch = Scratch::new("processes")?;
    let mut workers = Vec::new();
    for name in ["a", "b", "c"] {
        workers.push(
            Command::new(std::env::current_exe()?)
                .args(["--exact", "store_worker"])
                .env(WORKER_ROOT, scratch.path())
                .env(WORKER_NAME, name)
                .output_in_background()?,
        );
    }
    for worker in workers {
        let output = worker.wait_with_output()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
    let store = Store::new(scratch.path());
    let entries = store.all()?;
    assert_eq!(entries.len(), 3 * WRITES);
    assert!(
        entries
            .values()
            .all(|item| store.icon_path(&item.digest).exists())
    );
    assert!(
        !files(scratch.path())
            .iter()
            .any(|name| name.ends_with(".tmp"))
    );
    Ok(())
}

trait Background {
    fn output_in_background(&mut self) -> std::io::Result<std::process::Child>;
}

impl Background for Command {
    fn output_in_background(&mut self) -> std::io::Result<std::process::Child> {
        self.stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
    }
}

#[test]
fn preferences_come_back_cleaned_and_limited() -> TestResult {
    let scratch = Scratch::new("preferences")?;
    let store = Store::new(scratch.path());
    let names: Vec<String> = (0..200).map(|number| format!("icon-{number}")).collect();
    store.save_picker(&PickerMemory {
        recent: names.clone(),
        favorites: names.clone(),
    })?;
    let loaded = store.load_picker();
    assert_eq!(loaded.recent, names[..MAX_RECENT]);
    assert_eq!(loaded.favorites, names[..MAX_FAVORITES]);
    let odd = ["a", "", "a", "b\0c", &"é".repeat(101), "d"]
        .map(str::to_owned)
        .to_vec();
    store.save_picker(&PickerMemory {
        recent: odd,
        favorites: Vec::new(),
    })?;
    assert_eq!(store.load_picker().recent, ["a", "d"]);
    let state = WindowState {
        width: 360,
        height: 10000,
        maximized: true,
    };
    store.save_window(state)?;
    for (width, height) in [(359, 600), (800, 10001)] {
        assert!(
            store
                .save_window(WindowState {
                    width,
                    height,
                    maximized: false
                })
                .is_err()
        );
    }
    assert_eq!(store.load_window(), Some(state));
    for scheme in [ColorScheme::Light, ColorScheme::Dark, ColorScheme::System] {
        store.save_color_scheme(scheme)?;
        assert_eq!(store.load_color_scheme(), scheme);
    }
    let values = entry("/a", "").settings;
    store.save_defaults(&values)?;
    assert_eq!(store.load_defaults(), Some(values.clone()));
    let styles = [Style {
        name: "Été".to_owned(),
        appearance: values,
    }];
    store.save_styles(&styles)?;
    assert_eq!(store.load_styles(), styles);
    Ok(())
}
