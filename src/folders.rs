use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use gio::glib;

use crate::error::{CusticonError, Result};

const MAX_LINKS: usize = 40;

fn unusable(reason: impl std::fmt::Display) -> CusticonError {
    CusticonError::Folder(format!("unusable folder path: {reason}"))
}

pub fn expand(folder: &Path) -> PathBuf {
    let expanded = match folder.strip_prefix("~") {
        Ok(rest) => glib::home_dir().join(rest),
        Err(_) => folder.to_path_buf(),
    };
    expanded.components().collect()
}

fn resolve_missing(path: &Path) -> io::Result<PathBuf> {
    let reversed = |path: &Path| -> Vec<OsString> {
        let parts = path.components().rev();
        parts.map(|part| part.as_os_str().to_owned()).collect()
    };
    let mut pending = reversed(path);
    let mut result = PathBuf::from("/");
    let mut links = 0;
    while let Some(part) = pending.pop() {
        match Path::new(&part).components().next() {
            Some(Component::RootDir) => result = PathBuf::from("/"),
            Some(Component::ParentDir) => {
                result.pop();
            }
            Some(Component::Normal(_)) => {
                let candidate = result.join(&part);
                match fs::read_link(&candidate) {
                    Ok(target) => {
                        links += 1;
                        if links > MAX_LINKS {
                            return Err(io::Error::other("too many symbolic links"));
                        }
                        pending.extend(reversed(&target));
                    }
                    Err(_) => result = candidate,
                }
            }
            _ => {}
        }
    }
    Ok(result)
}

pub fn resolve(folder: &Path, keep_link: bool) -> Result<PathBuf> {
    if folder.as_os_str().is_empty() {
        return Err(unusable("it is empty"));
    }
    if folder.as_os_str().as_bytes().contains(&0) {
        return Err(unusable("it contains a null character"));
    }
    let path = std::path::absolute(expand(folder)).map_err(unusable)?;
    if keep_link
        && path.is_symlink()
        && let (Some(parent), Some(name)) = (path.parent(), path.file_name())
    {
        return follow(parent).map(|parent| parent.join(name));
    }
    follow(&path)
}

fn follow(path: &Path) -> Result<PathBuf> {
    fs::canonicalize(path)
        .or_else(|_| resolve_missing(path))
        .map_err(unusable)
}
