mod support;

use std::cell::Cell;
use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use custicon::error::CusticonError;
use custicon::metadata::{read_custom_icon, write_custom_icon};
use custicon::preferences::MAX_STYLES;
use custicon::registry::Backend;
use custicon::reports::{Reset, Status};
use custicon::service::{Service, Surroundings};
use custicon::settings::Settings;
use custicon::store::Store;
use gio::glib;
use support::{Scratch, TestResult};

type Failure = Box<dyn std::error::Error>;

const USER_ICON: &str = "file:///home/someone/my-icon.png";
const PLAIN: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\"><path d=\"M0 0h16v16H0z\"/></svg>";

struct Workspace(PathBuf);

impl Workspace {
    fn new(label: &str) -> std::io::Result<Self> {
        let name = format!("custicon-service-{label}-{}", std::process::id());
        let root = glib::user_cache_dir().join(name);
        let theme = root.join("themes/Blue");
        fs::create_dir_all(theme.join("scalable/places"))?;
        fs::create_dir_all(root.join("folders"))?;
        fs::write(
            theme.join("index.theme"),
            "[Icon Theme]\nName=Blue\nDirectories=scalable/places\n\n[scalable/places]\nSize=128\nMinSize=8\nMaxSize=512\nType=Scalable\nContext=Places\n",
        )?;
        for name in ["folder", "star-symbolic", "heart-symbolic"] {
            fs::write(theme.join(format!("scalable/places/{name}.svg")), PLAIN)?;
        }
        fs::write(
            theme.join("scalable/places/heart-symbolic.svg"),
            PLAIN.replace("16v16H0", "9v9H0"),
        )?;
        Ok(Self(root))
    }

    fn service(&self, backend: Backend) -> Service {
        let around = Surroundings {
            theme_name: Box::new(|| "Blue".to_owned()),
            accent_color: Box::new(|| "#3584e4".to_owned()),
            search_dirs: Some(vec![self.0.join("themes")]),
            backend,
            icon_sets: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/custicon"),
        };
        Service::new(Store::new(self.0.join("data")), around)
    }

    fn folder(&self, name: &str) -> std::io::Result<PathBuf> {
        let folder = self.0.join("folders").join(name);
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("note.txt"), "keep me")?;
        Ok(folder)
    }

    fn icons(&self) -> usize {
        let items = ["icons", "glyphs"].map(|name| fs::read_dir(self.0.join("data").join(name)));
        items.into_iter().flatten().flatten().count()
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        for name in ["data", "folders/docs", "folders/moved"] {
            let _ = fs::set_permissions(self.0.join(name), Permissions::from_mode(0o700));
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn star() -> Settings {
    Settings::named("star-symbolic")
}

fn heart() -> Settings {
    Settings::named("heart-symbolic")
}

fn links_keep_their_own_icon() -> TestResult {
    let workspace = Workspace::new("links")?;
    let service = workspace.service(Backend::Gvfs);
    let folder = workspace.folder("docs")?;
    let link = folder.with_file_name("link");
    symlink("docs", &link)?;
    service.apply(&folder, &star())?;
    assert_eq!(service.reset(&link)?, Reset::Unknown);
    service.forget(&link)?;
    assert!(read_custom_icon(&folder)?.is_some());
    let through_dots = folder.join("..").join("link/");
    let entry = service.apply(&through_dots, &heart())?;
    assert_eq!(Path::new(&entry.folder), link);
    assert_ne!(read_custom_icon(&link)?, read_custom_icon(&folder)?);
    assert_eq!(
        service
            .reset_many(std::slice::from_ref(&link))
            .restored
            .len(),
        1
    );
    assert_eq!(read_custom_icon(&link)?, None);
    assert_eq!(service.reset(&folder)?, Reset::Restored);
    assert_eq!(workspace.icons(), 0);

    let other = workspace.service(Backend::Directory);
    assert_eq!(Path::new(&other.apply(&link, &star())?.folder), folder);
    assert_eq!(other.reset(&link)?, Reset::Restored);
    assert!(!folder.join(".directory").exists());
    symlink("nowhere", folder.with_file_name("broken"))?;
    symlink("loop", folder.with_file_name("loop"))?;
    for name in ["broken", "loop", "docs/note.txt", "absent"] {
        let refused = service.apply(&folder.with_file_name(name), &star());
        assert!(matches!(refused, Err(CusticonError::Folder(_))), "{name}");
    }
    for unusable in ["", "a\0b"] {
        let refused = service.apply(Path::new(unusable), &star());
        assert!(refused.is_err_and(|e| e.to_string().starts_with("unusable folder path")));
    }
    assert!(service.store().all()?.is_empty());
    Ok(())
}

fn a_previous_icon_comes_back() -> TestResult {
    let workspace = Workspace::new("previous")?;
    let service = workspace.service(Backend::Gvfs);
    let folder = workspace.folder("docs")?;
    write_custom_icon(&folder, Some(USER_ICON))?;
    service.apply(&folder, &star())?;
    let entry = service.apply(&folder, &heart())?;
    assert_eq!(entry.previous.as_deref(), Some(USER_ICON));
    assert_eq!(workspace.icons(), 1);
    assert_eq!(service.reset(&folder)?, Reset::Restored);
    assert_eq!(read_custom_icon(&folder)?.as_deref(), Some(USER_ICON));
    service.apply(&folder, &star())?;
    write_custom_icon(&folder, Some("file:///other.png"))?;
    assert_eq!(service.reset(&folder)?, Reset::KeptUserIcon);
    assert_eq!(
        read_custom_icon(&folder)?.as_deref(),
        Some("file:///other.png")
    );
    write_custom_icon(&folder, None)?;
    Ok(())
}

fn changing_the_engine_moves_the_mark() -> TestResult {
    let workspace = Workspace::new("engine")?;
    let gvfs = workspace.service(Backend::Gvfs);
    let directory = workspace.service(Backend::Directory);
    let folder = workspace.folder("docs")?;
    write_custom_icon(&folder, Some(USER_ICON))?;
    let first = gvfs.apply(&folder, &star())?;
    fs::create_dir(folder.join(".directory"))?;
    assert!(directory.apply(&folder, &heart()).is_err());
    assert_eq!(gvfs.store().get(&first.folder)?, Some(first.clone()));
    assert_eq!(gvfs.status(&first), Status::Ok);
    fs::remove_dir(folder.join(".directory"))?;
    let second = directory.apply(&folder, &heart())?;
    assert_eq!(
        (second.backend, second.previous.clone()),
        (Backend::Directory, None)
    );
    assert!(second.directory_created);
    assert_eq!(read_custom_icon(&folder)?.as_deref(), Some(USER_ICON));
    assert_eq!(directory.status(&second), Status::Ok);
    assert_eq!(directory.reset(&folder)?, Reset::Restored);
    write_custom_icon(&folder, None)?;
    Ok(())
}

fn failures_leave_everything_as_it_was() -> TestResult {
    let workspace = Workspace::new("failures")?;
    let service = workspace.service(Backend::Directory);
    let folder = workspace.folder("docs")?;
    let picture = workspace.0.join("mine.svg");
    fs::write(&picture, PLAIN.replace("16v16H0", "8v8H0"))?;
    let mine = Settings {
        glyph_file: Some(picture.to_string_lossy().into_owned()),
        ..Settings::default()
    };
    fs::set_permissions(&folder, Permissions::from_mode(0o500))?;
    if fs::write(folder.join("probe"), "").is_ok() {
        return Ok(());
    }
    let refused = service.apply(&folder, &mine);
    assert!(matches!(refused, Err(CusticonError::Metadata(_))));
    assert!(service.store().all()?.is_empty());
    assert_eq!(workspace.icons(), 0);

    fs::set_permissions(&folder, Permissions::from_mode(0o700))?;
    let first = service.apply(&folder, &star())?;
    fs::set_permissions(&folder, Permissions::from_mode(0o500))?;
    assert!(service.apply(&folder, &mine).is_err());
    fs::set_permissions(&folder, Permissions::from_mode(0o700))?;
    assert_eq!(service.store().get(&first.folder)?, Some(first.clone()));
    assert_eq!(service.status(&first), Status::Ok);
    assert_eq!(workspace.icons(), 1);

    let data = workspace.0.join("data");
    fs::set_permissions(&data, Permissions::from_mode(0o500))?;
    assert!(matches!(
        service.apply(&folder, &mine),
        Err(CusticonError::Store(_))
    ));
    fs::set_permissions(&data, Permissions::from_mode(0o700))?;
    assert_eq!(service.status(&first), Status::Ok);
    assert_eq!(workspace.icons(), 1);

    let moved = workspace.folder("moved")?;
    fs::rename(&folder, folder.with_file_name("gone"))?;
    fs::set_permissions(&moved, Permissions::from_mode(0o500))?;
    assert!(service.relocate(&first.folder, &moved).is_err());
    fs::set_permissions(&moved, Permissions::from_mode(0o700))?;
    assert_eq!(
        service.store().all()?.into_keys().collect::<Vec<_>>(),
        [first.folder]
    );
    Ok(())
}

fn a_theme_is_loaded_once_until_refreshed() -> TestResult {
    let workspace = Workspace::new("cache")?;
    let service = workspace.service(Backend::Directory);
    let folder = workspace.folder("docs")?;
    let first = service.apply(&folder, &star())?;
    let green = PLAIN.replace("<path", "<path fill=\"#33cc66\"");
    fs::write(
        workspace.0.join("themes/Blue/scalable/places/folder.svg"),
        green,
    )?;
    let report = service.regenerate_all()?;
    assert_eq!(report.updated, [first.folder.as_str()]);
    let second = service.store().get(&first.folder)?.ok_or("entry")?;
    assert_ne!(second.color, first.color);
    assert_eq!(service.regenerate_all()?.unchanged, [first.folder]);
    Ok(())
}

fn the_accent_is_only_asked_when_needed() -> TestResult {
    let workspace = Workspace::new("accent")?;
    let asked = Rc::new(Cell::new(0));
    let counter = Rc::clone(&asked);
    let around = Surroundings {
        theme_name: Box::new(|| "Blue".to_owned()),
        accent_color: Box::new(move || {
            counter.set(counter.get() + 1);
            "#3584e4".to_owned()
        }),
        search_dirs: Some(vec![workspace.0.join("themes")]),
        backend: Backend::Directory,
        icon_sets: PathBuf::from("/nowhere"),
    };
    let service = Service::new(Store::new(workspace.0.join("data")), around);
    service.apply(&workspace.folder("plain")?, &star())?;
    assert!(service.outdated(&service.customized()?).is_empty());
    assert_eq!(asked.get(), 0);
    let follows = Settings {
        accent: true,
        ..star()
    };
    for name in ["one", "two"] {
        service.apply(&workspace.folder(name)?, &follows)?;
    }
    asked.set(0);
    assert!(service.outdated(&service.customized()?).is_empty());
    assert_eq!(asked.get(), 1);
    Ok(())
}

fn files_that_cannot_be_exchanged_are_explained() -> TestResult {
    let scratch = Scratch::new("exchange")?;
    let workspace = Workspace::new("exchange")?;
    let service = workspace.service(Backend::Directory);
    let folder = scratch.path();
    let reason = |error: CusticonError| error.to_string();
    let nowhere = folder.join("absent/x.json");
    let refused = [
        service.export_backup(&nowhere).err().map(reason),
        service.export_styles(&nowhere).err().map(reason),
        service.inspect_backup(&nowhere).err().map(reason),
    ];
    assert!(
        refused
            .iter()
            .flatten()
            .filter(|text| text.contains(" x.json: "))
            .count()
            == 3
    );
    let file = folder.join("styles.json");
    for damaged in ["", "[]", "{}", "{\"styles\": 3}", "{\"styles\": "] {
        fs::write(&file, damaged)?;
        let text = service.import_styles(&file).err().map(reason);
        assert_eq!(text.as_deref(), Some("this is not a Custicon styles file"));
    }
    for name in ["Straße", "Zwei"] {
        service.save_style(name, &star().appearance())?;
    }
    assert_eq!(service.export_styles(&file)?, 2);
    service.delete_style("Zwei")?;
    fs::write(
        &file,
        fs::read_to_string(&file)?.replace("Straße", "STRASSE"),
    )?;
    assert_eq!(service.import_styles(&file)?, (2, 0));
    let names: Vec<String> = service
        .styles()
        .into_iter()
        .map(|style| style.name)
        .collect();
    assert_eq!(names, ["STRASSE", "Zwei"]);
    Ok(())
}

fn a_removed_icon_can_be_brought_back() -> TestResult {
    let workspace = Workspace::new("snapshot")?;
    let service = workspace.service(Backend::Directory);
    let folder = workspace.folder("docs")?;
    let picture = workspace.0.join("mine.svg");
    fs::write(&picture, PLAIN)?;
    let mine = Settings {
        glyph_file: Some(picture.to_string_lossy().into_owned()),
        ..Settings::default()
    };
    let entry = service.apply(&folder, &mine)?;
    let saved = service.snapshot(&entry.folder)?.ok_or("snapshot")?;
    service.reset(&folder)?;
    fs::remove_file(&picture)?;
    assert_eq!(workspace.icons(), 0);
    assert_eq!(service.restore(&saved)?, entry);
    assert_eq!(workspace.icons(), 2);
    assert_eq!(service.snapshot("/nowhere")?, None);
    Ok(())
}

fn a_pictogram_that_left_the_theme_is_noticed() -> TestResult {
    let workspace = Workspace::new("left")?;
    let service = workspace.service(Backend::Directory);
    service.apply(&workspace.folder("docs")?, &star())?;
    fs::remove_file(
        workspace
            .0
            .join("themes/Blue/scalable/places/star-symbolic.svg"),
    )?;
    let report = service.regenerate_all()?;
    let messages: Vec<&str> = report
        .failed
        .as_slice()
        .iter()
        .map(|(_, m)| m.as_str())
        .collect();
    assert_eq!(messages, ["star-symbolic not found in theme Adwaita"]);
    Ok(())
}

fn preferences_are_limited_and_never_overwritten() -> TestResult {
    let workspace = Workspace::new("limits")?;
    let service = workspace.service(Backend::Directory);
    for name in ["a", "b", "c"] {
        assert!(service.set_favorite(name, true));
    }
    assert!(service.set_favorite("b", false));
    assert_eq!(service.picker_memory().favorites, ["c", "a"]);
    let small = Settings {
        size: 0.5,
        ..star()
    };
    let large = Settings {
        size: 2.0,
        ..star()
    };
    assert!(service.remember_appearance(&small));
    let file = workspace.0.join("backup.json");
    for number in 0..MAX_STYLES {
        service.save_style(&format!("Style {number}"), &small.appearance())?;
    }
    service.export_backup(&file)?;
    assert!(service.save_style("Another", &small.appearance()).is_err());
    service.save_style("style 3", &large.appearance())?;
    service.delete_style("Style 0")?;
    service.save_style("Another", &small.appearance())?;
    assert!(service.remember_appearance(&large));
    let report = service.import_backup(&file)?;
    assert_eq!((report.styles_added, report.styles_rejected), (0, 1));
    assert_eq!(service.styles().len(), MAX_STYLES);
    assert_eq!(service.remembered_appearance(), large.appearance());
    Ok(())
}

fn metadata_works() -> Result<bool, Failure> {
    let workspace = Workspace::new("probe")?;
    let folder = workspace.folder("probe")?;
    let works = write_custom_icon(&folder, Some(USER_ICON)).is_ok();
    if works {
        write_custom_icon(&folder, None)?;
    } else if std::env::var_os("CUSTICON_REQUIRE_METADATA").is_some() {
        return Err("gvfs metadata does not work here".into());
    }
    Ok(works)
}

#[test]
fn folders_are_customized_safely() -> TestResult {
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
    failures_leave_everything_as_it_was()?;
    a_theme_is_loaded_once_until_refreshed()?;
    the_accent_is_only_asked_when_needed()?;
    files_that_cannot_be_exchanged_are_explained()?;
    a_removed_icon_can_be_brought_back()?;
    a_pictogram_that_left_the_theme_is_noticed()?;
    preferences_are_limited_and_never_overwritten()?;
    if metadata_works()? {
        links_keep_their_own_icon()?;
        a_previous_icon_comes_back()?;
        changing_the_engine_moves_the_mark()?;
    }
    Ok(())
}
