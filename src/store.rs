use std::cell::{RefCell, RefMut};
use std::collections::HashSet;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gio::glib::{Checksum, ChecksumType};

use crate::atomic::{self, Durability, FileLock, TEMPORARY_SUFFIX};
use crate::error::{CusticonError, Result};
use crate::input::os_error_text;
use crate::registry::{self, DIGEST_LENGTH, Entries, Entry, is_digest};
use crate::uri::file_uri;

const REGISTRY_NAME: &str = "registry.json";
const BACKUP_NAME: &str = "registry.json.bak";
const LOCK_NAME: &str = "registry.lock";
const ICONS_DIR: &str = "icons";
const GLYPHS_DIR: &str = "glyphs";
const SETS_DIR: &str = "sets";
const LOCK_PATIENCE: Duration = Duration::from_secs(15);
const ABANDONED_AFTER: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlyphFormat {
    Svg,
    Png,
}

impl GlyphFormat {
    fn suffix(self) -> &'static str {
        match self {
            Self::Svg => ".svg",
            Self::Png => ".png",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

#[derive(Debug)]
pub struct Transaction<'a> {
    store: &'a Store,
    loaded: RefCell<Option<Loaded>>,
    _lock: FileLock,
}

#[derive(Debug, Default)]
struct Loaded {
    entries: Entries,
    healthy: Option<Vec<u8>>,
}

fn digest_of(data: &[u8]) -> Result<String> {
    let mut checksum = Checksum::new(ChecksumType::Sha256)
        .ok_or_else(|| CusticonError::store("SHA-256 is not available"))?;
    checksum.update(data);
    let text = checksum
        .string()
        .ok_or_else(|| CusticonError::store("SHA-256 is not available"))?;
    Ok(text.chars().take(DIGEST_LENGTH).collect())
}

fn read_existing(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(data) => Ok(Some(data)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn is_glyph_name(name: &str) -> bool {
    [".svg", ".png"]
        .iter()
        .any(|suffix| name.strip_suffix(suffix).is_some_and(is_digest))
}

fn file_names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|item| item.file_name().into_string().ok())
        .collect();
    names.sort_unstable();
    names
}

fn is_abandoned(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|info| info.modified())
        .is_ok_and(|time| time.elapsed().is_ok_and(|age| age >= ABANDONED_AFTER))
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            root: std::path::absolute(&root).unwrap_or(root),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn registry_path(&self) -> PathBuf {
        self.root.join(REGISTRY_NAME)
    }

    pub fn icons_dir(&self) -> PathBuf {
        self.root.join(ICONS_DIR)
    }

    pub fn glyphs_dir(&self) -> PathBuf {
        self.root.join(GLYPHS_DIR)
    }

    pub fn sets_dir(&self) -> PathBuf {
        self.root.join(SETS_DIR)
    }

    pub fn icon_path(&self, digest: &str) -> PathBuf {
        self.icons_dir().join(format!("{digest}.svg"))
    }

    pub fn icon_uri(&self, digest: &str) -> String {
        file_uri(&self.icon_path(digest))
    }

    pub fn owns_uri(&self, uri: &str) -> bool {
        uri.strip_prefix(&file_uri(&self.icons_dir()))
            .and_then(|rest| rest.strip_prefix('/'))
            .and_then(|name| name.strip_suffix(".svg"))
            .is_some_and(is_digest)
    }

    pub fn glyph_path(&self, name: &str) -> Option<PathBuf> {
        is_glyph_name(name).then(|| self.glyphs_dir().join(name))
    }

    pub fn all(&self) -> Result<Entries> {
        self.load().map(|loaded| loaded.entries)
    }

    pub fn get(&self, folder: &str) -> Result<Option<Entry>> {
        self.all().map(|mut entries| entries.remove(folder))
    }

    pub fn begin(&self) -> Result<Transaction<'_>> {
        let lock =
            FileLock::acquire(&self.root.join(LOCK_NAME), LOCK_PATIENCE).map_err(|error| {
                if error.kind() == ErrorKind::TimedOut {
                    CusticonError::store("the registry is in use by another window")
                } else {
                    CusticonError::store(format!(
                        "cannot lock the registry: {}",
                        os_error_text(&error)
                    ))
                }
            })?;
        Ok(Transaction {
            store: self,
            loaded: RefCell::default(),
            _lock: lock,
        })
    }

    pub(crate) fn write_file(&self, target: &Path, data: &[u8]) -> Result<()> {
        let written = target
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| atomic::write(target, data, Durability::Flushed));
        written.map_err(|error| {
            let name = target.file_name().unwrap_or_default().to_string_lossy();
            CusticonError::store(format!("cannot write {name}: {}", os_error_text(&error)))
        })
    }

    fn load(&self) -> Result<Loaded> {
        let mut problems = Vec::new();
        for name in [REGISTRY_NAME, BACKUP_NAME] {
            let from_backup = name == BACKUP_NAME;
            let outcome = match read_existing(&self.root.join(name)) {
                Ok(None) => continue,
                Ok(Some(data)) => registry::parse(&data)
                    .map(|entries| (entries, data))
                    .map_err(|error| error.to_string()),
                Err(error) => Err(os_error_text(&error)),
            };
            match outcome {
                Ok((entries, data)) => {
                    return Ok(Loaded {
                        entries,
                        healthy: (!from_backup).then_some(data),
                    });
                }
                Err(problem) => problems.push(format!("{name}: {problem}")),
            }
        }
        if problems.is_empty() {
            return Ok(Loaded::default());
        }
        Err(CusticonError::store(format!(
            "unreadable registry: {}",
            problems.join("; ")
        )))
    }
}

impl Transaction<'_> {
    fn loaded(&self) -> Result<RefMut<'_, Loaded>> {
        let mut loaded = self.loaded.borrow_mut();
        if loaded.is_none() {
            *loaded = Some(self.store.load()?);
        }
        RefMut::filter_map(loaded, Option::as_mut)
            .map_err(|_| CusticonError::store("the registry was not loaded"))
    }

    pub fn get(&self, folder: &str) -> Result<Option<Entry>> {
        Ok(self.loaded()?.entries.get(folder).cloned())
    }

    pub fn save_icon(&self, svg: &str) -> Result<String> {
        let digest = digest_of(svg.as_bytes())?;
        self.save_content(&self.store.icon_path(&digest), svg.as_bytes())?;
        Ok(digest)
    }

    pub fn save_glyph(&self, data: &[u8], format: GlyphFormat) -> Result<String> {
        let name = digest_of(data)? + format.suffix();
        self.save_content(&self.store.glyphs_dir().join(&name), data)?;
        Ok(name)
    }

    fn save_content(&self, target: &Path, data: &[u8]) -> Result<()> {
        if fs::read(target).is_ok_and(|present| present == data) {
            return Ok(());
        }
        self.store.write_file(target, data)
    }

    pub fn put(&self, entry: Entry) -> Result<()> {
        let mut loaded = self.loaded()?;
        let is_stored = loaded.entries.get(&entry.folder) == Some(&entry);
        if is_stored && loaded.healthy.is_some() {
            return Ok(());
        }
        let mut entries = loaded.entries.clone();
        entries.insert(entry.folder.clone(), entry);
        self.save(&mut loaded, entries)
    }

    pub fn remove(&self, folder: &str) -> Result<Option<Entry>> {
        let mut loaded = self.loaded()?;
        let mut entries = loaded.entries.clone();
        let removed = entries.remove(folder);
        if removed.is_some() {
            self.save(&mut loaded, entries)?;
        }
        Ok(removed)
    }

    fn save(&self, loaded: &mut Loaded, entries: Entries) -> Result<()> {
        let data = registry::serialize(&entries)?;
        if let Some(healthy) = &loaded.healthy {
            let backup = self.store.root.join(BACKUP_NAME);
            atomic::write(&backup, healthy, Durability::Relaxed).map_err(|error| {
                CusticonError::store(format!(
                    "cannot back up the registry: {}",
                    os_error_text(&error)
                ))
            })?;
        }
        self.store.write_file(&self.store.registry_path(), &data)?;
        loaded.entries = entries;
        loaded.healthy = Some(data);
        Ok(())
    }

    pub fn release_icon(&self, digest: &str) {
        if is_digest(digest) {
            self.release(&self.store.icon_path(digest), |entry| {
                entry.digest == digest
            });
        }
    }

    pub fn release_glyph(&self, name: &str) {
        if let Some(path) = self.store.glyph_path(name) {
            self.release(&path, |entry| entry.glyph_copy() == Some(name));
        }
    }

    fn release(&self, path: &Path, uses: impl Fn(&Entry) -> bool) {
        if let Ok(loaded) = self.loaded()
            && !loaded.entries.values().any(uses)
        {
            let _ = fs::remove_file(path);
        }
    }

    pub fn prune(&self) -> Result<Vec<String>> {
        let loaded = self.loaded()?;
        if loaded.healthy.is_none() {
            return Ok(Vec::new());
        }
        let digests: HashSet<&str> = loaded.entries.values().map(|e| e.digest.as_str()).collect();
        let copies: HashSet<&str> = loaded
            .entries
            .values()
            .filter_map(Entry::glyph_copy)
            .collect();
        let mut removed = Vec::new();
        let icons = self.store.icons_dir();
        for name in file_names(&icons) {
            if let Some(stem) = name.strip_suffix(".svg")
                && !digests.contains(stem)
                && fs::remove_file(icons.join(&name)).is_ok()
            {
                removed.push(stem.to_owned());
            }
        }
        let glyphs = self.store.glyphs_dir();
        for name in file_names(&glyphs) {
            if !copies.contains(name.as_str())
                && !name.ends_with(TEMPORARY_SUFFIX)
                && fs::remove_file(glyphs.join(&name)).is_ok()
            {
                removed.push(name);
            }
        }
        Ok(removed)
    }

    pub fn remove_temporary_files(&self) {
        let store = self.store;
        for directory in [store.root.clone(), store.icons_dir(), store.glyphs_dir()] {
            for name in file_names(&directory) {
                let path = directory.join(&name);
                if name.ends_with(TEMPORARY_SUFFIX) && is_abandoned(&path) {
                    let _ = fs::remove_file(path);
                }
            }
        }
    }
}
