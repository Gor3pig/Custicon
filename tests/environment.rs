mod support;

use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::process::Command;

use custicon::environment::{
    Desktop, FileManager, data_home, default_file_manager, grants_home_access, host_data_home,
    host_metadata_variables, launch_variables, launch_variables_in,
};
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
    let access = |value: &str, home: &Path, backend: Backend| -> std::io::Result<bool> {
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
        "filesystems: home;",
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
    fs::write(
        &file,
        "[Icons]\nTheme: x = y\nTheme= Papirus \ntheme=other\n",
    )?;
    assert_eq!(
        configured_theme(&file, "Icons", "Theme").as_deref(),
        Some("Papirus")
    );
    fs::write(&file, "[Icons]\nTheme=\n")?;
    assert_eq!(configured_theme(&file, "Icons", "Theme"), None);
    Ok(())
}

#[test]
fn every_desktop_gets_its_own_method() {
    let manager = |name, backend| Some(FileManager { name, backend });
    let dolphin = manager("Dolphin", Directory);
    let nemo = manager("Nemo", Gvfs);
    let cases = [
        ("GNOME", false, dolphin, Gvfs, Some("Nautilus"), None),
        ("ubuntu:GNOME", false, None, Gvfs, Some("Nautilus"), None),
        ("X-Cinnamon", false, dolphin, Gvfs, Some("Nemo"), None),
        ("MATE", true, dolphin, Gvfs, Some("Caja"), None),
        ("KDE", false, nemo, Directory, Some("Dolphin"), None),
        ("LXQt", false, nemo, Directory, Some("PCManFM-Qt"), None),
        ("XFCE", false, None, Gvfs, Some("Thunar"), Some("Thunar")),
        ("LXDE", false, nemo, Gvfs, Some("Nemo"), None),
        (
            "COSMIC",
            true,
            None,
            Gvfs,
            Some("COSMIC Files"),
            Some("COSMIC Files"),
        ),
        ("XFCE", false, dolphin, Directory, Some("Dolphin"), None),
        ("sway", false, None, Gvfs, None, None),
        ("sway", false, dolphin, Directory, Some("Dolphin"), None),
        ("", true, nemo, Directory, Some("Dolphin"), None),
        ("", false, None, Gvfs, None, None),
    ];
    for (names, has_portal, found, backend, name, unsupported) in cases {
        let desktop = Desktop::with_known(names, has_portal, found);
        assert_eq!(desktop.backend(), backend, "{names}");
        assert_eq!(desktop.file_manager_name(), name, "{names}");
        assert_eq!(desktop.unsupported_file_manager(), unsupported, "{names}");
    }
    assert!(!Desktop::with_known("KDE:GNOME", true, None).is_kde());
}

const PLACES: &str = "CUSTICON_PLACES_WORKER";

#[test]
fn the_data_folders_follow_the_variables() -> TestResult {
    if let Ok(expected) = std::env::var(PLACES) {
        let places = format!("{} {}", data_home().display(), host_data_home().display());
        assert_eq!(places, expected);
        assert_eq!(host_metadata_variables(), None);
        return Ok(());
    }
    for (own, host, expected) in [
        (None, None, "/data /home/.local/share"),
        (Some("/own"), Some("/host"), "/own /host"),
        (None, Some("relative"), "/data /home/.local/share"),
    ] {
        let mut worker = Command::new(std::env::current_exe()?);
        worker
            .args(["--exact", "the_data_folders_follow_the_variables"])
            .env(PLACES, expected)
            .env("HOME", "/home")
            .env("XDG_DATA_HOME", "/data");
        for (name, value) in [("CUSTICON_DATA_HOME", own), ("HOST_XDG_DATA_HOME", host)] {
            match value {
                Some(value) => worker.env(name, value),
                None => worker.env_remove(name),
            };
        }
        let output = worker.output()?;
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{text}");
    }
    Ok(())
}

const TOKEN: &str = "XDG_ACTIVATION_TOKEN";
const IDENTIFIER: &str = "DESKTOP_STARTUP_ID";

type Found = &'static [(&'static str, &'static [u8])];

#[test]
fn the_launch_variables_are_found_in_the_initial_environment() {
    let cases: [(&[u8], Found); 7] = [
        (b"", &[]),
        (b"HOME=/home\0PATH=/bin\0", &[]),
        (
            b"HOME=/home\0DESKTOP_STARTUP_ID=id\0XDG_ACTIVATION_TOKEN=a=b\0",
            &[(TOKEN, b"a=b"), (IDENTIFIER, b"id")],
        ),
        (b"XDG_ACTIVATION_TOKEN=last", &[(TOKEN, b"last")]),
        (b"XDG_ACTIVATION_TOKEN=\0DESKTOP_STARTUP_ID\0", &[]),
        (
            b"XDG_ACTIVATION_TOKEN_OLD=x\0MY_XDG_ACTIVATION_TOKEN=y\0",
            &[],
        ),
        (b"DESKTOP_STARTUP_ID=\xff\0", &[(IDENTIFIER, b"\xff")]),
    ];
    for (environment, expected) in cases {
        let found = launch_variables_in(environment);
        let found: Vec<(&str, &[u8])> = found
            .iter()
            .map(|(name, value)| (*name, value.as_bytes()))
            .collect();
        assert_eq!(found, expected, "{}", environment.escape_ascii());
    }
}

const LAUNCHED: &str = "CUSTICON_LAUNCH_WORKER";

#[test]
fn the_launch_variables_survive_the_toolkit() -> TestResult {
    if std::env::var_os(LAUNCHED).is_some() {
        assert_eq!(gtk::major_version(), 4);
        assert_eq!(std::env::var_os(TOKEN), None);
        let expected = [(TOKEN, "token".into()), (IDENTIFIER, "id".into())];
        assert_eq!(launch_variables(), expected);
        return Ok(());
    }
    let output = Command::new(std::env::current_exe()?)
        .args(["--exact", "the_launch_variables_survive_the_toolkit"])
        .env(LAUNCHED, "1")
        .env(TOKEN, "token")
        .env(IDENTIFIER, "id")
        .output()?;
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{text}");
    Ok(())
}
