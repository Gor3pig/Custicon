mod support;

use std::fs::{self, File, Permissions};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use custicon::dotdirectory::{FILE_NAME, MAX_BYTES, Written, read_icon, write_icon};
use custicon::error::Result;
use custicon::metadata::{read_custom_icon, write_custom_icon};
use custicon::uri::file_uri;
use support::{Scratch, TestResult};

const DOLPHIN: &str = "[Dolphin]\nTimestamp=2026,11,15\nViewMode=1\n";
const REPLACED: Written = Written {
    created_file: false,
    removed_file: false,
};

fn message<T>(result: Result<T>) -> String {
    result
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default()
}

fn names(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    fs::read_dir(folder)?
        .map(|item| item.map(|item| PathBuf::from(item.file_name())))
        .collect()
}

fn mode(path: &Path) -> std::io::Result<u32> {
    Ok(fs::metadata(path)?.permissions().mode() & 0o7777)
}

#[test]
fn a_created_file_is_shared_then_removed_without_a_trace() -> TestResult {
    let scratch = Scratch::new("created")?;
    let folder = scratch.path();
    let uri = file_uri(&folder.join("mon icône 1.svg"));
    assert_eq!(read_icon(folder)?, None);
    let created = write_icon(folder, Some(&uri), false)?;
    assert!(created.created_file && !created.removed_file);
    assert_eq!(names(folder)?, [Path::new(FILE_NAME)]);
    assert_eq!(mode(&folder.join(FILE_NAME))?, 0o644);
    let text = fs::read_to_string(folder.join(FILE_NAME))?;
    assert_eq!(
        text,
        format!(
            "[Desktop Entry]\nIcon={}/mon icône 1.svg\n",
            folder.display()
        )
    );
    assert_eq!(read_icon(folder)?, Some(uri.clone()));
    let inode = fs::metadata(folder.join(FILE_NAME))?.ino();
    assert_eq!(write_icon(folder, Some(&uri), false)?, REPLACED);
    assert_eq!(fs::metadata(folder.join(FILE_NAME))?.ino(), inode);
    assert!(write_icon(folder, None, true)?.removed_file);
    assert!(names(folder)?.is_empty());
    assert_eq!(write_icon(folder, None, true)?, REPLACED);
    Ok(())
}

#[test]
fn the_settings_and_permissions_of_the_file_manager_are_kept() -> TestResult {
    let scratch = Scratch::new("kept")?;
    let folder = scratch.path();
    let file = folder.join(FILE_NAME);
    let original = [DOLPHIN.as_bytes(), b"X=\xe9\xff\n"].concat();
    fs::write(&file, &original)?;
    fs::set_permissions(&file, Permissions::from_mode(0o600))?;
    assert_eq!(write_icon(folder, Some("folder-red"), false)?, REPLACED);
    assert!(fs::read(&file)?.starts_with(&original));
    assert_eq!(read_icon(folder)?.as_deref(), Some("folder-red"));
    assert_eq!(mode(&file)?, 0o600);
    assert_eq!(write_icon(folder, None, true)?, REPLACED);
    assert_eq!(fs::read(&file)?, original);
    fs::write(&file, "[Desktop Entry]\nIcon=a\n")?;
    assert_eq!(write_icon(folder, None, false)?, REPLACED);
    assert_eq!(fs::read(&file)?, b"");
    Ok(())
}

#[test]
fn a_path_that_is_not_utf8_is_stored_byte_for_byte() -> TestResult {
    let scratch = Scratch::new("bytes")?;
    let name = Path::new(std::ffi::OsStr::from_bytes(b"/ic\xf4ne.svg"));
    let uri = file_uri(name);
    write_icon(scratch.path(), Some(&uri), false)?;
    let text = fs::read(scratch.path().join(FILE_NAME))?;
    assert_eq!(text, b"[Desktop Entry]\nIcon=/ic\xf4ne.svg\n");
    assert_eq!(read_icon(scratch.path())?, Some(uri));
    fs::write(
        scratch.path().join(FILE_NAME),
        b"[Desktop Entry]\nIcon=\xf4\n",
    )?;
    assert!(message(read_icon(scratch.path())).ends_with("is not UTF-8"));
    Ok(())
}

#[test]
fn unusual_files_are_refused_and_left_alone() -> TestResult {
    let scratch = Scratch::new("unusual")?;
    let folder = scratch.path();
    let file = folder.join(FILE_NAME);
    fs::create_dir(&file)?;
    assert_eq!(
        message(read_icon(folder)),
        ".directory is not a regular file"
    );
    fs::remove_dir(&file)?;
    let target = folder.join("target");
    fs::write(&target, DOLPHIN)?;
    symlink(&target, &file)?;
    assert!(write_icon(folder, Some("x"), false).is_err());
    assert_eq!(fs::read_to_string(&target)?, DOLPHIN);
    fs::remove_file(&file)?;
    File::create(&file)?.set_len(MAX_BYTES + 1)?;
    assert!(message(write_icon(folder, Some("x"), false)).contains("too large"));
    File::create(&file)?.set_len(MAX_BYTES)?;
    assert_eq!(read_icon(folder)?, None);
    let missing = message(write_icon(&folder.join("missing"), Some("x"), false));
    assert!(missing.starts_with("cannot write .directory: ") && !missing.contains("os error"));
    assert!(!folder.join("missing").exists());
    Ok(())
}

#[test]
fn a_read_only_folder_gives_an_error_and_keeps_its_content() -> TestResult {
    let scratch = Scratch::new("locked")?;
    let folder = scratch.path();
    fs::write(folder.join(FILE_NAME), "[Desktop Entry]\nIcon=a\n")?;
    fs::set_permissions(folder, Permissions::from_mode(0o500))?;
    let is_root = File::create(folder.join("probe")).is_ok();
    let written = message(write_icon(folder, Some("x"), false));
    let removed = message(write_icon(folder, None, true));
    fs::set_permissions(folder, Permissions::from_mode(0o700))?;
    if !is_root {
        assert!(
            written.starts_with("cannot write .directory: "),
            "{written}"
        );
        assert!(
            removed.starts_with("cannot remove .directory: "),
            "{removed}"
        );
        assert_eq!(read_icon(folder)?.as_deref(), Some("a"));
        assert_eq!(names(folder)?.len(), 1);
    }
    Ok(())
}

#[test]
fn gvfs_metadata_is_written_replaced_and_removed() -> TestResult {
    let base = gio::glib::user_cache_dir().join("custicon-tests");
    let folder = base.join(format!("rust é-{}", std::process::id()));
    fs::create_dir_all(&folder)?;
    let uri = "file:///custicon-test/icon.svg";
    let outcome = write_custom_icon(&folder, Some(uri));
    let checks = || -> TestResult {
        assert_eq!(read_custom_icon(&folder)?.as_deref(), Some(uri));
        write_custom_icon(&folder, Some("file:///other.svg"))?;
        assert_eq!(
            read_custom_icon(&folder)?.as_deref(),
            Some("file:///other.svg")
        );
        write_custom_icon(&folder, None)?;
        assert_eq!(read_custom_icon(&folder)?, None);
        write_custom_icon(&folder, None)?;
        assert!(names(&folder)?.is_empty());
        Ok(())
    };
    let result = match outcome {
        Ok(()) => checks(),
        Err(error) if std::env::var_os("CUSTICON_REQUIRE_METADATA").is_some() => Err(error.into()),
        Err(_) => Ok(()),
    };
    let missing = folder.join("missing");
    assert!(read_custom_icon(&missing).is_err());
    assert!(write_custom_icon(&missing, Some(uri)).is_err());
    let unset = message(write_custom_icon(&missing, None));
    assert!(!unset.is_empty());
    assert_ne!(unset, message(read_custom_icon(&missing)));
    fs::remove_dir_all(&folder)?;
    let _ = fs::remove_dir(&base);
    result
}
