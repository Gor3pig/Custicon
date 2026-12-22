use std::collections::{HashMap, HashSet};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, ErrorKind, Read};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::{Value, json};

use crate::atomic::{self, Durability};
use crate::compose::check_glyph;
use crate::error::{CusticonError, Result};
use crate::input::{is_png, os_error_text};
use crate::layout::MAX_FILE_BYTES;
use crate::numfmt::py_split_whitespace;
use crate::textutil::{decompose, is_invisible, normalize_text};

pub const KEY_PREFIX: &str = "mine-";
pub const MAX_SETS: usize = 8;
pub const MAX_FILES: usize = 2000;
pub const MAX_SET_NAME: usize = 40;
pub const MAX_ICON_NAME: usize = 50;

const INDEX_NAME: &str = "index.json";
const META_NAME: &str = "meta.json";
const SVG_SUFFIX: &str = ".svg";
const PREVIOUS_NAME: &str = "previous";
const TEMPORARY_PREFIX: &str = ".tmp-";
const PRIVATE_MODE: u32 = 0o700;
const MAX_ATTEMPTS: u32 = 1000;

static COUNTER: AtomicU32 = AtomicU32::new(0);
static CHANGES: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetInfo {
    pub slug: String,
    pub name: String,
    pub count: usize,
}

impl SetInfo {
    pub fn key(&self) -> String {
        format!("{KEY_PREFIX}{}", self.slug)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportReport {
    pub slug: String,
    pub name: String,
    pub added: usize,
    pub ignored: usize,
    pub replaced: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AddReport {
    pub added: usize,
    pub replaced: usize,
    pub ignored: usize,
}

struct Staging(PathBuf);

impl Staging {
    fn new(root: &Path) -> io::Result<Self> {
        for _ in 0..MAX_ATTEMPTS {
            let number = COUNTER.fetch_add(1, Ordering::Relaxed);
            let name = format!("{TEMPORARY_PREFIX}{}-{number}", std::process::id());
            let path = root.join(name);
            match DirBuilder::new().mode(PRIVATE_MODE).create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(ErrorKind::AlreadyExists.into())
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn failure(action: &str) -> impl Fn(io::Error) -> CusticonError {
    move |error| CusticonError::icon_set(format!("cannot {action}: {}", os_error_text(&error)))
}

fn one_at_a_time() -> MutexGuard<'static, ()> {
    CHANGES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn unknown_set() -> CusticonError {
    CusticonError::icon_set("unknown set")
}

pub fn slugify(text: &str, limit: usize) -> String {
    let ascii: String = decompose(text)
        .chars()
        .filter(char::is_ascii)
        .map(|character| character.to_ascii_lowercase())
        .collect();
    let parts: Vec<&str> = ascii
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect();
    let slug: String = parts.join("-").chars().take(limit).collect();
    slug.trim_end_matches('-').to_owned()
}

fn is_slug(text: &str) -> bool {
    (1..=MAX_SET_NAME).contains(&text.len())
        && !text.starts_with('-')
        && text
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

pub fn clean_name(name: &str) -> Result<String> {
    let cleaned = py_split_whitespace(name).collect::<Vec<_>>().join(" ");
    let length = cleaned.chars().count();
    if !(1..=MAX_SET_NAME).contains(&length) || cleaned.chars().any(is_invisible) {
        return Err(CusticonError::icon_set(format!(
            "the name of the set must have 1 to {MAX_SET_NAME} characters"
        )));
    }
    if slugify(&cleaned, MAX_SET_NAME).is_empty() {
        return Err(CusticonError::icon_set(
            "the name of the set needs at least one letter or digit",
        ));
    }
    Ok(cleaned)
}

fn read_document(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn read_name(directory: &Path) -> Option<String> {
    let document = read_document(&directory.join(META_NAME))?;
    clean_name(document.get("name")?.as_str()?).ok()
}

fn read_revision(directory: &Path) -> i64 {
    read_document(&directory.join(INDEX_NAME))
        .and_then(|document| document.get("revision")?.as_i64())
        .filter(|revision| *revision > 0)
        .unwrap_or(0)
}

pub fn is_set_icon(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|info| info.is_file())
}

fn is_real_directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|info| info.is_dir())
}

fn icons_in(directory: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for item in fs::read_dir(directory)? {
        let item = item?;
        let name = item.file_name();
        if let Some(short) = name.to_str().and_then(|name| name.strip_suffix(SVG_SUFFIX))
            && is_set_icon(&item.path())
        {
            names.push(short.to_owned());
        }
    }
    names.sort_unstable();
    Ok(names)
}

pub fn list_sets(root: &Path) -> Vec<SetInfo> {
    let mut slugs: Vec<String> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|item| item.file_name().into_string().ok())
        .filter(|name| is_slug(name) && is_real_directory(&root.join(name)))
        .collect();
    slugs.sort_unstable();
    let mut found: Vec<SetInfo> = slugs
        .into_iter()
        .filter_map(|slug| {
            let directory = root.join(&slug);
            Some(SetInfo {
                count: icons_in(&directory).ok()?.len(),
                name: read_name(&directory).unwrap_or_else(|| slug.clone()),
                slug,
            })
        })
        .collect();
    found.sort_by_cached_key(|info| normalize_text(&info.name));
    found
}

fn read_regular_file(path: &Path) -> Option<Vec<u8>> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut data = Vec::new();
    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut data).ok()?;
    (data.len() as u64 <= MAX_FILE_BYTES).then_some(data)
}

fn usable_icon(path: &Path) -> Option<Vec<u8>> {
    read_regular_file(path).filter(|data| !is_png(data) && check_glyph(data).is_ok())
}

fn svg_stem(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let position = name.len().checked_sub(SVG_SUFFIX.len())?;
    let suffix = name.get(position..)?;
    suffix
        .eq_ignore_ascii_case(SVG_SUFFIX)
        .then(|| name.get(..position).unwrap_or_default().to_owned())
}

fn icon_slug(path: &Path) -> Option<String> {
    Some(slugify(&svg_stem(path)?, MAX_ICON_NAME)).filter(|slug| !slug.is_empty())
}

fn set_directory(root: &Path, slug: &str) -> Result<PathBuf> {
    let directory = root.join(slug);
    if !is_slug(slug) || !is_real_directory(&directory) {
        return Err(unknown_set());
    }
    Ok(directory)
}

pub fn icon_names(root: &Path, slug: &str) -> Result<Vec<String>> {
    icons_in(&set_directory(root, slug)?).map_err(failure("read the set"))
}

fn index_document(revision: i64) -> Vec<u8> {
    json!({"revision": revision, "icons": {}})
        .to_string()
        .into_bytes()
}

pub fn add_icons(root: &Path, slug: &str, files: &[PathBuf]) -> Result<AddReport> {
    let _guard = one_at_a_time();
    let directory = set_directory(root, slug)?;
    let existing: HashSet<String> = icon_names(root, slug)?.into_iter().collect();
    let mut report = AddReport::default();
    let mut staged: HashMap<String, Vec<u8>> = HashMap::new();
    let mut order = Vec::new();
    let mut count = existing.len();
    for path in files {
        let icon = icon_slug(path).filter(|icon| {
            !staged.contains_key(icon) && (existing.contains(icon) || count < MAX_FILES)
        });
        let usable = icon.and_then(|icon| Some((icon, usable_icon(path)?)));
        let Some((icon, data)) = usable else {
            report.ignored += 1;
            continue;
        };
        count += usize::from(!existing.contains(&icon));
        order.push(icon.clone());
        staged.insert(icon, data);
    }
    let mut store = || -> io::Result<()> {
        for icon in &order {
            let data = staged.get(icon).map(Vec::as_slice).unwrap_or_default();
            let target = directory.join(format!("{icon}{SVG_SUFFIX}"));
            let replaces = existing.contains(icon);
            if replaces && fs::read(&target)? == data {
                report.ignored += 1;
                continue;
            }
            atomic::write(&target, data, Durability::Relaxed)?;
            if replaces {
                report.replaced += 1;
            } else {
                report.added += 1;
            }
        }
        if report.replaced > 0 {
            let document = index_document(read_revision(&directory) + 1);
            atomic::write(&directory.join(INDEX_NAME), &document, Durability::Relaxed)?;
        }
        Ok(())
    };
    store().map_err(failure("store the icons"))?;
    Ok(report)
}

pub fn remove_icon(root: &Path, slug: &str, icon: &str) -> Result<()> {
    let _guard = one_at_a_time();
    let names = icon_names(root, slug)?;
    if !names.iter().any(|name| name == icon) {
        return Err(CusticonError::icon_set("unknown icon"));
    }
    if names.len() == 1 {
        return Err(CusticonError::icon_set(
            "a set keeps at least one icon: remove the set instead",
        ));
    }
    let file = root.join(slug).join(format!("{icon}{SVG_SUFFIX}"));
    fs::remove_file(file).map_err(failure("remove the icon"))
}

pub fn import_set(root: &Path, source: &Path, name: &str) -> Result<ImportReport> {
    let _guard = one_at_a_time();
    let name = clean_name(name)?;
    let slug = slugify(&name, MAX_SET_NAME);
    if !source.is_dir() {
        return Err(CusticonError::icon_set(
            "choose a folder that contains SVG files",
        ));
    }
    let others = list_sets(root)
        .iter()
        .filter(|info| info.slug != slug)
        .count();
    if others >= MAX_SETS {
        return Err(CusticonError::icon_set(format!(
            "at most {MAX_SETS} sets can be kept: remove one first"
        )));
    }
    let mut candidates = fs::read_dir(source)
        .and_then(|items| {
            items
                .map(|item| Ok(item?.path()))
                .collect::<io::Result<Vec<_>>>()
        })
        .map_err(failure("read the folder"))?;
    candidates.retain(|path| svg_stem(path).is_some());
    candidates.sort_unstable();
    let last = root.join(&slug);
    let mut report = ImportReport {
        slug,
        name,
        added: 0,
        ignored: candidates.len().saturating_sub(MAX_FILES),
        replaced: last.is_dir(),
    };
    let staging = fs::create_dir_all(root)
        .and_then(|()| Staging::new(root))
        .map_err(failure("prepare the set"))?;
    let mut seen = HashSet::new();
    for path in candidates.iter().take(MAX_FILES) {
        let icon = icon_slug(path).filter(|icon| !seen.contains(icon));
        let Some((icon, data)) = icon.and_then(|icon| Some((icon, usable_icon(path)?))) else {
            report.ignored += 1;
            continue;
        };
        fs::write(staging.0.join(format!("{icon}{SVG_SUFFIX}")), data)
            .map_err(failure("store the set"))?;
        seen.insert(icon);
        report.added += 1;
    }
    if report.added == 0 {
        return Err(CusticonError::icon_set(
            "no usable SVG file was found in this folder",
        ));
    }
    let index = index_document(read_revision(&last) + 1);
    let meta = json!({"name": report.name}).to_string();
    fs::write(staging.0.join(INDEX_NAME), index)
        .and_then(|()| fs::write(staging.0.join(META_NAME), meta))
        .and_then(|()| swap(root, &last, &staging.0))
        .map_err(failure("store the set"))?;
    Ok(report)
}

fn swap(root: &Path, last: &Path, staging: &Path) -> io::Result<()> {
    if !last.is_dir() {
        return fs::rename(staging, last);
    }
    let previous = Staging::new(root)?;
    let kept = previous.0.join(PREVIOUS_NAME);
    fs::rename(last, &kept)?;
    fs::rename(staging, last).inspect_err(|_| {
        let _ = fs::rename(&kept, last);
    })
}

pub fn recover(root: &Path) -> bool {
    let _guard = one_at_a_time();
    let mut is_recovered = false;
    for item in fs::read_dir(root).into_iter().flatten().flatten() {
        let path = item.path();
        let is_ours = item
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with(TEMPORARY_PREFIX));
        if !is_ours || !is_real_directory(&path) || !atomic::is_abandoned(&path) {
            continue;
        }
        let kept = path.join(PREVIOUS_NAME);
        if is_real_directory(&kept) {
            let Some(name) = read_name(&kept) else {
                continue;
            };
            let last = root.join(slugify(&name, MAX_SET_NAME));
            if !last.exists() {
                if fs::rename(&kept, &last).is_err() {
                    continue;
                }
                is_recovered = true;
            }
        }
        let _ = fs::remove_dir_all(&path);
    }
    is_recovered
}

pub fn remove_set(root: &Path, slug: &str) -> Result<()> {
    let _guard = one_at_a_time();
    let directory = set_directory(root, slug)?;
    fs::remove_dir_all(directory).map_err(failure("remove the set"))
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn only_regular_files_within_the_limit_are_read() -> io::Result<()> {
        assert_eq!(read_regular_file(Path::new("/dev/null")), None);
        assert_eq!(read_regular_file(Path::new("/")), None);
        let staging = Staging::new(&std::env::temp_dir())?;
        let path = staging.0.join("limit.svg");
        let mut file = fs::File::create(&path)?;
        file.set_len(MAX_FILE_BYTES)?;
        let read = read_regular_file(&path).map(|data| data.len() as u64);
        assert_eq!(read, Some(MAX_FILE_BYTES));
        file.set_len(MAX_FILE_BYTES + 1)?;
        file.flush()?;
        assert_eq!(read_regular_file(&path), None);
        Ok(())
    }
}
