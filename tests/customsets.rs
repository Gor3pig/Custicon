mod support;

use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use cairo::{Format, ImageSurface};
use custicon::customsets::{
    AddReport, MAX_FILES, MAX_SETS, add_icons, icon_names, import_set, list_sets, recover,
    remove_icon, remove_set,
};
use custicon::error::{CusticonError, Result};
use custicon::iconsets::{IconSets, Language, Rank};
use custicon::layout::MAX_FILE_BYTES;
use support::{Scratch, TestResult};

fn svg(size: u32) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 16\"><path d=\"M0 0h{size}v{size}H0z\"/></svg>"
    )
}

fn message<T>(result: Result<T>) -> String {
    match result {
        Err(CusticonError::IconSet(text)) => text,
        _ => String::new(),
    }
}

struct Folders {
    _scratch: Scratch,
    sets: PathBuf,
    source: PathBuf,
}

impl Folders {
    fn new(label: &str, files: &[&str]) -> std::io::Result<Self> {
        let scratch = Scratch::new(label)?;
        let source = scratch.path().join("source");
        fs::create_dir_all(&source)?;
        for name in files {
            fs::write(source.join(name), svg(16))?;
        }
        Ok(Self {
            sets: scratch.path().join("sets"),
            source,
            _scratch: scratch,
        })
    }

    fn leftovers(&self) -> usize {
        let items = fs::read_dir(&self.sets).into_iter().flatten().flatten();
        items
            .filter(|item| item.file_name().as_encoded_bytes().starts_with(b"."))
            .count()
    }

    fn revision(&self, slug: &str) -> std::io::Result<String> {
        fs::read_to_string(self.sets.join(slug).join("index.json"))
    }
}

#[test]
fn a_folder_becomes_a_searchable_set() -> TestResult {
    let folders = Folders::new("import", &["star.svg", "Heart Shape.SVG", "été (2).svg"])?;
    let report = import_set(&folders.sets, &folders.source, "  Mes   icônes ")?;
    assert_eq!(
        (report.slug.as_str(), report.added, report.ignored),
        ("mes-icones", 3, 0)
    );
    assert!(!report.replaced);
    let info = list_sets(&folders.sets);
    assert_eq!(info.len(), 1);
    assert_eq!((info[0].name.as_str(), info[0].count), ("Mes icônes", 3));
    assert_eq!(info[0].key(), "mine-mes-icones");
    assert_eq!(
        icon_names(&folders.sets, "mes-icones")?,
        ["ete-2", "heart-shape", "star"]
    );
    assert_eq!(folders.leftovers(), 0);
    let sets = IconSets::new(Path::new("/nowhere"), Some(folders.sets.clone()));
    let set = sets.for_name("mine-mes-icones:star").ok_or("set")?;
    assert!(set.is_user());
    assert_eq!(
        set.search("heart shape", 10, Rank::Tag),
        ["mine-mes-icones:heart-shape"]
    );
    assert_eq!(
        set.search("shape", 10, Rank::Word),
        ["mine-mes-icones:heart-shape"]
    );
    let shown = sets.display_name("mine-mes-icones:heart-shape", Language::French);
    assert_eq!(shown, "heart shape (Mes icônes)");
    remove_set(&folders.sets, "mes-icones")?;
    assert_eq!(sets.user_sets().len(), 1);
    assert!(sets.refreshed().user_sets().is_empty());
    Ok(())
}

#[test]
fn unusable_files_are_ignored_and_counted() -> TestResult {
    let folders = Folders::new("unusable", &["A b.svg", "a-b.svg", "good.svg", "....svg"])?;
    let source = &folders.source;
    fs::write(source.join("broken.svg"), "<svg")?;
    let mut picture = fs::File::create(source.join("picture.svg"))?;
    ImageSurface::create(Format::ARgb32, 16, 16)?.write_to_png(&mut picture)?;
    fs::write(source.join("notes.txt"), svg(16))?;
    fs::File::create(source.join("huge.svg"))?.set_len(MAX_FILE_BYTES + 1)?;
    symlink(source.join("good.svg"), source.join("link.svg"))?;
    fs::create_dir(source.join("folder.svg"))?;
    let pipe = source.join("pipe.svg");
    assert!(Command::new("mkfifo").arg(&pipe).status()?.success());
    let report = import_set(&folders.sets, source, "Mixed")?;
    assert_eq!((report.added, report.ignored), (2, 8));
    let empty = Folders::new("nothing", &[])?;
    assert_eq!(
        message(import_set(&empty.sets, &empty.source, "Nothing")),
        "no usable SVG file was found in this folder"
    );
    assert!(list_sets(&empty.sets).is_empty());
    assert_eq!(empty.leftovers(), 0);
    let file = source.join("good.svg");
    assert!(message(import_set(&empty.sets, &file, "x")).starts_with("choose a folder"));
    Ok(())
}

#[test]
fn a_set_is_replaced_as_a_whole_and_the_number_is_limited() -> TestResult {
    let folders = Folders::new("replace", &["one.svg", "two.svg"])?;
    for number in 0..MAX_SETS {
        import_set(&folders.sets, &folders.source, &format!("Set {number}"))?;
    }
    let refused = message(import_set(&folders.sets, &folders.source, "Too many"));
    assert!(refused.starts_with("at most 8 sets"), "{refused}");
    fs::remove_file(folders.source.join("one.svg"))?;
    assert!(import_set(&folders.sets, &folders.source, "Set 3")?.replaced);
    assert_eq!(icon_names(&folders.sets, "set-3")?, ["two"]);
    assert!(folders.revision("set-3")?.contains("\"revision\":2"));
    assert_eq!(list_sets(&folders.sets).len(), MAX_SETS);
    assert_eq!(folders.leftovers(), 0);
    Ok(())
}

#[test]
fn a_failed_import_keeps_the_previous_set() -> TestResult {
    let folders = Folders::new("failed", &["one.svg"])?;
    import_set(&folders.sets, &folders.source, "Set")?;
    fs::set_permissions(&folders.sets, Permissions::from_mode(0o500))?;
    let is_root = fs::create_dir(folders.sets.join("probe")).is_ok();
    let refused = message(import_set(&folders.sets, &folders.source, "Set"));
    fs::set_permissions(&folders.sets, Permissions::from_mode(0o700))?;
    if !is_root {
        assert!(refused.starts_with("cannot prepare the set: "), "{refused}");
    }
    assert_eq!(icon_names(&folders.sets, "set")?, ["one"]);
    Ok(())
}

#[test]
fn icons_are_added_replaced_and_removed() -> TestResult {
    let folders = Folders::new("editing", &["one.svg", "two.svg"])?;
    let sets = &folders.sets;
    import_set(sets, &folders.source, "Set")?;
    let extra = folders.source.join("extra");
    fs::create_dir(&extra)?;
    let add = |name: &str, content: String| -> std::io::Result<PathBuf> {
        fs::write(extra.join(name), content)?;
        Ok(extra.join(name))
    };
    let same = add("one.svg", svg(16))?;
    let fresh = add("Three Icon.svg", svg(4))?;
    let text = add("valid.txt", svg(4))?;
    let files = [same, fresh.clone(), text, fresh, extra.join("absent.svg")];
    let expected = AddReport {
        added: 1,
        replaced: 0,
        ignored: 4,
    };
    assert_eq!(add_icons(sets, "set", &files)?, expected);
    assert!(folders.revision("set")?.contains("\"revision\":1"));
    let newer = add("two.svg", svg(8))?;
    let expected = AddReport {
        added: 0,
        replaced: 1,
        ignored: 0,
    };
    assert_eq!(add_icons(sets, "set", &[newer])?, expected);
    assert_eq!(fs::read_to_string(sets.join("set/two.svg"))?, svg(8));
    assert!(folders.revision("set")?.contains("\"revision\":2"));
    assert_eq!(folders.leftovers(), 0);
    remove_icon(sets, "set", "one")?;
    remove_icon(sets, "set", "two")?;
    assert_eq!(icon_names(sets, "set")?, ["three-icon"]);
    assert!(message(remove_icon(sets, "set", "three-icon")).contains("at least one"));
    for unknown in ["one", "", "../../source/one", "three-icon.svg"] {
        assert_eq!(message(remove_icon(sets, "set", unknown)), "unknown icon");
    }
    Ok(())
}

#[test]
fn the_number_of_files_is_limited_but_replacing_stays_possible() -> TestResult {
    let folders = Folders::new("limit", &[])?;
    for number in 0..=MAX_FILES {
        fs::write(folders.source.join(format!("i{number:05}.svg")), svg(1))?;
    }
    let report = import_set(&folders.sets, &folders.source, "Big")?;
    assert_eq!((report.added, report.ignored), (MAX_FILES, 1));
    let extra = folders.source.join("other.svg");
    fs::write(&extra, svg(1))?;
    let newer = folders.source.join("i00000.svg");
    fs::write(&newer, svg(2))?;
    let expected = AddReport {
        added: 0,
        replaced: 1,
        ignored: 1,
    };
    assert_eq!(add_icons(&folders.sets, "big", &[extra, newer])?, expected);
    Ok(())
}

#[test]
fn links_and_unknown_sets_are_never_followed() -> TestResult {
    let folders = Folders::new("links", &["one.svg", "two.svg"])?;
    let sets = &folders.sets;
    import_set(sets, &folders.source, "Set")?;
    symlink(&folders.source, sets.join("sneaky"))?;
    symlink(folders.source.join("one.svg"), sets.join("set/planted.svg"))?;
    assert_eq!(
        list_sets(sets)
            .iter()
            .map(|info| info.count)
            .collect::<Vec<_>>(),
        [2]
    );
    let icons = IconSets::new(Path::new("/nowhere"), Some(sets.clone()));
    let set = icons.get("mine-set").ok_or("set")?;
    assert_eq!(set.all_names(), ["mine-set:one", "mine-set:two"]);
    assert!(set.file("mine-set:planted").is_err());
    assert!(set.file("mine-set:two").is_ok());
    fs::remove_file(sets.join("set/two.svg"))?;
    symlink(folders.source.join("one.svg"), sets.join("set/two.svg"))?;
    assert!(set.file("mine-set:two").is_err());
    for slug in [
        "sneaky",
        "../source",
        "",
        "nope",
        "/",
        ".hidden",
        "-set",
        "SET",
    ] {
        assert_eq!(message(remove_set(sets, slug)), "unknown set", "{slug}");
        assert_eq!(message(add_icons(sets, slug, &[])), "unknown set", "{slug}");
        assert_eq!(message(icon_names(sets, slug)), "unknown set", "{slug}");
    }
    assert!(folders.source.join("one.svg").exists());
    Ok(())
}

#[test]
fn damaged_descriptions_fall_back_to_the_folder_name() -> TestResult {
    let folders = Folders::new("damaged", &["one.svg"])?;
    import_set(&folders.sets, &folders.source, "Fine")?;
    let set = folders.sets.join("fine");
    for damaged in ["{not json", "[]", "{\"name\": 3}", "{\"name\": \"!\"}"] {
        fs::write(set.join("meta.json"), damaged)?;
        fs::write(set.join("index.json"), damaged)?;
        assert_eq!(list_sets(&folders.sets)[0].name, "fine");
        let icons = IconSets::new(Path::new("/nowhere"), Some(folders.sets.clone()));
        let icon_set = icons.get("mine-fine").ok_or("set")?;
        assert_eq!((icon_set.revision(), icon_set.all_names().len()), (1, 1));
    }
    Ok(())
}

#[test]
fn a_set_lost_during_its_replacement_comes_back() -> TestResult {
    let folders = Folders::new("recover", &["one.svg", "two.svg"])?;
    let sets = &folders.sets;
    import_set(sets, &folders.source, "Mon jeu")?;
    let healthy = list_sets(sets);
    let interrupted = sets.join(".tmp-1-1");
    let unfinished = sets.join(".tmp-1-2");
    let unreadable = sets.join(".tmp-1-3");
    let recent = sets.join(".tmp-1-4");
    for folder in [&interrupted, &unfinished, &recent] {
        fs::create_dir(folder)?;
    }
    fs::create_dir_all(unreadable.join("previous"))?;
    fs::write(unfinished.join("one.svg"), svg(16))?;
    fs::rename(sets.join("mon-jeu"), interrupted.join("previous"))?;
    let old = SystemTime::now() - Duration::from_secs(120);
    for folder in [&unfinished, &unreadable] {
        fs::File::open(folder)?.set_modified(old)?;
    }
    assert!(!recover(sets));
    assert!(list_sets(sets).is_empty() && interrupted.exists());
    assert!(!unfinished.exists() && unreadable.exists());
    fs::File::open(&interrupted)?.set_modified(old)?;
    assert!(recover(sets));
    assert_eq!(list_sets(sets), healthy);
    assert!(!interrupted.exists() && recent.exists());
    fs::create_dir_all(&interrupted)?;
    import_set(sets, &folders.source, "Autre")?;
    fs::rename(sets.join("autre"), interrupted.join("previous"))?;
    fs::write(folders.source.join("three.svg"), svg(8))?;
    import_set(sets, &folders.source, "Autre")?;
    fs::File::open(&interrupted)?.set_modified(old)?;
    assert!(!recover(sets));
    assert_eq!(icon_names(sets, "autre")?.len(), 3);
    assert!(!interrupted.exists());
    Ok(())
}
