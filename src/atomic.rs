use std::ffi::OsString;
use std::fs::{self, File, OpenOptions, Permissions, TryLockError};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

pub const TEMPORARY_SUFFIX: &str = ".tmp";

const ABANDONED_AFTER: Duration = Duration::from_secs(60);
const MAX_NAME_ATTEMPTS: u32 = 1000;
const LOCK_RETRY_DELAY: Duration = Duration::from_millis(1);
const NO_LOCKS_AVAILABLE: i32 = 37;
const DEFAULT_MODE: u32 = 0o666;
const PRIVATE_MODE: u32 = 0o600;

static COUNTER: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Durability {
    Flushed,
    Relaxed,
}

fn create_temporary(target: &Path, mode: u32) -> io::Result<(PathBuf, File)> {
    let name = target
        .file_name()
        .ok_or_else(|| io::Error::from(ErrorKind::InvalidInput))?;
    for _ in 0..MAX_NAME_ATTEMPTS {
        let number = COUNTER.fetch_add(1, Ordering::Relaxed);
        let mut unique = OsString::from(name);
        unique.push(format!(
            ".{}-{number}{TEMPORARY_SUFFIX}",
            std::process::id()
        ));
        let path = target.with_file_name(unique);
        let mut options = OpenOptions::new();
        match options.write(true).create_new(true).mode(mode).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

pub fn is_abandoned(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .and_then(|info| info.modified())
        .is_ok_and(|time| time.elapsed().is_ok_and(|age| age >= ABANDONED_AFTER))
}

fn is_temporary_of(name: &str, target: &str) -> bool {
    let middle = name
        .strip_prefix(target)
        .and_then(|rest| rest.strip_prefix('.'))
        .and_then(|rest| rest.strip_suffix(TEMPORARY_SUFFIX));
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    middle
        .and_then(|middle| middle.split_once('-'))
        .is_some_and(|(process, number)| is_number(process) && is_number(number))
}

pub fn remove_abandoned_copies(target: &Path) {
    let (Some(folder), Some(name)) = (target.parent(), target.file_name()) else {
        return;
    };
    let Some(name) = name.to_str() else {
        return;
    };
    for item in fs::read_dir(folder).into_iter().flatten().flatten() {
        let is_copy = item
            .file_name()
            .to_str()
            .is_some_and(|found| is_temporary_of(found, name));
        if is_copy && is_abandoned(&item.path()) {
            let _ = fs::remove_file(item.path());
        }
    }
}

pub fn replace_document(path: &Path, data: &[u8]) -> io::Result<()> {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let mode = match fs::metadata(&target) {
        Ok(info) if !info.is_file() => return fs::write(&target, data),
        Ok(info) => {
            OpenOptions::new().write(true).open(&target)?;
            Some(info.permissions().mode())
        }
        Err(_) => None,
    };
    match replace(&target, data, Durability::Flushed, mode) {
        Err(error) if error.kind() == ErrorKind::PermissionDenied => fs::write(&target, data),
        result => result,
    }
}

pub fn write(target: &Path, data: &[u8], durability: Durability) -> io::Result<()> {
    replace(target, data, durability, None)
}

pub fn write_with_mode(target: &Path, data: &[u8], mode: u32) -> io::Result<()> {
    replace(target, data, Durability::Flushed, Some(mode))
}

fn replace(
    target: &Path,
    data: &[u8],
    durability: Durability,
    mode: Option<u32>,
) -> io::Result<()> {
    let first_mode = mode.map_or(DEFAULT_MODE, |_| PRIVATE_MODE);
    let (temporary, mut file) = create_temporary(target, first_mode)?;
    let result = file
        .write_all(data)
        .and_then(|()| match mode {
            Some(mode) => file.set_permissions(Permissions::from_mode(mode)),
            None => Ok(()),
        })
        .and_then(|()| match durability {
            Durability::Flushed => file.sync_all(),
            Durability::Relaxed => Ok(()),
        })
        .and_then(|()| fs::rename(&temporary, target));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[derive(Debug)]
pub struct FileLock {
    _file: Option<File>,
}

impl FileLock {
    pub fn acquire(path: &Path, patience: Duration) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        let started = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Self { _file: Some(file) }),
                Err(TryLockError::WouldBlock) if started.elapsed() >= patience => {
                    return Err(ErrorKind::TimedOut.into());
                }
                Err(TryLockError::WouldBlock) => thread::sleep(LOCK_RETRY_DELAY),
                Err(TryLockError::Error(error)) if error.kind() == ErrorKind::Interrupted => {}
                Err(TryLockError::Error(error)) if locks_are_unsupported(&error) => {
                    return Ok(Self { _file: None });
                }
                Err(TryLockError::Error(error)) => return Err(error),
            }
        }
    }
}

fn locks_are_unsupported(error: &io::Error) -> bool {
    error.kind() == ErrorKind::Unsupported || error.raw_os_error() == Some(NO_LOCKS_AVAILABLE)
}
