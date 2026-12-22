mod support;

use std::fs;

use custicon::environment::{default_file_manager, grants_home_access};
use custicon::registry::Backend::{self, Directory, Gvfs};
use custicon::themes::configured_theme;
use support::{Scratch, TestResult};

#[test]
fn the_permissions_of_the_sandbox_are_understood() -> TestResult {
    let scratch = Scratch::new("access")?;
    let bare = scratch.path().join("bare");
    let real = scratch.path().join("real");
    fs::create_dir_all(bare.join(".var"))?;
    fs::create_dir_all(bare.join("Documents"))?;
    fs::create_dir_all(real.join(".config"))?;
    let info = scratch.path().join("flatpak-info");
    let access = |value: &str, home: &std::path::Path, backend: Backend| -> std::io::Result<bool> {
        fs::write(
            &info,
            format!("[Application]\nname=x\n\n[Context]\n{value}\n"),
        )?;
        Ok(grants_home_access(&info, home, backend))
    };
    let own_path = format!("filesystems={}/;", bare.display());
    let roundabout = format!("filesystems={}/Documents/..;", bare.display());
    for value in [
        &roundabout,
        "filesystems=home;",
        "filesystems=host;",
        "filesystems=xdg-download;~:rw;",
        &own_path,
    ] {
        assert!(
            access(value, &bare, Gvfs)? && access(value, &bare, Directory)?,
            "{value}"
        );
    }
    let inside = format!("filesystems={}/Documents;", bare.display());
    for value in [
        "",
        "filesystems=",
        "filesystems=!home;/srv;host-os;",
        &inside,
    ] {
        assert!(
            !access(value, &bare, Gvfs)? && !access(value, &bare, Directory)?,
            "{value}"
        );
        assert!(
            access(value, &real, Gvfs)? && access(value, &real, Directory)?,
            "{value}"
        );
    }
    for value in ["filesystems=home:ro;", "filesystems=!home;~:ro;"] {
        assert!(
            access(value, &bare, Gvfs)? && !access(value, &real, Directory)?,
            "{value}"
        );
    }
    assert!(!access(
        "filesystems=x;",
        &scratch.path().join("missing"),
        Gvfs
    )?);
    fs::write(&info, b"\xff\xfe[Context\n")?;
    assert!(grants_home_access(&info, &bare, Directory));
    assert!(grants_home_access(
        &scratch.path().join("none"),
        &bare,
        Directory
    ));
    Ok(())
}

#[test]
fn the_default_file_manager_comes_from_the_first_usable_list() -> TestResult {
    let scratch = Scratch::new("mime")?;
    let home = scratch.path();
    assert_eq!(default_file_manager(home), None);
    let second = home.join(".local/share/applications");
    fs::create_dir_all(&second)?;
    fs::create_dir_all(home.join(".config"))?;
    let list = |value: &str| format!("[Default Applications]\ninode/directory={value}\n");
    fs::write(second.join("mimeapps.list"), list("nemo.desktop"))?;
    let name = || default_file_manager(home).map(|found| (found.name, found.backend));
    assert_eq!(name(), Some(("Nemo", Gvfs)));
    let first = home.join(".config/mimeapps.list");
    for unusable in ["broken", "[Default Applications]\n", &list(" ; ")] {
        fs::write(&first, unusable)?;
        assert_eq!(name(), Some(("Nemo", Gvfs)), "{unusable}");
    }
    fs::write(&first, list(";Org.KDE.dolphin.desktop;nemo.desktop"))?;
    assert_eq!(name(), Some(("Dolphin", Directory)));
    fs::write(&first, list("other.desktop"))?;
    assert_eq!(name(), None);
    Ok(())
}

#[test]
fn the_theme_of_a_configuration_file_is_read() -> TestResult {
    let scratch = Scratch::new("kdeglobals")?;
    let file = scratch.path().join("kdeglobals");
    assert_eq!(configured_theme(&file, "Icons", "Theme"), None);
    fs::write(&file, "[Icons]\nTheme= Papirus \ntheme=other\n")?;
    assert_eq!(
        configured_theme(&file, "Icons", "Theme").as_deref(),
        Some("Papirus")
    );
    fs::write(&file, "[Icons]\nTheme=\n")?;
    assert_eq!(configured_theme(&file, "Icons", "Theme"), None);
    Ok(())
}
