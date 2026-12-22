mod support;

use std::fs;
use std::path::{Path, PathBuf};

use custicon::themes::ThemeCache;
use support::{Scratch, TestResult};

const SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\"/>";

fn make_theme(root: &Path, name: &str, inherits: &str, icons: &[&str]) -> std::io::Result<PathBuf> {
    let theme = root.join(name);
    fs::create_dir_all(theme.join("scalable/places"))?;
    let index = format!(
        "[Icon Theme]\nName={name}\nInherits={inherits}\nDirectories=scalable/places\n\n[scalable/places]\nSize=128\nMinSize=8\nMaxSize=512\nType=Scalable\nContext=Places\n"
    );
    fs::write(theme.join("index.theme"), index)?;
    for icon in icons {
        fs::write(theme.join(format!("scalable/places/{icon}.svg")), SVG)?;
    }
    Ok(theme)
}

#[test]
fn themes_are_searched_cached_and_refreshed() -> TestResult {
    let scratch = Scratch::new("themes")?;
    let root = scratch.path();
    let cache = ThemeCache::new(Some(vec![root.to_path_buf()]));
    let names = [
        "star-symbolic",
        "starred-symbolic",
        "music-symbolic",
        "folder",
    ];
    let base = make_theme(root, "Base", "hicolor", &names)?;
    let theme = match cache.get("Base") {
        Ok(theme) => theme,
        Err(error) if std::env::var_os("CUSTICON_REQUIRE_DISPLAY").is_some() => {
            return Err(error.into());
        }
        Err(error) => {
            assert_eq!(error.to_string(), "no display to read the icon theme");
            return Ok(());
        }
    };
    let icon = |theme: &Path, name: &str| theme.join(format!("scalable/places/{name}.svg"));
    assert_eq!(theme.folder_file()?, icon(&base, "folder"));
    assert_eq!(
        theme.glyph_file("star-symbolic")?,
        icon(&base, "star-symbolic")
    );
    let missing = theme
        .glyph_file("nothing-symbolic")
        .err()
        .map(|e| e.to_string());
    assert_eq!(
        missing.as_deref(),
        Some("nothing-symbolic not found in theme Base")
    );
    assert_eq!(theme.symbolic_names(" STAR", 10), names[..2]);
    assert_eq!(theme.symbolic_names("", 1), ["music-symbolic"]);
    assert!(!theme.symbolic_names("", 500).contains(&"folder".to_owned()));
    assert!(theme.symbolic_names("zzz", 10).is_empty());

    make_theme(root, "Child", "Base", &[])?;
    assert_eq!(cache.get("Child")?.folder_file()?, icon(&base, "folder"));
    let empty = make_theme(root, "Empty", "hicolor", &[])?;
    assert!(cache.get("Empty")?.folder_file().is_err());
    assert!(cache.get("Absent")?.folder_file().is_err());

    fs::write(icon(&empty, "folder"), SVG)?;
    make_theme(root, "Absent", "Base", &[])?;
    cache.clear();
    assert_eq!(cache.get("Empty")?.folder_file()?, icon(&empty, "folder"));
    assert_eq!(cache.get("Absent")?.folder_file()?, icon(&base, "folder"));
    assert_eq!(cache.get("Absent")?.name(), "Absent");

    make_theme(root, "Left", "Right", &[])?;
    make_theme(root, "Right", "Left", &["star-symbolic"])?;
    let circular = cache.get("Left")?;
    assert!(circular.folder_file().is_err());
    assert!(circular.glyph_file("star-symbolic").is_ok());

    fs::write(empty.join("index.theme"), "broken")?;
    cache.clear();
    let _ = cache.get("Empty")?.folder_file();
    fs::remove_dir_all(&empty)?;
    cache.clear();
    assert!(cache.get("Empty")?.folder_file().is_err());
    Ok(())
}
