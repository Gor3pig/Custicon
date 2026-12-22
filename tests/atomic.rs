mod support;

use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::time::{Duration, SystemTime};

use custicon::atomic::replace_document;
use custicon::dotdirectory::write_icon;
use support::{Scratch, TestResult};

#[test]
fn a_document_is_replaced_as_a_whole() -> TestResult {
    let scratch = Scratch::new("document")?;
    let folder = scratch.path().join("folder");
    fs::create_dir(&folder)?;
    let file = folder.join("backup.json");
    replace_document(&file, b"first")?;
    fs::set_permissions(&file, Permissions::from_mode(0o640))?;
    let reader = fs::File::open(&file)?;
    let link = scratch.path().join("link.json");
    symlink(&file, &link)?;
    replace_document(&link, b"second")?;
    assert_eq!(std::io::read_to_string(reader)?, "first");
    assert_eq!(fs::read(&file)?, b"second");
    assert!(fs::symlink_metadata(&link)?.is_symlink());
    assert_eq!(fs::metadata(&file)?.permissions().mode() & 0o777, 0o640);
    fs::set_permissions(&folder, Permissions::from_mode(0o500))?;
    let is_root = fs::File::create(folder.join("probe")).is_ok();
    let direct = replace_document(&file, b"third");
    let absent = replace_document(&folder.join("new.json"), b"new");
    fs::set_permissions(&folder, Permissions::from_mode(0o700))?;
    direct?;
    assert_eq!(fs::read(&file)?, b"third");
    if is_root {
        return Ok(());
    }
    assert!(absent.is_err());
    fs::set_permissions(&file, Permissions::from_mode(0o400))?;
    assert!(replace_document(&file, b"fourth").is_err());
    assert_eq!(fs::read(&file)?, b"third");
    assert_eq!(fs::read_dir(&folder)?.count(), 1);
    Ok(())
}

#[test]
fn only_abandoned_copies_of_the_file_are_removed() -> TestResult {
    let scratch = Scratch::new("copies")?;
    let folder = scratch.path();
    let old = SystemTime::now() - Duration::from_secs(120);
    let kept = [
        ".directory",
        ".directory.tmp",
        ".directory.a-1.tmp",
        ".directory.1-.tmp",
        ".directory.12.tmp",
        "other.1-2.tmp",
        "x.directory.1-2.tmp",
    ];
    for name in kept.iter().chain(&[".directory.123-4.tmp"]) {
        fs::File::create(folder.join(name))?.set_modified(old)?;
    }
    fs::write(folder.join(".directory.123-5.tmp"), "in use")?;
    write_icon(folder, Some("file:///a.svg"), false)?;
    assert!(!folder.join(".directory.123-4.tmp").exists());
    assert!(folder.join(".directory.123-5.tmp").exists());
    for name in kept {
        assert!(folder.join(name).exists(), "{name}");
    }
    Ok(())
}
