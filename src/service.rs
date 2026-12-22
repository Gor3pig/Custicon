use std::cell::RefCell;
use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::compose::{Badge, GlyphSource, GlyphStyle, compose, tinted_folder_svg};
use crate::customsets::{self, AddReport, ImportReport, KEY_PREFIX, SetInfo};
use crate::error::{CusticonError, Result};
use crate::folders::{expand, resolve};
use crate::iconsets::IconSets;
use crate::input::{is_png, read_icon_bytes};
use crate::registry::{Backend, Entry};
use crate::render::auto_glyph_color;
use crate::reports::{
    ApplyReport, Customized, Problem, RegenerationReport, Repair, RepairReport, Reset, ResetReport,
    Snapshot, Status,
};
use crate::settings::{Glyph, Settings};
use crate::store::{GlyphFormat, Store, Transaction};
use crate::textglyph::text_to_svg;
use crate::themes::{DEFAULT_THEME, IconTheme, ThemeCache};
use crate::{atomic, dotdirectory, metadata};

pub type Probe = Box<dyn Fn() -> String>;

pub struct Surroundings {
    pub theme_name: Probe,
    pub accent_color: Probe,
    pub search_dirs: Option<Vec<PathBuf>>,
    pub backend: Backend,
    pub icon_sets: PathBuf,
}

#[derive(Debug)]
pub struct Service {
    store: Store,
    around: Surroundings,
    themes: ThemeCache,
    sets: RefCell<Rc<IconSets>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltIcon {
    pub svg: String,
    pub color: String,
    pub theme: String,
    pub folder_file: PathBuf,
    pub folder_tint: Option<String>,
}

#[derive(Debug, Default)]
struct Kept {
    source: Option<GlyphSource>,
    copy: Option<String>,
}

impl fmt::Debug for Surroundings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Surroundings")
            .field("backend", &self.backend)
            .field("search_dirs", &self.search_dirs)
            .field("icon_sets", &self.icon_sets)
            .finish_non_exhaustive()
    }
}

fn keeps_links(backend: Backend) -> bool {
    backend != Backend::Directory
}

fn read_mark(target: &Path, backend: Backend) -> Result<Option<String>> {
    match backend {
        Backend::Directory => dotdirectory::read_icon(target),
        Backend::Gvfs => metadata::read_custom_icon(target),
    }
}

fn write_mark(target: &Path, uri: Option<&str>, backend: Backend, created: bool) -> Result<()> {
    match backend {
        Backend::Directory => {
            dotdirectory::write_icon(target, uri, created)?;
            dotdirectory::notify(target);
            Ok(())
        }
        Backend::Gvfs => metadata::write_custom_icon(target, uri),
    }
}

fn directory_created(target: &Path, backend: Backend, existing: Option<&Entry>) -> bool {
    backend == Backend::Directory
        && (existing.is_some_and(|entry| entry.directory_created)
            || !target.join(dotdirectory::FILE_NAME).exists())
}

fn checked_folder(folder: &Path, keep_link: bool) -> Result<(PathBuf, String)> {
    let target = resolve(folder, keep_link)?;
    let key = target
        .to_str()
        .ok_or_else(|| CusticonError::Folder("the folder name is not valid UTF-8".to_owned()))?
        .to_owned();
    if !target.is_dir() {
        return Err(CusticonError::Folder(format!("not a folder: {key}")));
    }
    Ok((target, key))
}

fn shown(folder: &Path) -> String {
    folder.to_string_lossy().into_owned()
}

fn release(transaction: &Transaction<'_>, entry: &Entry) {
    transaction.release_icon(&entry.digest);
    if let Some(copy) = entry.glyph_copy() {
        transaction.release_glyph(copy);
    }
}

impl Service {
    pub fn new(store: Store, around: Surroundings) -> Self {
        let sets = IconSets::new(&around.icon_sets, Some(store.sets_dir()));
        Self {
            store,
            themes: ThemeCache::new(around.search_dirs.clone()),
            sets: RefCell::new(Rc::new(sets)),
            around,
        }
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn backend(&self) -> Backend {
        self.around.backend
    }

    pub fn current_theme(&self) -> String {
        (self.around.theme_name)()
    }

    pub fn accent_color(&self) -> String {
        (self.around.accent_color)()
    }

    pub fn refresh_themes(&self) {
        self.themes.clear();
    }

    pub fn icon_theme(&self, name: Option<&str>) -> Result<IconTheme> {
        match name {
            Some(name) => self.themes.get(name),
            None => self.themes.get(&self.current_theme()),
        }
    }

    pub fn folder_file(&self, theme_name: Option<&str>) -> Result<PathBuf> {
        self.icon_theme(theme_name)?.folder_file()
    }

    pub fn icon_sets(&self) -> Rc<IconSets> {
        Rc::clone(&self.sets.borrow())
    }

    pub fn build(&self, settings: &Settings, theme_name: Option<&str>) -> Result<BuiltIcon> {
        settings.validate()?;
        let glyph = |theme: &IconTheme| self.glyph_source(theme, settings);
        self.draw(settings, theme_name, false, glyph)
    }

    fn draw(
        &self,
        settings: &Settings,
        theme_name: Option<&str>,
        flat_tint: bool,
        glyph: impl FnOnce(&IconTheme) -> Result<Option<GlyphSource>>,
    ) -> Result<BuiltIcon> {
        let name = theme_name.map_or_else(|| self.current_theme(), str::to_owned);
        let theme = self.themes.get(&name)?;
        let folder_file = theme.folder_file()?;
        let glyph = glyph(&theme)?;
        let folder_tint = self.folder_tint(settings);
        let color = match &settings.color {
            Some(color) if !color.is_empty() => color.clone(),
            _ if settings.accent => self.accent_color(),
            _ => {
                let folder = match &folder_tint {
                    Some(tint) => tinted_folder_svg(&folder_file, tint, flat_tint)?,
                    None => read_icon_bytes(&folder_file)?,
                };
                let name = folder_file.file_name().unwrap_or_default();
                auto_glyph_color(&folder, &name.to_string_lossy())?
            }
        };
        let badge = match &settings.badge_glyph {
            Some(badge) => Some(Badge {
                color: settings
                    .badge_color
                    .clone()
                    .unwrap_or_else(|| crate::compose::BADGE_DEFAULT_COLOR.to_owned()),
                corner: settings.badge_corner.clone(),
                size: settings.badge_size,
                ..Badge::new(GlyphSource::Path(self.find_glyph(&theme, badge)?))
            }),
            None => None,
        };
        let style = GlyphStyle {
            size: settings.size,
            offset_x: settings.offset_x,
            offset_y: settings.offset_y,
            tint: settings.tint || !matches!(settings.glyph(), Glyph::File(_)),
            folder_tint: folder_tint.clone(),
            flat_tint,
            badge,
            ..GlyphStyle::new(&color)
        };
        Ok(BuiltIcon {
            svg: compose(&folder_file, glyph.as_ref(), &style)?,
            color,
            theme: name,
            folder_file,
            folder_tint,
        })
    }

    fn folder_tint(&self, settings: &Settings) -> Option<String> {
        if settings.folder_tint_accent {
            Some(self.accent_color())
        } else {
            settings.folder_tint.clone()
        }
    }

    pub fn folder_preview(&self, settings: &Settings) -> Result<Option<(Vec<u8>, String)>> {
        let Some(tint) = self.folder_tint(settings) else {
            return Ok(None);
        };
        let data = tinted_folder_svg(&self.folder_file(None)?, &tint, false)?;
        Ok(Some((data, tint)))
    }

    fn find_glyph(&self, theme: &IconTheme, name: &str) -> Result<PathBuf> {
        if let Some(set) = self.icon_sets().for_name(name) {
            return set.file(name);
        }
        match theme.glyph_file(name) {
            Err(CusticonError::IconNotFound(_)) => self.themes.get(DEFAULT_THEME)?.glyph_file(name),
            found => found,
        }
    }

    fn glyph_source(&self, theme: &IconTheme, settings: &Settings) -> Result<Option<GlyphSource>> {
        Ok(Some(match settings.glyph() {
            Glyph::None => return Ok(None),
            Glyph::File(file) => GlyphSource::Path(PathBuf::from(file)),
            Glyph::Text(text) => GlyphSource::Bytes(text_to_svg(text)?.into_bytes()),
            Glyph::Name(name) if name.starts_with(KEY_PREFIX) => {
                GlyphSource::Path(self.locate_set_glyph(name, settings)?.0)
            }
            Glyph::Name(name) => GlyphSource::Path(self.find_glyph(theme, name)?),
        }))
    }

    fn stored_copy(&self, name: Option<&str>) -> Option<PathBuf> {
        let path = self.store.glyph_path(name?)?;
        path.is_file().then_some(path)
    }

    fn locate_set_glyph(&self, name: &str, settings: &Settings) -> Result<(PathBuf, bool)> {
        let found = match self.icon_sets().for_name(name) {
            Some(set) => set.file(name),
            None => Err(CusticonError::IconNotFound(format!(
                "{name}: this icon set is not installed"
            ))),
        };
        found.map(|path| (path, true)).or_else(|error| {
            match self.stored_copy(settings.glyph_copy.as_deref()) {
                Some(copy) => Ok((copy, false)),
                None => Err(error),
            }
        })
    }

    fn keep_glyph(
        &self,
        transaction: &Transaction<'_>,
        settings: &Settings,
        existing: Option<&Entry>,
    ) -> Result<Option<Kept>> {
        let reuse = |name: Option<&str>| {
            Some(Kept {
                source: Some(GlyphSource::Path(self.stored_copy(name)?)),
                copy: name.map(str::to_owned),
            })
        };
        let save = |data: Vec<u8>, format| {
            Ok(Some(Kept {
                copy: Some(transaction.save_glyph(&data, format)?),
                source: Some(GlyphSource::Bytes(data)),
            }))
        };
        let copy = settings.glyph_copy.as_deref();
        match settings.glyph() {
            Glyph::Name(name) if name.starts_with(KEY_PREFIX) => {
                let (path, from_set) = self.locate_set_glyph(name, settings)?;
                if !from_set {
                    return Ok(reuse(copy));
                }
                match (read_icon_bytes(&path), reuse(copy)) {
                    (Ok(data), _) => save(data, GlyphFormat::Svg),
                    (Err(CusticonError::InvalidIcon(_)), Some(kept)) => Ok(Some(kept)),
                    (Err(error), _) => Err(error),
                }
            }
            Glyph::Name(_) | Glyph::None => Ok(None),
            Glyph::File(_) | Glyph::Text(_) if self.stored_copy(copy).is_some() => Ok(reuse(copy)),
            Glyph::Text(text) => save(text_to_svg(text)?.into_bytes(), GlyphFormat::Svg),
            Glyph::File(file) => match read_icon_bytes(Path::new(file)) {
                Ok(data) if is_png(&data) => save(data, GlyphFormat::Png),
                Ok(data) => save(data, GlyphFormat::Svg),
                Err(error) => {
                    let same = existing.filter(|entry| {
                        entry.settings.get("glyph_file").and_then(|v| v.as_str()) == Some(file)
                    });
                    match reuse(same.and_then(Entry::glyph_copy)) {
                        Some(kept) => Ok(Some(kept)),
                        None => Err(error),
                    }
                }
            },
        }
    }

    pub fn apply(&self, folder: &Path, settings: &Settings) -> Result<Entry> {
        self.apply_in(&self.store.begin()?, folder, settings, None)
    }

    fn apply_in(
        &self,
        transaction: &Transaction<'_>,
        folder: &Path,
        settings: &Settings,
        wanted: Option<Backend>,
    ) -> Result<Entry> {
        let (target, key) =
            checked_folder(folder, keeps_links(wanted.unwrap_or(self.around.backend)))?;
        settings.validate()?;
        let existing = transaction.get(&key)?;
        let is_kept = |entry: &&Entry| wanted.is_some() || entry.backend == self.around.backend;
        let base = existing.as_ref().filter(is_kept);
        let backend = base.map_or(wanted.unwrap_or(self.around.backend), |entry| entry.backend);

        let kept = self.keep_glyph(transaction, settings, existing.as_ref())?;
        let copy = kept.as_ref().and_then(|kept| kept.copy.clone());
        let undo_files = |digest: Option<&str>| {
            if let Some(digest) = digest {
                transaction.release_icon(digest);
            }
            if let Some(copy) = &copy {
                transaction.release_glyph(copy);
            }
        };
        let drawn = self.draw(
            settings,
            None,
            backend == Backend::Directory,
            |theme| match kept {
                Some(kept) => Ok(kept.source),
                None => self.glyph_source(theme, settings),
            },
        );
        let saved = drawn.and_then(|built| Ok((transaction.save_icon(&built.svg)?, built)));
        let (digest, built) = saved.inspect_err(|_| undo_files(None))?;

        let revision = match settings.glyph() {
            Glyph::Name(name) => self.icon_sets().for_name(name).map(|set| set.revision()),
            _ => None,
        };
        let stored = Settings {
            glyph_copy: copy.clone(),
            folder_tint: if settings.folder_tint_accent {
                built.folder_tint
            } else {
                settings.folder_tint.clone()
            },
            glyph_revision: revision,
            ..settings.clone()
        };
        let created = directory_created(&target, backend, base);
        let record = || -> Result<(Entry, Option<String>)> {
            let current = read_mark(&target, backend)?;
            let is_ours = current
                .as_deref()
                .is_some_and(|uri| self.store.owns_uri(uri));
            let entry = Entry {
                folder: key.clone(),
                digest: digest.clone(),
                theme: built.theme,
                color: built.color,
                settings: stored.to_stored(),
                previous: if is_ours {
                    base.and_then(|entry| entry.previous.clone())
                } else {
                    current.clone()
                },
                backend,
                directory_created: created,
            };
            transaction.put(entry.clone())?;
            Ok((entry, current))
        };
        let (entry, current) = record().inspect_err(|_| undo_files(Some(&digest)))?;
        if let Err(error) = write_mark(
            &target,
            Some(&self.store.icon_uri(&digest)),
            backend,
            created,
        ) {
            let _ = match &existing {
                Some(existing) => transaction.put(existing.clone()),
                None => transaction.remove(&key).map(|_| ()),
            };
            let _ = write_mark(&target, current.as_deref(), backend, created);
            undo_files(Some(&digest));
            return Err(error);
        }
        if let Some(existing) = &existing {
            if existing.backend != backend {
                self.clear_mark(&target, existing);
            }
            release(transaction, existing);
        }
        Ok(entry)
    }

    fn clear_mark(&self, target: &Path, entry: &Entry) {
        let current = read_mark(target, entry.backend).ok().flatten();
        if current.is_some_and(|uri| self.store.owns_uri(&uri)) {
            let previous = entry.previous.as_deref();
            let _ = write_mark(target, previous, entry.backend, entry.directory_created);
        }
    }

    pub fn apply_many(&self, folders: &[PathBuf], settings: &Settings) -> ApplyReport {
        let mut report = ApplyReport::default();
        for folder in folders {
            match self.apply(folder, settings) {
                Ok(entry) => report.applied.push(entry.folder),
                Err(error) => report.failed.record(shown(folder), error),
            }
        }
        report
    }

    fn locate(&self, transaction: &Transaction<'_>, folder: &Path) -> Result<Option<Entry>> {
        let given = expand(folder);
        let link = resolve(folder, true).unwrap_or_else(|_| given.clone());
        let real = resolve(folder, false).unwrap_or_else(|_| given.clone());
        for path in [&given, &link, &real] {
            let Some(key) = path.to_str() else {
                continue;
            };
            if let Some(entry) = transaction.get(key)? {
                let is_target_of_link = path == &real && path != &link;
                if !(is_target_of_link && keeps_links(entry.backend)) {
                    return Ok(Some(entry));
                }
            }
        }
        Ok(None)
    }

    pub fn reset(&self, folder: &Path) -> Result<Reset> {
        let transaction = self.store.begin()?;
        let Some(entry) = self.locate(&transaction, folder)? else {
            return Ok(Reset::Unknown);
        };
        let target = resolve(Path::new(&entry.folder), keeps_links(entry.backend))?;
        let mut outcome = Reset::FolderMissing;
        if target.is_dir() {
            outcome = Reset::KeptUserIcon;
            if read_mark(&target, entry.backend)?.is_some_and(|uri| self.store.owns_uri(&uri)) {
                let previous = entry.previous.as_deref();
                write_mark(&target, previous, entry.backend, entry.directory_created)?;
                outcome = Reset::Restored;
            }
        }
        transaction.remove(&entry.folder)?;
        release(&transaction, &entry);
        Ok(outcome)
    }

    pub fn reset_all(&self) -> Result<ResetReport> {
        let folders: Vec<PathBuf> = self.store.all()?.into_keys().map(PathBuf::from).collect();
        let mut report = ResetReport::default();
        for folder in folders {
            match self.reset(&folder) {
                Ok(outcome) => report.record(shown(&folder), outcome),
                Err(error) => report.failed.record(shown(&folder), error),
            }
        }
        Ok(report)
    }

    pub fn reset_many(&self, folders: &[PathBuf]) -> ResetReport {
        let mut report = ResetReport::default();
        for folder in folders {
            let key = self.folder_key(folder);
            match key.and_then(|key| Ok((key, self.reset(folder)?))) {
                Ok((key, outcome)) => report.record(shown(&key), outcome),
                Err(error) => report.failed.record(shown(folder), error),
            }
        }
        report
    }

    pub fn forget(&self, folder: &Path) -> Result<()> {
        let transaction = self.store.begin()?;
        if let Some(entry) = self.locate(&transaction, folder)? {
            transaction.remove(&entry.folder)?;
            release(&transaction, &entry);
        }
        Ok(())
    }

    pub fn snapshot(&self, key: &str) -> Result<Option<Snapshot>> {
        Ok(self.store.get(key)?.map(|entry| Snapshot {
            glyph: self
                .stored_copy(entry.glyph_copy())
                .and_then(|copy| read_icon_bytes(&copy).ok()),
            entry,
        }))
    }

    pub fn restore(&self, snapshot: &Snapshot) -> Result<Entry> {
        let entry = &snapshot.entry;
        let settings = Settings::from_stored(&entry.settings)?;
        let transaction = self.store.begin()?;
        if let (Some(glyph), Some(copy)) = (&snapshot.glyph, entry.glyph_copy()) {
            let format = if copy.ends_with(".png") {
                GlyphFormat::Png
            } else {
                GlyphFormat::Svg
            };
            transaction.save_glyph(glyph, format)?;
        }
        let folder = Path::new(&entry.folder);
        self.apply_in(&transaction, folder, &settings, Some(entry.backend))
    }

    pub fn relocate(&self, old: &str, folder: &Path) -> Result<Entry> {
        let refuse = |message: &str| Err(CusticonError::Folder(message.to_owned()));
        let transaction = self.store.begin()?;
        let Some(entry) = transaction.get(old)? else {
            return refuse("this folder is not in the list");
        };
        if Path::new(old).is_dir() {
            return refuse("this folder still exists");
        }
        let (target, key) = checked_folder(folder, keeps_links(entry.backend))?;
        if transaction.get(&key)?.is_some() {
            return refuse("this folder is already customized");
        }
        let current = read_mark(&target, entry.backend)?;
        let uri = self.store.icon_uri(&entry.digest);
        let is_ours = current
            .as_deref()
            .is_some_and(|uri| self.store.owns_uri(uri));
        let existing = is_ours.then_some(&entry);
        let directory_created = directory_created(&target, entry.backend, existing);
        let moved = Entry {
            folder: key.clone(),
            previous: if is_ours {
                entry.previous
            } else {
                current.clone()
            },
            directory_created,
            ..entry
        };
        transaction.put(moved.clone())?;
        if current.as_ref() != Some(&uri)
            && let Err(error) =
                write_mark(&target, Some(&uri), moved.backend, moved.directory_created)
        {
            let _ = transaction.remove(&key);
            return Err(error);
        }
        transaction.remove(old)?;
        Ok(moved)
    }

    pub fn cleanup(&self) -> Vec<String> {
        let Ok(transaction) = self.store.begin() else {
            return Vec::new();
        };
        let removed = transaction.prune().unwrap_or_default();
        transaction.remove_temporary_files();
        if customsets::recover(&self.store.sets_dir()) {
            self.refresh_sets();
        }
        removed
    }

    pub fn status(&self, entry: &Entry) -> Status {
        let target = Path::new(&entry.folder);
        if !target.is_dir() {
            return Status::FolderMissing;
        }
        match read_mark(target, entry.backend) {
            Err(_) => Status::Unreadable,
            Ok(current) if current != Some(self.store.icon_uri(&entry.digest)) => {
                Status::IconChanged
            }
            Ok(_) if !self.store.icon_path(&entry.digest).exists() => Status::IconFileMissing,
            Ok(_) => Status::Ok,
        }
    }

    pub fn customized(&self) -> Result<Vec<Customized>> {
        let entries = self.store.all()?.into_values();
        Ok(entries
            .map(|entry| Customized {
                status: self.status(&entry),
                entry,
            })
            .collect())
    }

    fn set_is_stale(&self, sets: &IconSets, entry: &Entry) -> bool {
        let text = |name| entry.settings.get(name);
        text("glyph_name")
            .and_then(|name| sets.for_name(name.as_str()?))
            .is_some_and(|set| {
                text("glyph_revision").and_then(|revision| revision.as_i64())
                    != Some(set.revision())
            })
    }

    pub fn outdated(&self, known: &[Customized]) -> Vec<String> {
        let theme = self.current_theme();
        let accent = std::cell::OnceCell::new();
        let sets = self.icon_sets();
        let is_stale = |entry: &Entry| {
            let follows = |name| entry.settings.get(name).and_then(|v| v.as_bool()) == Some(true);
            let accent = || accent.get_or_init(|| self.accent_color());
            let tint = || entry.settings.get("folder_tint").and_then(|v| v.as_str());
            entry.theme != theme
                || self.set_is_stale(&sets, entry)
                || (follows("accent") && &entry.color != accent())
                || (follows("folder_tint_accent") && tint() != Some(accent()))
        };
        known
            .iter()
            .filter(|item| item.status == Status::Ok && is_stale(&item.entry))
            .map(|item| item.entry.folder.clone())
            .collect()
    }

    pub fn regenerate_all(&self) -> Result<RegenerationReport> {
        self.refresh_themes();
        let mut report = RegenerationReport::default();
        for entry in self.store.all()?.into_values() {
            self.regenerate(&entry, &mut report);
        }
        Ok(report)
    }

    pub fn regenerate(&self, entry: &Entry, report: &mut RegenerationReport) {
        let folder = entry.folder.clone();
        let status = self.status(entry);
        if matches!(status, Status::FolderMissing | Status::IconChanged) {
            report.skipped.push((folder, status));
            return;
        }
        let updated = Settings::from_stored(&entry.settings)
            .and_then(|settings| self.apply(Path::new(&folder), &settings));
        match updated {
            Err(error) => report.failed.record(folder, error),
            Ok(updated) if updated.digest == entry.digest => report.unchanged.push(folder),
            Ok(_) => report.updated.push(folder),
        }
    }

    pub fn problems(&self, known: &[Customized]) -> Vec<Problem> {
        known
            .iter()
            .filter_map(|item| {
                Some(Problem {
                    folder: item.entry.folder.clone(),
                    status: item.status,
                    action: item.status.repair()?,
                })
            })
            .collect()
    }

    pub fn repair(&self, folders: &[String]) -> Result<RepairReport> {
        let mut report = RepairReport::default();
        let mut seen = HashSet::new();
        for key in folders.iter().filter(|key| seen.insert(*key)) {
            let entry = self.store.get(key)?;
            let action = entry
                .as_ref()
                .and_then(|entry| Some((entry, self.status(entry).repair()?)));
            let Some((entry, action)) = action else {
                report.skipped.push(key.clone());
                continue;
            };
            let folder = Path::new(key);
            let done = match action {
                Repair::Forget => self.forget(folder),
                Repair::Regenerate | Repair::TakeBack => Settings::from_stored(&entry.settings)
                    .and_then(|settings| {
                        let transaction = self.store.begin()?;
                        self.apply_in(&transaction, folder, &settings, Some(entry.backend))
                    })
                    .map(|_| ()),
            };
            match (done, action) {
                (Err(error), _) => report.failed.record(key.clone(), error),
                (Ok(()), Repair::Forget) => report.forgotten.push(key.clone()),
                (Ok(()), Repair::Regenerate) => report.regenerated.push(key.clone()),
                (Ok(()), Repair::TakeBack) => report.taken_back.push(key.clone()),
            }
        }
        Ok(report)
    }

    pub fn folder_key(&self, folder: &Path) -> Result<PathBuf> {
        resolve(folder, keeps_links(self.around.backend))
    }

    pub fn custom_sets(&self) -> Vec<SetInfo> {
        customsets::list_sets(&self.store.sets_dir())
    }

    pub fn set_icons(&self, slug: &str) -> Result<Vec<String>> {
        customsets::icon_names(&self.store.sets_dir(), slug)
    }

    pub fn import_set(&self, folder: &Path, name: &str) -> Result<ImportReport> {
        let report = customsets::import_set(&self.store.sets_dir(), folder, name);
        self.refresh_sets();
        report
    }

    pub fn add_icons(&self, slug: &str, files: &[PathBuf]) -> Result<AddReport> {
        let report = customsets::add_icons(&self.store.sets_dir(), slug, files);
        self.refresh_sets();
        report
    }

    pub fn remove_icon(&self, slug: &str, icon: &str) -> Result<()> {
        let removed = customsets::remove_icon(&self.store.sets_dir(), slug, icon);
        self.refresh_sets();
        removed
    }

    pub fn remove_set(&self, slug: &str) -> Result<()> {
        let removed = customsets::remove_set(&self.store.sets_dir(), slug);
        self.refresh_sets();
        removed
    }

    pub fn refresh_sets(&self) {
        let refreshed = self.icon_sets().refreshed();
        self.sets.replace(Rc::new(refreshed));
    }
}

pub(crate) fn write_export(path: &Path, data: &[u8]) -> Result<()> {
    atomic::replace_document(path, data).map_err(|error| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let reason = crate::input::os_error_text(&error);
        CusticonError::store(format!("cannot write {name}: {reason}"))
    })
}
