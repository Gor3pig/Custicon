mod support;

use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};

use custicon::atomic::replace_document;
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
    let direct = replace_document(&file, b"third");
    let absent = replace_document(&folder.join("new.json"), b"new");
    fs::set_permissions(&folder, Permissions::from_mode(0o700))?;
    direct?;
    assert!(absent.is_err());
    assert_eq!(fs::read(&file)?, b"third");
    fs::set_permissions(&file, Permissions::from_mode(0o400))?;
    assert!(replace_document(&file, b"fourth").is_err());
    assert_eq!(fs::read(&file)?, b"third");
    assert_eq!(fs::read_dir(&folder)?.count(), 1);
    Ok(())
}
